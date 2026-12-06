<script lang="ts">
  import { onDestroy } from 'svelte';
  import { slide, fade } from 'svelte/transition';
  import { cubicOut } from 'svelte/easing';
  import hljs from 'highlight.js/lib/common';
  import Icon from './Icon.svelte';
  import Odometer from './Odometer.svelte';
  import { openCanvas } from '../stores/canvas';
  import type { FileWriteRun } from '../types';

  let { file }: { file: FileWriteRun } = $props();

  let open = $state(false);
  let isHovered = $state(false);

  let displayLines = $state(1);
  let stepTimer: ReturnType<typeof setInterval> | null = null;

  const isWriting = $derived(file.status === 'writing');
  const fileName = $derived(file.fileName || file.path || 'file');

  const targetLines = $derived(
    Math.max(1, file.linesAdded || (file.content ? file.content.split('\n').length : 1))
  );

  $effect(() => {
    if (isWriting) {
      if (!stepTimer) {
        stepTimer = setInterval(() => {
          if (displayLines < targetLines) {
            const diff = targetLines - displayLines;
            const step = Math.max(1, Math.ceil(diff / 2));
            displayLines = Math.min(targetLines, displayLines + step);
          }
        }, 500);
      }
    } else {
      if (stepTimer) {
        clearInterval(stepTimer);
        stepTimer = null;
      }
      displayLines = targetLines;
    }
  });

  onDestroy(() => {
    if (stepTimer) clearInterval(stepTimer);
  });

  function getLanguage(name: string): string {
    const ext = name.split('.').pop()?.toLowerCase() || '';
    const map: Record<string, string> = {
      html: 'xml',
      htm: 'xml',
      svg: 'xml',
      svelte: 'xml',
      xml: 'xml',
      js: 'javascript',
      jsx: 'javascript',
      mjs: 'javascript',
      ts: 'typescript',
      tsx: 'typescript',
      py: 'python',
      json: 'json',
      jsonl: 'json',
      css: 'css',
      scss: 'css',
      rs: 'rust',
      md: 'markdown',
      sh: 'bash',
      bash: 'bash',
      yaml: 'yaml',
      yml: 'yaml',
      sql: 'sql',
    };
    return map[ext] || '';
  }

  const highlightedCode = $derived.by(() => {
    const code = file.content || '';
    if (!code) return '';
    const lang = getLanguage(fileName);
    try {
      if (lang && hljs.getLanguage(lang)) {
        return hljs.highlight(code, { language: lang }).value;
      }
      return hljs.highlightAuto(code).value;
    } catch {
      return escapeHtml(code);
    }
  });

  function escapeHtml(str: string): string {
    return str
      .replace(/&/g, '&amp;')
      .replace(/</g, '&lt;')
      .replace(/>/g, '&gt;')
      .replace(/"/g, '&quot;')
      .replace(/'/g, '&#039;');
  }
</script>

<div class="file-write-panel" class:open class:is-writing={isWriting}>
  <button
    type="button"
    class="file-header"
    onclick={() => (open = !open)}
    onmouseenter={() => (isHovered = true)}
    onmouseleave={() => (isHovered = false)}
    aria-expanded={open}
  >
    <span class="icon-slot">
      {#if isHovered}
        <span class="chevron-icon" class:rotate={open}>
          <Icon name="chevron" size={13} strokeWidth={2.2} />
        </span>
      {:else}
        <span class="pencil-icon">
          <Icon name="pencil" size={13} strokeWidth={1.8} />
        </span>
      {/if}
    </span>

    <span class="file-title">
      {#if isWriting}
        <span class="state-text">Writing</span>
      {:else}
        <span class="state-text">File written</span>
      {/if}

      <span
        role="button"
        tabindex="0"
        class="file-name-btn"
        onclick={(e) => {
          e.stopPropagation();
          openCanvas(file.path || fileName, file.content);
        }}
        onkeydown={(e) => {
          if (e.key === 'Enter' || e.key === ' ') {
            e.stopPropagation();
            openCanvas(file.path || fileName, file.content);
          }
        }}
        title="Open in Canvas (Live Preview & Code)"
      >
        {fileName}
      </span>

      {#if !isWriting}
        <span class="lines-delta" in:fade={{ duration: 250 }}>
          +<Odometer value={Math.round(displayLines).toLocaleString('en-US').replace(/,/g, ' ')} duration={320} />
        </span>
      {/if}
    </span>
  </button>

  {#if open}
    <div class="file-body" transition:slide={{ duration: 220, easing: cubicOut }}>
      <div class="code-box">
        {#if file.content}
          <pre class="code-pre"><code>{@html highlightedCode}</code></pre>
        {:else if isWriting}
          <div class="code-empty">
            <span class="writing-spinner"></span>
            <span>Writing content...</span>
          </div>
        {:else}
          <div class="code-empty">(Empty file)</div>
        {/if}
      </div>
    </div>
  {/if}
</div>

<style>
  .file-write-panel {
    display: flex;
    flex-direction: column;
    margin: 8px 0;
    max-width: 100%;
    user-select: none;
  }

  .file-header {
    display: inline-flex;
    align-items: center;
    gap: 7px;
    padding: 3px 6px 3px 0;
    margin: 0;
    margin-left: -2px;
    background: transparent;
    border: none;
    border-radius: 4px;
    font-family: var(--font-sans);
    font-size: 13px;
    cursor: pointer;
    text-align: left;
    align-self: flex-start;
  }

  .icon-slot {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 14px;
    height: 14px;
    color: rgba(255, 255, 255, 0.6);
    flex-shrink: 0;
    transition: color 0.15s ease;
  }

  .file-header:hover .icon-slot {
    color: #ffffff;
  }

  .pencil-icon {
    display: inline-flex;
  }

  .chevron-icon {
    display: inline-flex;
    transform: rotate(0deg);
    transition: transform 0.18s cubic-bezier(0.2, 0.9, 0.3, 1);
  }

  .chevron-icon.rotate {
    transform: rotate(180deg);
  }

  .file-title {
    display: inline-flex;
    align-items: center;
    gap: 7px;
    flex-wrap: wrap;
  }

  .state-text {
    color: rgba(255, 255, 255, 0.6);
    font-weight: 500;
    transition: color 0.15s ease;
  }

  .file-header:hover .state-text {
    color: #ffffff;
  }

  .file-name-btn {
    background: none;
    border: none;
    padding: 0;
    margin: 0;
    color: #8e8e93;
    font-family: inherit;
    font-size: 13px;
    font-weight: 500;
    cursor: pointer;
    display: inline-flex;
    align-items: center;
    border-radius: 4px;
    transition: color 0.16s cubic-bezier(0.16, 1, 0.3, 1), transform 0.16s cubic-bezier(0.16, 1, 0.3, 1);
  }

  .file-name-btn:hover {
    color: #ffffff !important;
    text-decoration: underline dotted rgba(255, 255, 255, 0.5);
    text-underline-offset: 2px;
  }

  .lines-delta {
    display: inline-flex;
    align-items: center;
    color: #4ade80;
    font-family: var(--font-mono, monospace);
    font-size: 12px;
    font-weight: 600;
    padding-left: 1px;
    line-height: 1.15;
  }

  .lines-delta.live-pulse {
    animation: deltaPulse 1s ease-in-out infinite alternate;
  }

  @keyframes deltaPulse {
    from { opacity: 0.75; }
    to { opacity: 1; }
  }

  .file-body {
    width: 100%;
    margin-top: 6px;
    overflow: hidden;
  }

  .code-box {
    display: flex;
    flex-direction: column;
    background: #0e0e0e;
    border: none;
    border-radius: 20px;
    overflow: hidden;
    box-shadow: 0 8px 32px rgba(0, 0, 0, 0.55);
  }

  .code-pre {
    margin: 0;
    padding: 14px 16px;
    max-height: 420px;
    overflow: auto;
    font-family: 'JetBrains Mono', 'Fira Code', 'Consolas', monospace;
    font-size: 12.5px;
    line-height: 1.55;
    color: #e4e4e7;
    background: transparent;
    user-select: text;
  }

  .code-pre code {
    font-family: inherit;
    font-size: inherit;
    background: none;
    padding: 0;
  }

  .code-empty {
    padding: 16px 14px;
    color: rgba(255, 255, 255, 0.4);
    font-family: var(--font-mono, monospace);
    font-size: 12px;
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .writing-spinner {
    width: 12px;
    height: 12px;
    border: 2px solid rgba(255, 255, 255, 0.15);
    border-top-color: #ffffff;
    border-radius: 50%;
    animation: spin 0.8s linear infinite;
  }

  @keyframes spin {
    to { transform: rotate(360deg); }
  }

  .code-pre :global(.hljs-keyword),
  .code-pre :global(.hljs-selector-tag),
  .code-pre :global(.hljs-doctag) {
    color: #60a5fa;
    font-weight: 600;
  }

  .code-pre :global(.hljs-tag),
  .code-pre :global(.hljs-name) {
    color: #38bdf8;
  }

  .code-pre :global(.hljs-attr),
  .code-pre :global(.hljs-attribute) {
    color: #fb923c;
  }

  .code-pre :global(.hljs-string),
  .code-pre :global(.hljs-regexp) {
    color: #4ade80;
  }

  .code-pre :global(.hljs-title),
  .code-pre :global(.hljs-title.function_) {
    color: #facc15;
    font-weight: 550;
  }

  .code-pre :global(.hljs-comment),
  .code-pre :global(.hljs-quote) {
    color: #71717a;
    font-style: italic;
  }

  .code-pre :global(.hljs-number),
  .code-pre :global(.hljs-literal) {
    color: #f472b6;
  }
</style>
