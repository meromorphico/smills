<script lang="ts">
  import { invoke } from '@tauri-apps/api/core';
  import Icon from './Icon.svelte';
  import FileTypeIcon from './FileTypeIcon.svelte';
  import type { ChatAttachment } from '../types';

  type HljsModule = typeof import('highlight.js/lib/common').default;
  let hljsPromise: Promise<HljsModule> | null = null;
  function loadHljs(): Promise<HljsModule> {
    if (!hljsPromise) {
      hljsPromise = import('highlight.js/lib/common').then(m => m.default);
    }
    return hljsPromise;
  }

  let {
    attachment,
    onClose,
  }: {
    attachment: ChatAttachment;
    onClose: () => void;
  } = $props();

  let copied = $state(false);
  let copyTimer: ReturnType<typeof setTimeout> | null = null;
  let loading = $state(false);
  let loadError = $state<string | null>(null);
  let resolvedText = $state('');
  let resolvedMediaUrl = $state<string | null>(null);
  let highlightedLines = $state<string[]>([]);

  const isTextLike = $derived(attachment.kind === 'text' || attachment.kind === 'pdf');

  function mapExtToHljsLang(ext: string): string | null {
    const e = ext.toLowerCase();
    const map: Record<string, string> = {
      ts: 'typescript',
      tsx: 'typescript',
      js: 'javascript',
      jsx: 'javascript',
      mjs: 'javascript',
      cjs: 'javascript',
      svelte: 'xml',
      vue: 'xml',
      html: 'xml',
      xml: 'xml',
      svg: 'xml',
      py: 'python',
      rs: 'rust',
      go: 'go',
      java: 'java',
      kt: 'kotlin',
      c: 'c',
      cpp: 'cpp',
      h: 'c',
      hpp: 'cpp',
      cs: 'csharp',
      php: 'php',
      rb: 'ruby',
      sh: 'bash',
      bash: 'bash',
      ps1: 'powershell',
      bat: 'dos',
      sql: 'sql',
      css: 'css',
      scss: 'scss',
      json: 'json',
      jsonl: 'json',
      yaml: 'yaml',
      yml: 'yaml',
      toml: 'ini',
      ini: 'ini',
      env: 'ini',
      md: 'markdown',
      dockerfile: 'dockerfile',
    };
    return map[e] ?? null;
  }

  function escapeHtml(s: string): string {
    return s
      .replace(/&/g, '&amp;')
      .replace(/</g, '&lt;')
      .replace(/>/g, '&gt;');
  }

  async function highlightContent(text: string, ext: string) {
    const rawLines = text.split('\n');
    try {
      const hljs = await loadHljs();
      const lowerExt = ext.toLowerCase();
      if (lowerExt === 'jsonl') {
        highlightedLines = rawLines.map(line => {
          if (!line.trim()) return '';
          try {
            return hljs.highlight(line, { language: 'json', ignoreIllegals: true }).value;
          } catch {
            return escapeHtml(line);
          }
        });
        return;
      }
      const lang = mapExtToHljsLang(lowerExt);
      if (lang && hljs.getLanguage(lang) && text.length <= 300_000) {
        const res = hljs.highlight(text, { language: lang, ignoreIllegals: true }).value;
        highlightedLines = res.split('\n');
        return;
      }
      if (text.length <= 150_000) {
        const res = hljs.highlightAuto(text).value;
        highlightedLines = res.split('\n');
        return;
      }
    } catch {
    }
    highlightedLines = rawLines.map(escapeHtml);
  }

  $effect(() => {
    const att = attachment;
    let cancelled = false;
    loadError = null;
    resolvedText = '';
    resolvedMediaUrl = null;
    highlightedLines = [];

    if (att.kind === 'text' || att.kind === 'pdf') {
      if (att.textContent !== undefined) {
        resolvedText = att.textContent;
        highlightContent(att.textContent, att.ext);
      } else if (att.storagePath) {
        loading = true;
        invoke<string>('read_chat_attachment_text', { storagePath: att.storagePath })
          .then(txt => {
            if (cancelled) return;
            resolvedText = txt;
            highlightContent(txt, att.ext);
          })
          .catch(err => {
            if (!cancelled) loadError = String(err);
          })
          .finally(() => {
            if (!cancelled) loading = false;
          });
      }
    } else {
      if (att.previewUrl) {
        resolvedMediaUrl = att.previewUrl;
      } else if (att.storagePath) {
        loading = true;
        invoke<string>('read_chat_attachment_media_url', { storagePath: att.storagePath })
          .then(url => {
            if (!cancelled) resolvedMediaUrl = url;
          })
          .catch(err => {
            if (!cancelled) loadError = String(err);
          })
          .finally(() => {
            if (!cancelled) loading = false;
          });
      }
    }

    return () => {
      cancelled = true;
    };
  });

  const lineCount = $derived.by(() => {
    if (resolvedText) return resolvedText.split('\n').length;
    return attachment.lineCount ?? 0;
  });

  async function handleCopy() {
    if (!resolvedText) return;
    try {
      await navigator.clipboard.writeText(resolvedText);
      copied = true;
      if (copyTimer) clearTimeout(copyTimer);
      copyTimer = setTimeout(() => {
        copied = false;
      }, 1500);
    } catch {
    }
  }

  function handleWindowKeydown(e: KeyboardEvent) {
    if (e.key === 'Escape') {
      onClose();
    }
  }
</script>

<svelte:window onkeydown={handleWindowKeydown} />

<aside class="chat-file-drawer" aria-label="Attachment preview">
  <header class="drawer-header">
    <div class="drawer-title-wrap">
      <FileTypeIcon fileName={attachment.name} ext={attachment.ext} />
      <span class="drawer-filename" title={attachment.name}>{attachment.name}</span>
      <span class="drawer-meta">
        {attachment.sizeLabel}{#if isTextLike && lineCount > 0} · {lineCount} lines{/if}
      </span>
    </div>
    <div class="drawer-actions">
      {#if isTextLike}
        <button
          type="button"
          class="drawer-btn icon-only"
          class:copied
          onclick={handleCopy}
          title={copied ? 'Copied' : 'Copy contents'}
          aria-label="Copy contents"
        >
          <Icon name={copied ? 'check' : 'copy'} size={13} strokeWidth={2} />
        </button>
      {/if}
      <button
        type="button"
        class="drawer-btn icon-only"
        onclick={onClose}
        title="Close (Esc)"
        aria-label="Close file viewer"
      >
        <Icon name="close" size={14} strokeWidth={2} />
      </button>
    </div>
  </header>

  <div class="drawer-body">
    {#if loading}
      <div class="drawer-state">Loading file...</div>
    {:else if loadError}
      <div class="drawer-state is-error">{loadError}</div>
    {:else if isTextLike}
      {#if resolvedText.length === 0}
        <div class="drawer-state">
          {attachment.kind === 'pdf' ? 'No extractable text in this PDF.' : 'File is empty.'}
        </div>
      {:else}
        <div class="code-scroll">
          <table class="code-table">
            <tbody>
              {#each highlightedLines as htmlLine, idx (idx)}
                <tr>
                  <td class="ln-col">{idx + 1}</td>
                  <td class="code-col"><code>{@html htmlLine || ' '}</code></td>
                </tr>
              {/each}
            </tbody>
          </table>
        </div>
      {/if}
    {:else if attachment.kind === 'audio' && resolvedMediaUrl}
      <div class="media-preview-center">
        <div class="audio-card">
          <div class="audio-card-head">
            <Icon name="mic" size={18} strokeWidth={1.8} />
            <span>{attachment.name}</span>
          </div>
          <audio controls src={resolvedMediaUrl} class="drawer-audio"></audio>
        </div>
      </div>
    {:else if attachment.kind === 'video' && resolvedMediaUrl}
      <div class="media-preview-center">
        <video controls src={resolvedMediaUrl} class="drawer-video"></video>
      </div>
    {:else if attachment.kind === 'image' && resolvedMediaUrl}
      <div class="media-preview-center">
        <img src={resolvedMediaUrl} alt={attachment.name} class="drawer-img" />
      </div>
    {:else}
      <div class="drawer-state">Preview unavailable for this file.</div>
    {/if}
  </div>
</aside>

<style>
  .chat-file-drawer {
    display: flex;
    flex-direction: column;
    height: 100%;
    min-width: 0;
    background: #141414;
    border: none;
    color: #e4e4e7;
    overflow: hidden;
  }

  :global(.light-theme) .chat-file-drawer {
    background: #fafafa;
    border: none;
    color: #18181b;
  }

  .drawer-header {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 10px;
    padding: 10px 14px;
    border: none;
    flex-shrink: 0;
  }

  :global(.light-theme) .drawer-header {
    border: none;
  }

  .drawer-title-wrap {
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
    flex: 1;
  }

  .drawer-filename {
    font-size: 13px;
    font-weight: 500;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .drawer-meta {
    font-size: 11px;
    color: rgba(255, 255, 255, 0.48);
    white-space: nowrap;
    flex-shrink: 0;
  }

  :global(.light-theme) .drawer-meta {
    color: rgba(0, 0, 0, 0.48);
  }

  .drawer-actions {
    display: flex;
    align-items: center;
    gap: 4px;
    flex-shrink: 0;
    margin-left: auto;
    margin-top: calc(var(--island-cur-h, 29px) - 6px);
  }

  .drawer-btn {
    height: 26px;
    padding: 0 9px;
    border-radius: 7px;
    border: none;
    background: transparent;
    color: rgba(255, 255, 255, 0.65);
    font-size: 11.5px;
    font-weight: 500;
    cursor: pointer;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    transition: background 0.14s ease, color 0.14s ease;
  }

  .drawer-btn.icon-only {
    width: 26px;
    padding: 0;
  }

  .drawer-btn:hover,
  .drawer-btn.active {
    background: rgba(255, 255, 255, 0.09);
    color: #fff;
  }

  .drawer-btn.copied {
    color: #4ade80;
  }

  :global(.light-theme) .drawer-btn {
    color: rgba(0, 0, 0, 0.62);
  }

  :global(.light-theme) .drawer-btn:hover,
  :global(.light-theme) .drawer-btn.active {
    background: rgba(0, 0, 0, 0.07);
    color: #111;
  }

  .drawer-body {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
    overflow: hidden;
  }

  .drawer-state {
    padding: 28px 20px;
    text-align: center;
    font-size: 13px;
    color: rgba(255, 255, 255, 0.5);
  }

  .drawer-state.is-error {
    color: #f87171;
  }

  :global(.light-theme) .drawer-state {
    color: rgba(0, 0, 0, 0.5);
  }

  .code-scroll {
    flex: 1;
    overflow: auto;
    padding: 10px 0 20px;
    font-family: 'JetBrains Mono', 'Fira Code', ui-monospace, SFMono-Regular, Menlo, monospace;
    font-size: 12.5px;
    line-height: 1.55;
  }

  .code-table {
    width: 100%;
    border-collapse: collapse;
    table-layout: fixed;
  }

  .ln-col {
    width: 44px;
    min-width: 44px;
    padding: 0 12px 0 10px;
    text-align: right;
    user-select: none;
    color: rgba(255, 255, 255, 0.26);
    vertical-align: top;
    font-size: 11.5px;
  }

  :global(.light-theme) .ln-col {
    color: rgba(0, 0, 0, 0.3);
  }

  .code-col {
    padding: 0 16px 0 4px;
    vertical-align: top;
  }

  .code-col code {
    font-family: inherit;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
    word-break: break-word;
  }

  .media-preview-center {
    flex: 1;
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 20px;
    overflow: auto;
  }

  .audio-card {
    width: 100%;
    max-width: 360px;
    padding: 18px;
    border-radius: 14px;
    background: rgba(255, 255, 255, 0.05);
    display: flex;
    flex-direction: column;
    gap: 14px;
  }

  :global(.light-theme) .audio-card {
    background: rgba(0, 0, 0, 0.04);
  }

  .audio-card-head {
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: 13px;
    font-weight: 500;
    word-break: break-all;
  }

  .drawer-audio {
    width: 100%;
  }

  .drawer-video,
  .drawer-img {
    max-width: 100%;
    max-height: 100%;
    border-radius: 12px;
    object-fit: contain;
  }
</style>
