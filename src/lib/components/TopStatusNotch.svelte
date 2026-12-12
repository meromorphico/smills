<script lang="ts">
  import { onDestroy, onMount, tick, untrack } from 'svelte';
  import {
    statusNotch,
    pauseNotchDismiss,
    resumeNotchDismiss,
    triggerNotchAction,
    type NotchKind,
    type NotchState,
  } from '../stores/statusNotch';

  export interface NotchSpringMetrics {
    width: number;
    height: number;
    visible: boolean;
  }

  let {
    onGeometryFrame,
  }: {
    onGeometryFrame?: (metrics: NotchSpringMetrics) => void;
  } = $props();

  const MAX_DISPLAY_CHARS = 220;

  type VisualPhase = 'closed' | 'entering' | 'open' | 'text-out' | 'anticipate' | 'collapsing';

  let phase = $state<VisualPhase>('closed');
  let displayed = $state<NotchState>({
    active: false,
    seq: 0,
    tag: null,
    kind: 'loading',
    title: '',
    description: '',
    etaLabel: null,
    rawDetail: null,
    autoDismissMs: null,
  });

  let contentVisible = $state(false);
  let contentPhase = $state<'in' | 'out'>('in');
  let cycleKey = $state(0);
  let notesExpanded = $state(false);
  let notesScrollEl = $state<HTMLDivElement | null>(null);
  let notesFadeTop = $state(0);
  let notesFadeBot = $state(0);

  const iconTranslateY = $derived(displayed.description ? 6 : 0);

  function updateNotesScrollFade() {
    if (!notesScrollEl) {
      notesFadeTop = 0;
      notesFadeBot = 0;
      return;
    }
    const { scrollTop, scrollHeight, clientHeight } = notesScrollEl;
    const maxScroll = Math.max(0, scrollHeight - clientHeight);
    notesFadeTop = maxScroll > 2 && scrollTop > 2 ? Math.min(18, scrollTop) : 0;
    notesFadeBot = maxScroll > 2 && maxScroll - scrollTop > 2 ? Math.min(18, maxScroll - scrollTop) : 0;
  }

  let measurerEl = $state<HTMLDivElement | null>(null);
  let descEl = $state<HTMLParagraphElement | null>(null);
  let isOverflowTruncated = $state(false);

  let isHovered = $state(false);
  let popoverHovered = $state(false);
  let showDetailCard = $state(false);
  let copied = $state(false);
  let hoverCloseTimer: ReturnType<typeof setTimeout> | null = null;
  let copyTimer: ReturnType<typeof setTimeout> | null = null;

  let curW = 260;
  let velW = 0;
  let curH = 0;
  let velH = 0;
  let targetW = 280;
  let targetH = 0;
  let stiffnessW = 240;
  let dampingW = 18;
  let stiffnessH = 240;
  let dampingH = 17.5;

  let settleW = $state(280);
  let settleH = $state(56);
  let rafId: number | null = null;
  let lastFrameTs = 0;

  let tReveal: ReturnType<typeof setTimeout> | null = null;
  let tSwap: ReturnType<typeof setTimeout> | null = null;
  let tExit1: ReturnType<typeof setTimeout> | null = null;
  let tExit2: ReturnType<typeof setTimeout> | null = null;
  let lastObservedSeq = 0;
  let lastObservedActive = false;

  function clearChoreoTimers() {
    if (tReveal) {
      clearTimeout(tReveal);
      tReveal = null;
    }
    if (tSwap) {
      clearTimeout(tSwap);
      tSwap = null;
    }
    if (tExit1) {
      clearTimeout(tExit1);
      tExit1 = null;
    }
    if (tExit2) {
      clearTimeout(tExit2);
      tExit2 = null;
    }
  }

  function stepSpring() {
    const now = performance.now();
    const dt = lastFrameTs ? Math.min(0.032, Math.max(0.004, (now - lastFrameTs) / 1000)) : 1 / 60;
    lastFrameTs = now;

    const subDt = dt / 2;
    for (let i = 0; i < 2; i++) {
      const fW = -stiffnessW * (curW - targetW) - dampingW * velW;
      velW += fW * subDt;
      curW += velW * subDt;

      const fH = -stiffnessH * (curH - targetH) - dampingH * velH;
      velH += fH * subDt;
      curH += velH * subDt;

      if (curH < 0) {
        curH = 0;
        if (velH < 0) velH = 0;
      }
    }

    const doneW = Math.abs(curW - targetW) < 0.2 && Math.abs(velW) < 0.8;
    const doneH = Math.abs(curH - targetH) < 0.2 && Math.abs(velH) < 0.8;

    if (doneW && doneH) {
      curW = targetW;
      velW = 0;
      curH = targetH;
      velH = 0;
    }

    if (phase === 'collapsing' && curH <= 0.35 && targetH === 0) {
      curH = 0;
      velH = 0;
      phase = 'closed';
    }

    const isVisible = curH > 0.25 || phase !== 'closed';
    onGeometryFrame?.({
      width: curW,
      height: Math.max(0, curH),
      visible: isVisible,
    });

    if (doneW && doneH && (phase === 'closed' || phase === 'open' || phase === 'entering')) {
      if (phase === 'entering') phase = 'open';
      rafId = null;
      lastFrameTs = 0;
      return;
    }

    rafId = requestAnimationFrame(stepSpring);
  }

  function ensureSpringRunning() {
    if (rafId === null) {
      lastFrameTs = 0;
      rafId = requestAnimationFrame(stepSpring);
    }
  }

  async function measureAndAim(forEtaOnly = false, isNotesToggle = false) {
    await tick();
    if (!measurerEl) return;
    const rect = measurerEl.getBoundingClientRect();
    const maxW = notesExpanded ? 480 : 450;
    const maxH = notesExpanded
      ? Math.min(370, Math.floor(window.innerHeight * 0.52))
      : displayed.actions?.length
        ? Math.min(165, Math.floor(window.innerHeight * 0.35))
        : 132;
    const nextW = Math.min(maxW, Math.max(256, Math.ceil(rect.width) + (displayed.kind === 'loading' ? 8 : 0)));
    const nextH = Math.min(maxH, Math.max(48, Math.ceil(rect.height)));

    settleW = nextW;
    settleH = nextH;

    if (phase === 'entering' || phase === 'open' || phase === 'text-out') {
      targetW = nextW;
      targetH = nextH;
      if (!forEtaOnly) {
        if (isNotesToggle) {
          stiffnessW = 195;
          dampingW = 21;
          stiffnessH = 195;
          dampingH = 20;
        } else {
          stiffnessW = 240;
          dampingW = 18;
          stiffnessH = 240;
          dampingH = 17.5;
        }
      }
      ensureSpringRunning();
    }

    if (descEl) {
      isOverflowTruncated =
        descEl.scrollHeight > descEl.clientHeight + 1 ||
        descEl.scrollWidth > descEl.clientWidth + 1;
    } else {
      isOverflowTruncated = false;
    }
  }

  function startOpenSequence(nextState: NotchState) {
    clearChoreoTimers();
    showDetailCard = false;
    notesExpanded = Boolean(nextState.expandNotes);
    displayed = { ...nextState };
    cycleKey += 1;
    contentPhase = 'in';

    const wasClosed = phase === 'closed' || (phase === 'collapsing' && curH < 6);
    phase = 'entering';

    tick().then(async () => {
      await measureAndAim();
      if (wasClosed) {
        curW = Math.max(170, settleW * 0.72);
        velW = 0;
        curH = 0;
        velH = 0;
        contentVisible = false;
        stiffnessW = 235;
        dampingW = 17.2;
        stiffnessH = 245;
        dampingH = 17.0;
        targetW = settleW;
        targetH = settleH;
        ensureSpringRunning();

        tReveal = setTimeout(() => {
          tReveal = null;
          if (phase === 'entering' || phase === 'open') {
            contentVisible = true;
            void tick().then(() => {
              if (descEl) {
                isOverflowTruncated =
                  descEl.scrollHeight > descEl.clientHeight + 1 ||
                  descEl.scrollWidth > descEl.clientWidth + 1;
              }
            });
          }
        }, 150);
      } else {

        contentVisible = true;
        stiffnessW = 250;
        dampingW = 18;
        stiffnessH = 250;
        dampingH = 17.5;
        targetW = settleW;
        targetH = settleH;
        ensureSpringRunning();
      }
    });
  }

  function startSwapSequence(nextState: NotchState) {
    clearChoreoTimers();
    showDetailCard = false;

    if (!contentVisible || phase === 'anticipate' || phase === 'collapsing') {
      startOpenSequence(nextState);
      return;
    }

    phase = 'open';
    contentPhase = 'out';

    tSwap = setTimeout(() => {
      tSwap = null;
      notesExpanded = Boolean(nextState.expandNotes);
      displayed = { ...nextState };
      cycleKey += 1;
      contentPhase = 'in';
      contentVisible = true;
      void measureAndAim();
    }, 210);
  }

  function startCloseSequence() {
    clearChoreoTimers();
    showDetailCard = false;
    notesExpanded = false;
    isHovered = false;
    popoverHovered = false;

    if (phase === 'closed' || phase === 'collapsing') return;

    phase = 'text-out';
    contentPhase = 'out';

    tExit1 = setTimeout(() => {
      tExit1 = null;
      contentVisible = false;

      phase = 'anticipate';
      stiffnessW = 360;
      dampingW = 18;
      stiffnessH = 360;
      dampingH = 18;
      targetW = settleW + 18;
      targetH = settleH + 6;
      ensureSpringRunning();

      tExit2 = setTimeout(() => {
        tExit2 = null;
        phase = 'collapsing';
        stiffnessW = 280;
        dampingW = 25;
        stiffnessH = 310;
        dampingH = 26;
        targetW = Math.max(150, settleW * 0.74);
        targetH = 0;
        ensureSpringRunning();
      }, 145);
    }, 230);
  }

  $effect(() => {
    const st = $statusNotch;
    untrack(() => {
      if (st.active) {
        if (!lastObservedActive || phase === 'closed' || phase === 'collapsing' || phase === 'anticipate') {
          startOpenSequence(st);
        } else if (st.seq !== lastObservedSeq) {
          startSwapSequence(st);
        } else {

          displayed = { ...st };
          void measureAndAim(true);
        }
      } else if (lastObservedActive) {
        startCloseSequence();
      }
      lastObservedSeq = st.seq;
      lastObservedActive = st.active;
    });
  });

  interface WordItem {
    text: string;
    idx: number;
  }

  function buildWordList(text: string, maxChars = 140): { words: WordItem[]; truncatedByLen: boolean } {
    const clean = (text || '').trim();
    const truncatedByLen = clean.length > maxChars;
    const clipped = truncatedByLen ? clean.slice(0, maxChars - 1).trimEnd() + '…' : clean;
    const parts = clipped.split(/\s+/).filter(Boolean);
    return {
      words: parts.map((w, idx) => ({ text: w, idx })),
      truncatedByLen,
    };
  }

  const titleWords = $derived(buildWordList(displayed.title, 80));
  const descDisplayText = $derived.by(() => {
    if (displayed.kind === 'loading') {
      return `${displayed.description || 'Loading into memory'},`;
    }
    return displayed.description || '';
  });
  const descWords = $derived(buildWordList(descDisplayText, MAX_DISPLAY_CHARS));

  const titleDelayStep = $derived(
    contentPhase === 'out'
      ? Math.min(24, Math.max(12, Math.round(90 / Math.max(1, titleWords.words.length))))
      : Math.min(42, Math.max(18, Math.round(140 / Math.max(1, titleWords.words.length))))
  );

  const descDelayStep = $derived(
    contentPhase === 'out'
      ? Math.min(18, Math.max(8, Math.round(90 / Math.max(1, descWords.words.length))))
      : Math.min(28, Math.max(12, Math.round(160 / Math.max(1, descWords.words.length))))
  );

  const hasDetailPanel = $derived.by(() => {
    if (!displayed.rawDetail) return false;
    if (descWords.truncatedByLen || isOverflowTruncated) return true;
    return displayed.kind === 'error' && displayed.rawDetail.trim() !== displayed.description.trim();
  });

  function onNotchMouseEnter() {
    isHovered = true;
    pauseNotchDismiss();
    if (hoverCloseTimer) {
      clearTimeout(hoverCloseTimer);
      hoverCloseTimer = null;
    }
    if (hasDetailPanel && contentVisible && contentPhase === 'in') {
      showDetailCard = true;
    }
  }

  function onNotchMouseLeave() {
    isHovered = false;
    if (!popoverHovered) resumeNotchDismiss();
    if (hoverCloseTimer) clearTimeout(hoverCloseTimer);
    hoverCloseTimer = setTimeout(() => {
      if (!isHovered && !popoverHovered) {
        showDetailCard = false;
      }
    }, 150);
  }

  function onPopoverMouseEnter() {
    popoverHovered = true;
    pauseNotchDismiss();
    if (hoverCloseTimer) {
      clearTimeout(hoverCloseTimer);
      hoverCloseTimer = null;
    }
  }

  function onPopoverMouseLeave() {
    popoverHovered = false;
    if (!isHovered) resumeNotchDismiss();
    if (hoverCloseTimer) clearTimeout(hoverCloseTimer);
    hoverCloseTimer = setTimeout(() => {
      if (!isHovered && !popoverHovered) {
        showDetailCard = false;
      }
    }, 140);
  }

  async function copyFullError() {
    if (!displayed.rawDetail) return;
    try {
      await navigator.clipboard.writeText(displayed.rawDetail);
      copied = true;
      if (copyTimer) clearTimeout(copyTimer);
      copyTimer = setTimeout(() => (copied = false), 1400);
    } catch {}
  }

  onMount(() => {
    onGeometryFrame?.({ width: 260, height: 0, visible: false });
  });

  onDestroy(() => {
    clearChoreoTimers();
    if (hoverCloseTimer) clearTimeout(hoverCloseTimer);
    if (copyTimer) clearTimeout(copyTimer);
    if (rafId !== null) cancelAnimationFrame(rafId);
  });
</script>

<div class="notch-measurer" bind:this={measurerEl} aria-hidden="true">
  <div class="notch-inner">
    <div class="notch-header">
      <span class="notch-icon-slot"></span>
      <div class="notch-text-col">
        <div class="notch-title">{displayed.title || 'Starting model...'}</div>
        {#if displayed.kind === 'loading'}
          <div class="notch-desc">
            {displayed.description || 'Loading into memory'}, {displayed.etaLabel || '~8s'} left
          </div>
        {:else if displayed.description}
          <div class="notch-desc">{displayed.description}</div>
        {/if}
      </div>
    </div>
    {#if notesExpanded && displayed.notesBullets && displayed.notesBullets.length > 0}
      <div class="notch-notes-drawer">
        <div class="notch-notes-scroll">
          <ul class="notch-notes-list">
            {#each displayed.notesBullets as item, idx (idx)}
              <li class="notch-note-item">
                <span class="notch-note-dot"></span>
                <span>{item}</span>
              </li>
            {/each}
          </ul>
        </div>
      </div>
    {/if}
    {#if displayed.actions && displayed.actions.length > 0}
      <div class="notch-actions">
        {#each displayed.actions as act (act.id)}
          <span class="notch-action-btn {act.variant === 'primary' ? 'notch-action-primary' : 'notch-action-secondary'}">
            {act.id === 'whats-new' && notesExpanded ? 'Hide notes' : act.label}
          </span>
        {/each}
      </div>
    {/if}
  </div>
</div>

{#if phase !== 'closed'}

  <div
    class="notch-stage"
    class:is-error={displayed.kind === 'error'}
    class:is-loading={displayed.kind === 'loading' || displayed.kind === 'unloading'}
    role="status"
    aria-live="polite"
    onmouseenter={onNotchMouseEnter}
    onmouseleave={onNotchMouseLeave}
  >
    <div class="notch-clip-box">
      {#if contentVisible}
        {#key cycleKey}
          <div
            class="notch-inner"
            class:is-out={contentPhase === 'out'}
            style="width: {Math.max(216, settleW - 40)}px;"
          >
            <div class="notch-header">
              <span
                class="notch-icon-slot"
                class:is-error={displayed.kind === 'error'}
                class:is-loading={displayed.kind === 'loading' || displayed.kind === 'unloading'}
                class:is-success={displayed.kind === 'success'}
                style="transform: translateY({iconTranslateY}px);"
              >
                {#if displayed.kind === 'success'}
                  <svg width="19" height="19" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
                    <circle cx="12" cy="12" r="9.5" />
                    <path d="M8.5 12.4 L10.9 14.8 L15.8 9.6" />
                  </svg>
                {:else if displayed.kind === 'update'}
                  <svg width="19" height="19" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
                    <circle cx="12" cy="12" r="9.5" />
                    <path d="M12 8v6.5" />
                    <path d="M9.2 12.2L12 15l2.8-2.8" />
                  </svg>
                {:else}
                  <svg width="19" height="19" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
                    <circle cx="12" cy="12" r="9.5" />
                    <path d="M12 7.8v5.1" />
                    <circle cx="12" cy="16.1" r="0.9" fill="currentColor" stroke="none" />
                  </svg>
                {/if}
              </span>

              <div class="notch-text-col">

                <div class="notch-title">
                  {#each titleWords.words as w, wi (wi)}
                    <span
                      class="n-word"
                      style="--delay: {w.idx * titleDelayStep}ms;"
                    >{w.text}</span>{#if wi < titleWords.words.length - 1}{' '}{/if}
                  {/each}
                </div>

                {#if displayed.kind === 'loading'}
                  <p class="notch-desc notch-desc-loading">
                    {#each descWords.words as w, wi (wi)}
                      <span
                        class="n-word"
                        style="--delay: {30 + w.idx * descDelayStep}ms;"
                      >{w.text}</span>{' '}{/each}<span
                      class="n-word eta-group"
                      style="--delay: {30 + descWords.words.length * descDelayStep}ms;"
                    ><span class="eta-value">{displayed.etaLabel ?? '~3s'}</span> left</span>
                  </p>
                {:else if displayed.description}
                  <p class="notch-desc" class:is-info={displayed.kind === 'info'} bind:this={descEl}>
                    <span class="notch-desc-flow">{#each descWords.words as w, wi (wi)}<span
                        class="n-word"
                        style="--delay: {30 + w.idx * descDelayStep}ms;"
                      >{w.text}</span>{#if wi < descWords.words.length - 1}{' '}{/if}{/each}</span>
                  </p>
                {/if}
              </div>
            </div>

            {#if displayed.notesBullets && displayed.notesBullets.length > 0}
              <div class="notch-notes-reveal" class:is-open={notesExpanded}>
                <div class="notch-notes-reveal-inner">
                  <div class="notch-notes-drawer">
                    <div
                      class="notch-notes-scroll"
                      bind:this={notesScrollEl}
                      onscroll={updateNotesScrollFade}
                      style="--scroll-fade-top: {notesFadeTop}px; --scroll-fade-bot: {notesFadeBot}px;"
                    >
                      <ul class="notch-notes-list">
                        {#each displayed.notesBullets as item, idx (idx)}
                          <li class="notch-note-item">
                            <span class="notch-note-dot"></span>
                            <span>{item}</span>
                          </li>
                        {/each}
                      </ul>
                    </div>
                  </div>
                </div>
              </div>
            {/if}

            {#if displayed.actions && displayed.actions.length > 0}
              <div
                class="notch-actions n-word"
                style="--delay: {contentPhase === 'out' ? 0 : 70 + descWords.words.length * descDelayStep}ms;"
              >
                {#each displayed.actions as act (act.id)}
                  <button
                    type="button"
                    class="notch-action-btn {act.variant === 'primary' ? 'notch-action-primary' : 'notch-action-secondary'}"
                    onclick={async () => {
                      if (act.id === 'whats-new') {
                        notesExpanded = !notesExpanded;
                        await measureAndAim(false, true);
                        void tick().then(updateNotesScrollFade);
                      } else {
                        triggerNotchAction(displayed.seq, act.id);
                      }
                    }}
                  >
                    {act.id === 'whats-new' && notesExpanded ? 'Hide notes' : act.label}
                  </button>
                {/each}
              </div>
            {/if}
          </div>
        {/key}
      {/if}
    </div>

    {#if showDetailCard && hasDetailPanel && displayed.rawDetail}
      <div
        class="notch-error-popover"
        role="region"
        aria-label="Full error details"
        onmouseenter={onPopoverMouseEnter}
        onmouseleave={onPopoverMouseLeave}
      >
        <div class="notch-pop-head">
          <span class="notch-pop-label">Full details</span>
          <button type="button" class="notch-pop-copy" onclick={copyFullError}>
            {copied ? 'Copied' : 'Copy'}
          </button>
        </div>
        <div class="notch-pop-body">{displayed.rawDetail}</div>
      </div>
    {/if}
  </div>
{/if}

<style>
  .notch-measurer {
    position: fixed;
    top: -9999px;
    left: -9999px;
    visibility: hidden;
    pointer-events: none;
    width: max-content;
    max-width: 440px;
    min-width: 256px;
    padding: 6px 20px 10px;
    box-sizing: border-box;
  }

  .notch-stage {
    position: absolute;
    left: var(--notch-x, 50%);
    top: var(--notch-y, 5px);
    width: var(--notch-w, 300px);
    height: var(--notch-h, 54px);
    z-index: 450;
    pointer-events: auto;
    -webkit-app-region: no-drag;
    display: flex;
    align-items: center;
    justify-content: center;
    box-sizing: border-box;
  }

  .notch-clip-box {
    width: 100%;
    height: 100%;
    padding: 6px 20px 10px;
    display: flex;
    align-items: center;
    justify-content: center;
    overflow: hidden;
    border-bottom-left-radius: var(--notch-r-bot, 22px);
    border-bottom-right-radius: var(--notch-r-bot, 22px);
    box-sizing: border-box;
  }

  .notch-inner {
    display: flex;
    flex-direction: column;
    align-items: stretch;
    width: 100%;
    flex-shrink: 0;
    min-width: 0;
  }

  .notch-header {
    display: flex;
    align-items: flex-start;
    gap: 11px;
    width: 100%;
    min-width: 0;
  }

  .notch-icon-slot {
    width: 22px;
    height: 22px;
    flex-shrink: 0;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    color: var(--shell-text, #f5f5f5);
    transition: transform 420ms cubic-bezier(0.22, 1, 0.36, 1), opacity 220ms ease;
    animation: notch-blur-in 360ms cubic-bezier(0.22, 1, 0.36, 1) both;
  }

  .notch-icon-slot.is-loading {
    animation:
      notch-blur-in 360ms cubic-bezier(0.22, 1, 0.36, 1) both,
      notch-icon-breathe 2.1s ease-in-out 360ms infinite;
  }

  .notch-icon-slot.is-error {
    color: #ff5566;
  }

  :global(.light-theme) .notch-icon-slot.is-error {
    color: #dc2626;
  }

  .notch-inner.is-out .notch-icon-slot {
    animation: notch-blur-out 210ms cubic-bezier(0.4, 0, 0.2, 1) both;
  }

  .notch-text-col {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
    flex: 1;
  }

  .notch-title {
    font-family: var(--font-sans);
    font-size: 13px;
    font-weight: 600;
    letter-spacing: -0.012em;
    line-height: 1.25;
    color: var(--shell-text, #f5f5f5);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .notch-desc {
    margin: 0;
    font-family: var(--font-sans);
    font-size: 12px;
    font-weight: 400;
    line-height: 1.35;
    letter-spacing: -0.005em;
    color: var(--shell-text-dim, rgba(255, 255, 255, 0.78));
    display: -webkit-box;
    -webkit-line-clamp: 4;
    line-clamp: 4;
    -webkit-box-orient: vertical;
    overflow: hidden;
    text-overflow: ellipsis;
    overflow-wrap: anywhere;
  }

  .notch-desc.is-info {
    display: block;
    -webkit-line-clamp: unset;
    line-clamp: unset;
  }

  .notch-desc-flow {
    display: inline;
  }

  .notch-desc-loading {
    display: block;
    white-space: nowrap;
  }

  .n-word {
    display: inline-block;
    white-space: nowrap;
    animation: notch-blur-in 360ms cubic-bezier(0.22, 1, 0.36, 1) var(--delay, 0ms) both;
  }

  .notch-inner.is-out .n-word {
    animation: notch-blur-out 200ms cubic-bezier(0.4, 0, 0.2, 1) var(--delay, 0ms) both;
  }

  .eta-group {
    white-space: nowrap;
  }

  .eta-value {
    font-variant-numeric: tabular-nums;
    font-weight: 600;
    color: var(--shell-text, #f5f5f5);
  }

  @keyframes notch-blur-in {
    0% {
      opacity: 0;
      filter: blur(3.5px);
      transform: translateY(3px);
    }
    100% {
      opacity: 1;
      filter: blur(0px);
      transform: translateY(0);
    }
  }

  @keyframes notch-blur-out {
    0% {
      opacity: 1;
      filter: blur(0px);
      transform: translateY(0);
    }
    100% {
      opacity: 0;
      filter: blur(3.5px);
      transform: translateY(-2.5px);
    }
  }

  @keyframes notch-icon-breathe {
    0%, 100% {
      opacity: 1;
      transform: scale(1);
    }
    50% {
      opacity: 0.62;
      transform: scale(0.94);
    }
  }

  .notch-error-popover {
    position: absolute;
    top: calc(100% + 10px);
    left: 50%;
    transform: translateX(-50%);
    width: min(380px, calc(100vw - 48px));
    padding: 13px 15px 14px;
    border-radius: 20px;
    background: #141414;
    color: #e5e5e5;
    box-shadow: 0 24px 60px rgba(0, 0, 0, 0.88);
    border: none;
    z-index: 480;
    pointer-events: auto;
    animation: pop-card-in 210ms cubic-bezier(0.16, 1, 0.3, 1) both;
  }

  .notch-error-popover::before {
    content: '';
    position: absolute;
    top: -14px;
    left: 0;
    right: 0;
    height: 14px;
  }

  :global(.light-theme) .notch-error-popover {
    background: #f4f4f4;
    color: #181818;
    box-shadow: 0 20px 52px rgba(0, 0, 0, 0.16);
  }

  .notch-pop-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    margin-bottom: 7px;
  }

  .notch-pop-label {
    font-size: 11px;
    font-weight: 600;
    letter-spacing: 0.02em;
    color: rgba(255, 255, 255, 0.5);
    text-transform: uppercase;
  }

  :global(.light-theme) .notch-pop-label {
    color: rgba(0, 0, 0, 0.48);
  }

  .notch-pop-copy {
    border: none;
    background: rgba(255, 255, 255, 0.08);
    color: rgba(255, 255, 255, 0.85);
    font-family: var(--font-sans);
    font-size: 11px;
    font-weight: 500;
    padding: 3px 9px;
    border-radius: 999px;
    cursor: pointer;
    transition: background 140ms ease, color 140ms ease;
  }

  .notch-pop-copy:hover {
    background: rgba(255, 255, 255, 0.16);
    color: #ffffff;
  }

  :global(.light-theme) .notch-pop-copy {
    background: rgba(0, 0, 0, 0.07);
    color: rgba(0, 0, 0, 0.78);
  }

  :global(.light-theme) .notch-pop-copy:hover {
    background: rgba(0, 0, 0, 0.14);
    color: #000000;
  }

  .notch-pop-body {
    font-family: var(--font-sans);
    font-size: 12.5px;
    line-height: 1.55;
    color: #d4d4d4;
    white-space: pre-wrap;
    word-break: break-word;
    user-select: text;
    cursor: text;
    max-height: min(46vh, 260px);
    overflow-y: auto;
  }

  :global(.light-theme) .notch-pop-body {
    color: #262626;
  }

  @keyframes pop-card-in {
    0% {
      opacity: 0;
      filter: blur(6px);
      transform: translateX(-50%) translateY(-5px) scale(0.97);
    }
    100% {
      opacity: 1;
      filter: blur(0px);
      transform: translateX(-50%) translateY(0) scale(1);
    }
  }

  .notch-actions {
    display: flex;
    align-items: center;
    gap: 8px;
    margin-top: 9px;
    padding-bottom: 2px;
  }

  .notch-notes-reveal {
    display: grid;
    grid-template-rows: 0fr;
    opacity: 0;
    filter: blur(4px);
    transition:
      grid-template-rows 360ms cubic-bezier(0.22, 1, 0.36, 1),
      opacity 260ms ease,
      filter 280ms ease;
  }

  .notch-notes-reveal.is-open {
    grid-template-rows: 1fr;
    opacity: 1;
    filter: blur(0px);
  }

  .notch-notes-reveal-inner {
    overflow: hidden;
    min-height: 0;
  }

  .notch-notes-drawer {
    margin-top: 8px;
    background: var(--shell-hover, rgba(255, 255, 255, 0.06));
    border-radius: 12px;
    padding: 6px 8px;
  }

  .notch-notes-scroll {
    max-height: 195px;
    overflow-y: auto;
    overflow-x: hidden;
    scroll-behavior: smooth;
    overscroll-behavior: contain;
    padding: 2px 3px;
    -webkit-mask-image: linear-gradient(
      to bottom,
      transparent 0px,
      black var(--scroll-fade-top, 0px),
      black calc(100% - var(--scroll-fade-bot, 0px)),
      transparent 100%
    );
    mask-image: linear-gradient(
      to bottom,
      transparent 0px,
      black var(--scroll-fade-top, 0px),
      black calc(100% - var(--scroll-fade-bot, 0px)),
      transparent 100%
    );
  }

  .notch-notes-scroll::-webkit-scrollbar {
    width: 3px;
  }

  .notch-notes-scroll::-webkit-scrollbar-track {
    background: transparent;
  }

  .notch-notes-scroll::-webkit-scrollbar-thumb {
    background: var(--shell-hover, rgba(255, 255, 255, 0.16));
    border-radius: 3px;
  }

  .notch-notes-list {
    margin: 0;
    padding: 0;
    list-style: none;
    display: flex;
    flex-direction: column;
    gap: 5px;
    font-size: 11.5px;
    line-height: 1.4;
    color: var(--text-secondary);
  }

  .notch-note-item {
    display: flex;
    align-items: flex-start;
    gap: 7px;
  }

  .notch-note-dot {
    width: 4px;
    height: 4px;
    border-radius: 50%;
    background: var(--shell-text-dim, rgba(255, 255, 255, 0.45));
    margin-top: 6px;
    flex-shrink: 0;
  }

  .notch-action-btn {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    border: none;
    border-radius: 999px;
    padding: 5px 13px;
    font-family: var(--font-sans);
    font-size: 12px;
    font-weight: 550;
    line-height: 1.1;
    cursor: pointer;
    user-select: none;
    transition: transform 140ms cubic-bezier(0.22, 1, 0.36, 1), filter 140ms ease, background 140ms ease, color 140ms ease;
  }

  .notch-action-btn:hover {
    filter: brightness(1.08);
    transform: translateY(-0.5px);
  }

  .notch-action-btn:active {
    transform: scale(0.96);
  }

  .notch-action-primary {
    background: var(--shell-text, #f5f5f5);
    color: var(--shell-bg, #111111);
  }

  .notch-action-secondary {
    background: var(--shell-hover, rgba(255, 255, 255, 0.1));
    color: var(--shell-text-dim, rgba(255, 255, 255, 0.8));
  }

  :global(.light-theme) .notch-action-secondary {
    background: rgba(0, 0, 0, 0.08);
    color: rgba(0, 0, 0, 0.78);
  }
</style>
