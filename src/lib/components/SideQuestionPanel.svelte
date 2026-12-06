<script lang="ts">
  import { tick } from 'svelte';
  import { fade, slide } from 'svelte/transition';
  import { cubicOut } from 'svelte/easing';
  import {
    sideQuestionsStore,
    sendSideQuestionMessage,
    stopSideQuestion,
    type SideQuestionSession,
  } from '../stores/sideQuestions';
  import { showNotchNotice, showNotchFromError } from '../stores/statusNotch';
  import { openFileTab, sessionFiles } from '../stores/canvas';
  import { fmtDuration } from '../utils/stepGrouping';
  import WorkingGlyph from './WorkingGlyph.svelte';
  import ArrowPlaneMorph from './ArrowPlaneMorph.svelte';
  import FileTypeIcon from './FileTypeIcon.svelte';
  import ModelSelect from './ModelSelect.svelte';
  import Markdown from './Markdown.svelte';
  import Icon from './Icon.svelte';
  import type { ChatAttachment } from '../types';

  interface Props {
    sideQuestionId: string;
  }

  let { sideQuestionId }: Props = $props();

  const MAX_ATTACHMENTS = 10;
  const ALL_ACCEPT_EXTS =
    '.png,.jpg,.jpeg,.webp,.gif,.bmp,.mp4,.webm,.mov,.mkv,.avi,.m4v,.mp3,.wav,.ogg,.m4a,.flac,.aac,.opus,.pdf,.txt,.md,.csv,.tsv,.json,.jsonl,.xml,.yaml,.yml,.toml,.ini,.env,.log,.sql,.py,.js,.jsx,.ts,.tsx,.svelte,.vue,.html,.css,.scss,.rs,.go,.java,.kt,.c,.cpp,.h,.hpp,.cs,.php,.rb,.sh,.bat,.ps1';

  const sess = $derived<SideQuestionSession | undefined>($sideQuestionsStore[sideQuestionId]);

  let draft = $state('');
  let attachments = $state<ChatAttachment[]>([]);
  let sending = $state(false);
  let dragOver = $state(false);
  let messagesEl = $state<HTMLDivElement | null>(null);
  let textareaEl = $state<HTMLTextAreaElement | null>(null);
  let fileInputEl = $state<HTMLInputElement | null>(null);
  let openThinkingByMsg = $state<Record<string, boolean>>({});
  let activeQuote = $state('');
  let lastSessionId = '';

  $effect(() => {
    if (sideQuestionId !== lastSessionId) {
      lastSessionId = sideQuestionId;
      activeQuote = sess?.quotedText || '';
    }
  });

  function formatQuoteLabel(q: string): string {
    const oneLine = q.replace(/\s+/g, ' ').trim();
    return oneLine.length > 34 ? oneLine.slice(0, 34) + '…' : oneLine;
  }

  const canSend = $derived(
    Boolean(sess) &&
      !sess?.isGenerating &&
      !sending &&
      (draft.trim().length > 0 || attachments.length > 0 || activeQuote.trim().length > 0),
  );

  $effect(() => {
    const count = sess?.messages.length ?? 0;
    const lastLen = sess?.messages[count - 1]?.content?.length ?? 0;
    const lastThinkLen = sess?.messages[count - 1]?.reasoning?.length ?? 0;
    void count;
    void lastLen;
    void lastThinkLen;
    void tick().then(() => {
      if (messagesEl) {
        messagesEl.scrollTop = messagesEl.scrollHeight;
      }
    });
  });

  function autoResize() {
    if (!textareaEl) return;
    textareaEl.style.height = 'auto';
    textareaEl.style.height = `${Math.min(textareaEl.scrollHeight, 160)}px`;
  }

  function fileToBase64(file: File): Promise<string> {
    return new Promise((resolve, reject) => {
      const reader = new FileReader();
      reader.onload = () => resolve(String(reader.result || ''));
      reader.onerror = () => reject(new Error('Failed to read file'));
      reader.readAsDataURL(file);
    });
  }

  async function attachFilesFromBrowser(files: File[]) {
    if (files.length === 0) return;
    if (attachments.length >= MAX_ATTACHMENTS) {
      showNotchNotice(
        'Too many attachments',
        `You can attach up to ${MAX_ATTACHMENTS} files per message.`,
        { kind: 'error', tag: 'side-question-notice' },
      );
      return;
    }
    const { invoke } = await import('@tauri-apps/api/core');
    const added: ChatAttachment[] = [];
    for (const file of files) {
      if (attachments.length + added.length >= MAX_ATTACHMENTS) break;
      try {
        const b64 = await fileToBase64(file);
        const rawB64 = b64.includes(',') ? b64.split(',')[1] : b64;
        const saved = await invoke<ChatAttachment>('save_chat_attachment', {
          name: file.name || `file_${Date.now()}`,
          mime: file.type || null,
          base64Data: rawB64,
        });
        added.push(saved);
      } catch (err) {
        showNotchFromError(String(err), 'attach', { tag: 'side-question-notice' });
      }
    }
    if (added.length > 0) {
      attachments = [...attachments, ...added].slice(0, MAX_ATTACHMENTS);
    }
  }

  async function pickAttachments() {
    if (attachments.length >= MAX_ATTACHMENTS) {
      showNotchNotice(
        'Too many attachments',
        `You can attach up to ${MAX_ATTACHMENTS} files per message.`,
        { kind: 'error', tag: 'side-question-notice' },
      );
      return;
    }
    try {
      const { invoke } = await import('@tauri-apps/api/core');
      const picked = await invoke<ChatAttachment[]>('pick_chat_attachments', {
        maxRemaining: MAX_ATTACHMENTS - attachments.length,
      });
      if (picked && picked.length > 0) {
        attachments = [...attachments, ...picked].slice(0, MAX_ATTACHMENTS);
      }
    } catch {
      fileInputEl?.click();
    }
  }

  async function handleFileInputChange(e: Event) {
    const input = e.currentTarget as HTMLInputElement;
    const files = Array.from(input.files || []);
    input.value = '';
    await attachFilesFromBrowser(files);
  }

  async function handlePaste(e: ClipboardEvent) {
    const items = Array.from(e.clipboardData?.items || []);
    const files: File[] = [];
    for (const item of items) {
      if (item.kind === 'file') {
        const f = item.getAsFile();
        if (f) files.push(f);
      }
    }
    if (files.length > 0) {
      e.preventDefault();
      await attachFilesFromBrowser(files);
    }
  }

  async function handleDrop(e: DragEvent) {
    e.preventDefault();
    dragOver = false;
    const files = Array.from(e.dataTransfer?.files || []);
    if (files.length > 0) {
      await attachFilesFromBrowser(files);
    }
  }

  function removeAttachment(idOrName: string) {
    attachments = attachments.filter(a => a.id !== idOrName && a.name !== idOrName);
  }

  async function handleSend() {
    if (!sess || sess.isGenerating || sending) return;
    const text = draft.trim();
    const quoteToSend = activeQuote.trim() || undefined;
    if (!text && attachments.length === 0 && !quoteToSend) return;

    const snapDraft = draft;
    const snapAtts = [...attachments];
    const snapQuote = activeQuote;
    draft = '';
    attachments = [];
    activeQuote = '';
    if (textareaEl) textareaEl.style.height = 'auto';

    sending = true;
    try {
      const ok = await sendSideQuestionMessage(sess.id, text, snapAtts, quoteToSend);
      if (!ok) {
        draft = snapDraft;
        attachments = snapAtts;
        activeQuote = snapQuote;
      }
    } finally {
      sending = false;
    }
  }

  async function handleStop() {
    if (!sess) return;
    await stopSideQuestion(sess.id);
  }

  function handleKeydown(e: KeyboardEvent) {
    if (e.key === 'Backspace' && draft === '' && activeQuote) {
      e.preventDefault();
      activeQuote = '';
      return;
    }
    if (e.key === 'Enter' && !e.shiftKey) {
      e.preventDefault();
      void handleSend();
    }
  }

  function toggleThinking(msgId: string) {
    openThinkingByMsg = { ...openThinkingByMsg, [msgId]: !(openThinkingByMsg[msgId] ?? false) };
  }
</script>

<div
  class="sq-panel-root"
  class:drag-over={dragOver}
  role="region"
  aria-label="Side Question"
  ondragover={e => { e.preventDefault(); dragOver = true; }}
  ondragleave={() => { dragOver = false; }}
  ondrop={handleDrop}
  in:fade={{ duration: 220, easing: cubicOut }}
>
  {#if !sess}
    <div class="sq-empty">
      <span class="sq-empty-ico">❝</span>
      <span>Side question session unavailable</span>
    </div>
  {:else}
    <div class="sq-header">
      <div class="sq-head-left">
        <span class="sq-head-ico" class:running={sess.status === 'running'}>❝</span>
        <span class="sq-head-name">Side Question</span>
      </div>
      <div class="sq-head-right">
        <span class="sq-status-pill" class:running={sess.status === 'running'}>
          {#if sess.status === 'running'}
            Working for {fmtDuration(sess.timerSecs)}
          {:else if sess.status === 'completed'}
            Completed
          {:else if sess.status === 'error'}
            Error
          {:else}
            Ready
          {/if}
        </span>
      </div>
    </div>

    <div class="sq-conversation" bind:this={messagesEl}>
      {#each sess.messages as msg (msg.id)}
        {#if msg.role === 'user'}
          <div class="sq-user-row sq-msg-in">
            {#if msg.attachments && msg.attachments.length > 0}
              <div class="sq-msg-atts">
                {#each msg.attachments as att (att.id)}
                  {#if att.kind === 'image' && att.previewUrl}
                    <img src={att.previewUrl} alt={att.name} class="sq-msg-thumb" />
                  {:else}
                    <span class="sq-msg-file-chip">
                      <FileTypeIcon fileName={att.name} class="w-3.5 h-3.5" />
                      <span>{att.name}</span>
                    </span>
                  {/if}
                {/each}
              </div>
            {/if}
            {#if msg.content || msg.quotedText}
              <div class="sq-user-pill">
                {#if msg.quotedText}
                  <span class="sq-inline-quote in-msg">
                    <span class="sq-quote-ico">❝</span>
                    <span class="sq-quote-lbl">{formatQuoteLabel(msg.quotedText)}</span>
                  </span>
                {/if}
                {#if msg.content}
                  <span>{msg.content}</span>
                {/if}
              </div>
            {/if}
          </div>
        {:else}
          {@const isActiveTurn = sess.isGenerating && sess.activeTurnId === msg.id}
          {@const thinkOpen = openThinkingByMsg[msg.id] ?? isActiveTurn}
          <div class="sq-asst-row sq-msg-in">
            {#if isActiveTurn}
              <div class="sq-work-head">
                <WorkingGlyph size={16} />
                <button
                  type="button"
                  class="sq-work-btn"
                  onclick={() => msg.reasoning && toggleThinking(msg.id)}
                >
                  <span class="sq-work-wave">Working for {fmtDuration(sess.timerSecs)}</span>
                  {#if msg.reasoning}
                    <span class="sq-chev" class:open={thinkOpen}>
                      <Icon name="chevron" size={11} />
                    </span>
                  {/if}
                </button>
              </div>
            {:else if msg.reasoning || msg.durationSecs}
              <div class="sq-work-head">
                <button
                  type="button"
                  class="sq-work-btn done"
                  onclick={() => msg.reasoning && toggleThinking(msg.id)}
                >
                  <span>Thought for {fmtDuration(msg.durationSecs || 1)}</span>
                  {#if msg.reasoning}
                    <span class="sq-chev" class:open={thinkOpen}>
                      <Icon name="chevron" size={11} />
                    </span>
                  {/if}
                </button>
              </div>
            {/if}

            {#if msg.reasoning && thinkOpen}
              <div class="sq-thinking-card" transition:slide={{ duration: 180, easing: cubicOut }}>
                {msg.reasoning}
              </div>
            {/if}

            {#if msg.content}
              <div class="sq-answer-body">
                <Markdown
                  source={msg.content}
                  enableFileChips={true}
                  knownFiles={Object.keys($sessionFiles)}
                  onOpenFile={(p, line) => openFileTab(p, { line })}
                />
              </div>
            {/if}

            {#if msg.error}
              <div class="sq-error-banner">
                <strong>Error:</strong> {msg.error}
              </div>
            {/if}

            {#if msg.wasStopped && !isActiveTurn}
              <div class="sq-stopped-info">
                <span class="sq-stopped-icon"><Icon name="info" size={13} /></span>
                <span class="sq-stopped-text">The generation was stopped by you!</span>
              </div>
            {/if}
          </div>
        {/if}
      {/each}
    </div>

    <div class="sq-docked-input">
      <input
        bind:this={fileInputEl}
        type="file"
        multiple
        accept={ALL_ACCEPT_EXTS}
        class="sq-hidden-file"
        onchange={handleFileInputChange}
      />

      <div class="sq-input-pill">
        {#if attachments.length > 0}
          <div class="sq-attach-strip">
            {#each attachments as att (att.id)}
              <div class="sq-attach-chip">
                {#if att.kind === 'image' && att.previewUrl}
                  <img src={att.previewUrl} alt={att.name} class="sq-attach-thumb" />
                {:else}
                  <FileTypeIcon fileName={att.name} class="w-3.5 h-3.5" />
                {/if}
                <span class="sq-attach-name">{att.name}</span>
                <button
                  type="button"
                  class="sq-attach-rm"
                  onclick={() => removeAttachment(att.id || att.name)}
                  aria-label="Remove attachment"
                >
                  ×
                </button>
              </div>
            {/each}
          </div>
        {/if}

        <div class="sq-composer-flow">
          {#if activeQuote}
            <span class="sq-inline-quote">
              <span class="sq-quote-ico">❝</span>
              <span class="sq-quote-lbl">{formatQuoteLabel(activeQuote)}</span>
              <button
                type="button"
                class="sq-quote-rm"
                onclick={() => { activeQuote = ''; textareaEl?.focus(); }}
                aria-label="Remove quote"
              >
                ×
              </button>
            </span>
          {/if}
          <textarea
            bind:this={textareaEl}
            bind:value={draft}
            rows="1"
            class="sq-textarea"
            placeholder={activeQuote ? 'Ask about this...' : 'Ask anything...'}
            disabled={sess.isGenerating}
            oninput={autoResize}
            onkeydown={handleKeydown}
            onpaste={handlePaste}
          ></textarea>
        </div>

        <div class="sq-input-bottom">
          <div class="sq-input-left">
            <button
              type="button"
              class="sq-attach-btn"
              onclick={pickAttachments}
              disabled={sess.isGenerating}
              title="Attach files or images"
              aria-label="Attach files or images"
            >
              <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
                <line x1="12" y1="5" x2="12" y2="19" />
                <line x1="5" y1="12" x2="19" y2="12" />
              </svg>
            </button>
            <div class="sq-model-wrap">
              <ModelSelect />
            </div>
          </div>

          <div class="sq-input-actions">
            {#if sess.isGenerating}
              <button
                type="button"
                class="sq-stop-btn"
                onclick={handleStop}
                title="Stop generation"
                aria-label="Stop generation"
              >
                <span class="sq-stop-sq"></span>
              </button>
            {:else}
              <button
                type="button"
                class="sq-send-btn"
                class:ready={canSend}
                disabled={!canSend}
                onclick={handleSend}
                title="Send message"
                aria-label="Send message"
              >
                <ArrowPlaneMorph
                  direction="up"
                  launching={false}
                  ready={canSend}
                  size={16}
                  strokeWidth={2.2}
                />
              </button>
            {/if}
          </div>
        </div>
      </div>
    </div>
  {/if}
</div>

<style>
  .sq-panel-root {
    position: relative;
    flex: 1;
    display: flex;
    flex-direction: column;
    height: 100%;
    min-height: 0;
    overflow: visible;
    background: transparent;
  }

  .sq-panel-root.drag-over::after {
    content: 'Drop files or images to attach';
    position: absolute;
    inset: 10px;
    z-index: 40;
    border: 1.5px dashed rgba(123, 178, 255, 0.65);
    border-radius: 14px;
    background: rgba(15, 23, 38, 0.72);
    backdrop-filter: blur(8px);
    display: flex;
    align-items: center;
    justify-content: center;
    color: #dbeafe;
    font-size: 13px;
    font-weight: 500;
    pointer-events: none;
  }

  .sq-empty {
    flex: 1;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 10px;
    color: rgba(255, 255, 255, 0.45);
    font-size: 13px;
  }

  .sq-empty-ico {
    font-size: 20px;
    color: #7bb2ff;
  }

  :global(.light-theme) .sq-empty {
    color: rgba(15, 23, 42, 0.48);
  }

  .sq-header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    padding: 10px 14px 6px;
    flex-shrink: 0;
  }

  .sq-head-left {
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
  }

  .sq-head-ico {
    font-size: 14px;
    color: #7bb2ff;
    line-height: 1;
  }

  .sq-head-ico.running {
    animation: sq-pulse 1.5s ease-in-out infinite;
  }

  @keyframes sq-pulse {
    0%, 100% { opacity: 1; }
    50% { opacity: 0.45; }
  }

  .sq-head-name {
    font-size: 13.5px;
    font-weight: 600;
    color: #f3f4f6;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  :global(.light-theme) .sq-head-name {
    color: #0f172a;
  }

  .sq-access-badge {
    font-size: 10.5px;
    font-weight: 600;
    color: rgba(255, 255, 255, 0.65);
    background: rgba(255, 255, 255, 0.08);
    padding: 2px 7px;
    border-radius: 999px;
    flex-shrink: 0;
  }

  :global(.light-theme) .sq-access-badge {
    color: rgba(0, 0, 0, 0.62);
    background: rgba(0, 0, 0, 0.07);
  }

  .sq-head-right {
    display: flex;
    align-items: center;
    gap: 6px;
    flex-shrink: 0;
  }

  .sq-status-pill {
    font-size: 11px;
    font-weight: 500;
    color: rgba(255, 255, 255, 0.56);
    padding: 2px 8px;
    border-radius: 999px;
    background: rgba(255, 255, 255, 0.05);
    white-space: nowrap;
  }

  .sq-status-pill.running {
    color: #b7d5ff;
    background: rgba(92, 152, 255, 0.14);
  }

  :global(.light-theme) .sq-status-pill {
    color: rgba(15, 23, 42, 0.62);
    background: rgba(15, 23, 42, 0.06);
  }

  :global(.light-theme) .sq-status-pill.running {
    color: #1d4ed8;
    background: rgba(59, 130, 246, 0.12);
  }

  .sq-conversation {
    position: relative;
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    overflow-x: hidden;
    padding: 16px 14px 124px;
    display: flex;
    flex-direction: column;
    gap: 12px;
    -webkit-mask-image: linear-gradient(
      to bottom,
      transparent 0px,
      #000 28px,
      #000 calc(100% - 108px),
      transparent calc(100% - 14px)
    );
    mask-image: linear-gradient(
      to bottom,
      transparent 0px,
      #000 28px,
      #000 calc(100% - 108px),
      transparent calc(100% - 14px)
    );
  }

  .sq-msg-in {
    animation: sq-msg-enter 320ms cubic-bezier(0.16, 1, 0.3, 1) both;
  }

  @keyframes sq-msg-enter {
    from {
      opacity: 0;
      filter: blur(6px);
      transform: translateY(10px);
    }
    to {
      opacity: 1;
      filter: blur(0px);
      transform: translateY(0);
    }
  }

  .sq-parent-row {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 4px;
  }

  .sq-parent-cap {
    font-size: 10.5px;
    font-weight: 600;
    letter-spacing: 0.02em;
    color: rgba(255, 255, 255, 0.42);
    padding-left: 2px;
  }

  :global(.light-theme) .sq-parent-cap {
    color: rgba(15, 23, 42, 0.48);
  }

  .sq-parent-pill {
    max-width: 94%;
    text-align: left;
    font-size: 12.5px;
    line-height: 1.45;
    color: rgba(255, 255, 255, 0.92);
    background: rgba(255, 255, 255, 0.07);
    border: none !important;
    outline: none !important;
    border-radius: 16px;
    padding: 9px 12px;
    cursor: pointer;
    white-space: pre-wrap;
    word-break: break-word;
    display: -webkit-box;
    -webkit-line-clamp: 4;
    line-clamp: 4;
    -webkit-box-orient: vertical;
    overflow: hidden;
    transition: background 140ms ease;
  }

  .sq-parent-pill.expanded {
    display: block;
    -webkit-line-clamp: unset;
    line-clamp: unset;
    max-height: 260px;
    overflow-y: auto;
  }

  .sq-parent-pill:hover {
    background: rgba(255, 255, 255, 0.1);
  }

  :global(.light-theme) .sq-parent-pill {
    color: #111111;
    background: rgba(0, 0, 0, 0.06);
  }

  .sq-user-row {
    display: flex;
    flex-direction: column;
    align-items: flex-end;
    gap: 6px;
  }

  .sq-msg-atts {
    display: flex;
    flex-wrap: wrap;
    justify-content: flex-end;
    gap: 6px;
    max-width: 88%;
  }

  .sq-msg-thumb {
    max-width: 160px;
    max-height: 120px;
    border-radius: 10px;
    object-fit: cover;
    border: 1px solid rgba(255, 255, 255, 0.12);
  }

  .sq-msg-file-chip {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    padding: 4px 9px;
    border-radius: 8px;
    font-size: 11.5px;
    color: rgba(255, 255, 255, 0.85);
    background: rgba(255, 255, 255, 0.07);
    border: 1px solid rgba(255, 255, 255, 0.1);
  }

  :global(.light-theme) .sq-msg-file-chip {
    color: #0f172a;
    background: rgba(15, 23, 42, 0.05);
    border-color: rgba(15, 23, 42, 0.1);
  }

  .sq-user-pill {
    max-width: 86%;
    font-size: 12.5px;
    line-height: 1.45;
    color: #ffffff;
    background: rgba(255, 255, 255, 0.14);
    border: none !important;
    border-radius: 16px;
    padding: 8px 12px;
    white-space: pre-wrap;
    word-break: break-word;
  }

  :global(.light-theme) .sq-user-pill {
    color: #111111;
    background: rgba(0, 0, 0, 0.08);
  }

  .sq-asst-row {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 8px;
    min-width: 0;
  }

  .sq-work-head {
    display: flex;
    align-items: center;
    gap: 7px;
  }

  .sq-work-btn {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    border: none;
    background: transparent;
    padding: 0;
    font-size: 12px;
    font-weight: 500;
    color: rgba(255, 255, 255, 0.65);
    cursor: pointer;
  }

  .sq-work-btn.done {
    color: rgba(255, 255, 255, 0.48);
  }

  :global(.light-theme) .sq-work-btn {
    color: rgba(15, 23, 42, 0.68);
  }

  :global(.light-theme) .sq-work-btn.done {
    color: rgba(15, 23, 42, 0.5);
  }

  .sq-work-wave {
    background: linear-gradient(90deg, rgba(255, 255, 255, 0.55), #ffffff, rgba(255, 255, 255, 0.55));
    background-size: 200% 100%;
    -webkit-background-clip: text;
    background-clip: text;
    color: transparent;
    animation: sq-shimmer 2s linear infinite;
  }

  :global(.light-theme) .sq-work-wave {
    background: linear-gradient(90deg, rgba(15, 23, 42, 0.55), #0f172a, rgba(15, 23, 42, 0.55));
    background-size: 200% 100%;
    -webkit-background-clip: text;
    background-clip: text;
    color: transparent;
  }

  @keyframes sq-shimmer {
    0% { background-position: 200% 0; }
    100% { background-position: -200% 0; }
  }

  .sq-chev {
    display: inline-flex;
    transition: transform 150ms ease;
  }

  .sq-chev.open {
    transform: rotate(90deg);
  }

  .sq-thinking-card {
    width: 100%;
    font-size: 12px;
    line-height: 1.5;
    color: rgba(255, 255, 255, 0.55);
    background: rgba(255, 255, 255, 0.03);
    border-left: 2px solid rgba(255, 255, 255, 0.14);
    border-radius: 6px;
    padding: 7px 11px;
    white-space: pre-wrap;
    word-break: break-word;
    max-height: 220px;
    overflow-y: auto;
  }

  :global(.light-theme) .sq-thinking-card {
    color: rgba(15, 23, 42, 0.62);
    background: rgba(15, 23, 42, 0.03);
    border-left-color: rgba(15, 23, 42, 0.16);
  }

  .sq-answer-body {
    width: 100%;
    min-width: 0;
    font-size: 13.5px;
    line-height: 1.58;
    color: rgba(255, 255, 255, 0.92);
  }

  :global(.light-theme) .sq-answer-body {
    color: #0f172a;
  }

  .sq-error-banner {
    width: 100%;
    font-size: 12.5px;
    color: #fecaca;
    background: rgba(239, 68, 68, 0.12);
    border: 1px solid rgba(239, 68, 68, 0.25);
    border-radius: 9px;
    padding: 7px 11px;
  }

  :global(.light-theme) .sq-error-banner {
    color: #b91c1c;
    background: rgba(239, 68, 68, 0.08);
    border-color: rgba(239, 68, 68, 0.22);
  }

  .sq-stopped-info {
    display: inline-flex;
    align-items: center;
    gap: 7px;
    margin-top: 4px;
    padding-left: 2px;
    color: #8a8a8a;
    font-style: italic;
    font-size: 12.5px;
    line-height: 1.4;
  }

  .sq-stopped-icon {
    color: #8a8a8a;
    display: flex;
  }

  .sq-stopped-text {
    white-space: pre-wrap;
    font-style: italic;
    color: #8a8a8a;
  }

  .sq-docked-input {
    position: absolute;
    left: 0;
    right: 0;
    bottom: 0;
    z-index: 15;
    padding: 8px 14px 14px;
    background: transparent;
    border: none;
    pointer-events: none;
    display: flex;
    flex-direction: column;
    align-items: stretch;
  }

  .sq-hidden-file {
    display: none;
  }

  .sq-input-pill {
    pointer-events: auto;
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: 10px 12px 8px;
    border-radius: 26px;
    border: none !important;
    outline: none !important;
    background: rgba(24, 24, 24, 0.36);
    backdrop-filter: blur(14px);
    -webkit-backdrop-filter: blur(14px);
    box-shadow: 0 12px 36px rgba(0, 0, 0, 0.34);
    transition: background 240ms cubic-bezier(0.16, 1, 0.3, 1), box-shadow 240ms ease;
  }

  .sq-input-pill:focus-within {
    background: rgba(24, 24, 24, 0.5);
  }

  :global(.light-theme) .sq-input-pill {
    background: rgba(240, 240, 240, 0.54);
    box-shadow: 0 10px 28px rgba(0, 0, 0, 0.1);
  }

  :global(.light-theme) .sq-input-pill:focus-within {
    background: rgba(240, 240, 240, 0.72);
  }

  .sq-attach-strip {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    padding-bottom: 4px;
  }

  .sq-attach-chip {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    max-width: 180px;
    padding: 3px 7px;
    border-radius: 8px;
    background: rgba(255, 255, 255, 0.08);
    border: 1px solid rgba(255, 255, 255, 0.1);
    font-size: 11.5px;
    color: rgba(255, 255, 255, 0.88);
  }

  :global(.light-theme) .sq-attach-chip {
    background: rgba(15, 23, 42, 0.06);
    border-color: rgba(15, 23, 42, 0.1);
    color: #0f172a;
  }

  .sq-attach-thumb {
    width: 18px;
    height: 18px;
    border-radius: 4px;
    object-fit: cover;
  }

  .sq-attach-name {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .sq-attach-rm {
    border: none;
    background: transparent;
    color: inherit;
    opacity: 0.65;
    cursor: pointer;
    padding: 0 2px;
    font-size: 13px;
    line-height: 1;
  }

  .sq-attach-rm:hover {
    opacity: 1;
  }

  .sq-composer-flow {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
    width: 100%;
    padding: 2px 4px;
  }

  .sq-inline-quote {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    padding: 2px 7px;
    border-radius: 8px;
    background: rgba(123, 178, 255, 0.12);
    color: #7bb2ff;
    font-size: 12.5px;
    font-weight: 500;
    line-height: 1.35;
    max-width: 100%;
    flex-shrink: 0;
  }

  .sq-inline-quote.in-msg {
    margin-right: 6px;
    vertical-align: baseline;
  }

  .sq-quote-ico {
    font-size: 11px;
    opacity: 0.9;
    flex-shrink: 0;
  }

  .sq-quote-lbl {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    max-width: 220px;
  }

  .sq-quote-rm {
    border: none;
    background: transparent;
    color: inherit;
    opacity: 0.65;
    cursor: pointer;
    padding: 0 1px;
    font-size: 13px;
    line-height: 1;
  }

  .sq-quote-rm:hover {
    opacity: 1;
  }

  .sq-textarea {
    flex: 1;
    min-width: 120px;
    border: none;
    outline: none;
    resize: none;
    background: transparent;
    color: #f3f4f6;
    font-size: 13px;
    line-height: 1.45;
    padding: 0;
    max-height: 160px;
    font-family: inherit;
  }

  .sq-textarea::placeholder {
    color: rgba(255, 255, 255, 0.38);
  }

  :global(.light-theme) .sq-textarea {
    color: #0f172a;
  }

  :global(.light-theme) .sq-textarea::placeholder {
    color: rgba(15, 23, 42, 0.42);
  }

  .sq-input-bottom {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    padding-top: 2px;
  }

  .sq-input-left {
    display: flex;
    align-items: center;
    gap: 4px;
    min-width: 0;
  }

  .sq-attach-btn {
    width: 28px;
    height: 28px;
    border-radius: 999px;
    border: none;
    background: transparent;
    color: rgba(255, 255, 255, 0.6);
    display: inline-flex;
    align-items: center;
    justify-content: center;
    cursor: pointer;
    transition: background 140ms ease, color 140ms ease;
    flex-shrink: 0;
  }

  .sq-attach-btn:hover:not(:disabled) {
    background: rgba(255, 255, 255, 0.08);
    color: #ffffff;
  }

  .sq-attach-btn:disabled {
    opacity: 0.35;
    cursor: default;
  }

  :global(.light-theme) .sq-attach-btn {
    color: rgba(15, 23, 42, 0.58);
  }

  :global(.light-theme) .sq-attach-btn:hover:not(:disabled) {
    background: rgba(15, 23, 42, 0.07);
    color: #0f172a;
  }

  .sq-model-wrap {
    display: flex;
    align-items: center;
    min-width: 0;
  }

  .sq-input-actions {
    display: flex;
    align-items: center;
    gap: 6px;
    flex-shrink: 0;
  }

  .sq-send-btn,
  .sq-stop-btn {
    width: 30px;
    height: 30px;
    border-radius: 999px;
    border: none;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    cursor: pointer;
    transition: background 150ms ease, transform 120ms ease, opacity 150ms ease;
  }

  .sq-send-btn {
    background: rgba(255, 255, 255, 0.12);
    color: rgba(255, 255, 255, 0.4);
  }

  .sq-send-btn.ready {
    background: #ffffff;
    color: #0a0a0a;
  }

  .sq-send-btn:disabled {
    cursor: default;
    opacity: 0.5;
  }

  :global(.light-theme) .sq-send-btn {
    background: rgba(15, 23, 42, 0.08);
    color: rgba(15, 23, 42, 0.35);
  }

  :global(.light-theme) .sq-send-btn.ready {
    background: #0f172a;
    color: #ffffff;
  }

  .sq-stop-btn {
    background: #ffffff;
    color: #0a0a0a;
  }

  .sq-stop-sq {
    width: 10px;
    height: 10px;
    border-radius: 2px;
    background: currentColor;
  }

  :global(.light-theme) .sq-stop-btn {
    background: #0f172a;
    color: #ffffff;
  }
</style>
