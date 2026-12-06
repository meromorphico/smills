<script lang="ts">
  import { onDestroy, onMount, untrack } from 'svelte';
  import { get } from 'svelte/store';
  import { engine, pendingCtxDrainIntro, deferCtxRingIntro } from '../stores/engine';
  import { smoothAccelDecel } from '../utils/smoothScroll';
  import Odometer from './Odometer.svelte';
  import Icon from './Icon.svelte';

  let {
    used,
    max,
    pct,
    label = '',
    systemTokens = 0,
    smillsSystemTokens = 0,
    userSystemTokens = 0,
    toolsTokens = 0,
    toolOutputTokens = 0,
    userTokens = 0,
    answerTokens = 0,
    thinkingTokens = 0,
    lastPromptTokens = 0,
    lastCachedTokens = 0,
    lastRoundPromptTokens = 0,
    lastRoundCachedTokens = 0,
    totalTurnCachedTokens = 0,
    totalTurnPromptTokens = 0,
  }: {
    used: number;
    max: number;
    pct: number;
    label?: string;
    systemTokens?: number;
    smillsSystemTokens?: number;
    userSystemTokens?: number;
    toolsTokens?: number;
    toolOutputTokens?: number;
    userTokens?: number;
    answerTokens?: number;
    thinkingTokens?: number;
    lastPromptTokens?: number;
    lastCachedTokens?: number;
    lastRoundPromptTokens?: number;
    lastRoundCachedTokens?: number;
    totalTurnCachedTokens?: number;
    totalTurnPromptTokens?: number;
  } = $props();

  const RADIUS = 12.5;
  const CIRC = 2 * Math.PI * RADIUS;
  const INTRO_DURATION_MS = 1080;

  const initialDrain = get(pendingCtxDrainIntro);
  let introActive = $state(initialDrain);
  let pctVisible = $state(!initialDrain);

  let visualPct = $state(initialDrain ? 100 : pct);
  let drumDir = $state<'up' | 'down'>('up');

  let prevTargetPct = pct;
  let rafId = 0;
  let wasRunning = false;
  let lastIntroStartTs = 0;

  let tooltipOpen = $state(false);
  let systemExpanded = $state(false);
  let toolsExpanded = $state(false);
  let modelExpanded = $state(false);
  let closeTimer: ReturnType<typeof setTimeout> | null = null;

  function openTooltip() {
    if (closeTimer) {
      clearTimeout(closeTimer);
      closeTimer = null;
    }
    tooltipOpen = true;
  }

  function scheduleCloseTooltip() {
    if (closeTimer) clearTimeout(closeTimer);
    closeTimer = setTimeout(() => {
      tooltipOpen = false;
      closeTimer = null;
    }, 160);
  }

  function toggleSystemExpanded(e: MouseEvent) {
    e.stopPropagation();
    systemExpanded = !systemExpanded;
  }

  function toggleToolsExpanded(e: MouseEvent) {
    e.stopPropagation();
    toolsExpanded = !toolsExpanded;
  }

  function toggleModelExpanded(e: MouseEvent) {
    e.stopPropagation();
    modelExpanded = !modelExpanded;
  }

  function fmtTokens(n: number): string {
    if (n >= 1_000_000) return (n / 1_000_000).toFixed(1) + 'M';
    if (n >= 1000) return (n / 1000).toFixed(1) + 'K';
    return String(Math.max(0, Math.round(n)));
  }

  function fmtPct(tokens: number): string {
    const safeMax = Math.max(1, max);
    const val = Math.min(99.9, Math.max(0, (tokens / safeMax) * 100));
    return `${val.toFixed(1)}%`;
  }

  function segWidth(tokens: number): number {
    const safeMax = Math.max(1, max);
    return Math.min(100, Math.max(0, (tokens / safeMax) * 100));
  }

  function startDrainIntro(force = false) {
    const nowTs = performance.now();
    if (!force && (introActive || nowTs - lastIntroStartTs < 500)) {
      pendingCtxDrainIntro.set(false);
      return;
    }
    lastIntroStartTs = nowTs;
    if (rafId) {
      cancelAnimationFrame(rafId);
      rafId = 0;
    }
    pendingCtxDrainIntro.set(false);
    introActive = true;
    pctVisible = false;
    visualPct = 100;
    drumDir = 'up';

    const startTs = performance.now();
    const tickRaf = (now: number) => {
      const elapsed = now - startTs;
      const t = Math.min(1, elapsed / INTRO_DURATION_MS);
      const eased = smoothAccelDecel(t);
      const target = Math.max(0, Math.min(100, pct));
      visualPct = 100 + (target - 100) * eased;

      if (t < 1) {
        rafId = requestAnimationFrame(tickRaf);
      } else {
        rafId = 0;
        introActive = false;
        visualPct = target;
        prevTargetPct = target;
        pctVisible = true;
      }
    };
    rafId = requestAnimationFrame(tickRaf);
  }

  function ctxRingIn(node: HTMLElement, { duration = 240 }: { duration?: number } = {}) {
    return {
      duration,
      css: (t: number, u: number) => {
        const s = 0.78 + 0.22 * (1 - Math.pow(u, 2.4));
        return `transform: translate3d(0, 0, 0) scale(${s.toFixed(4)}); opacity: ${t.toFixed(3)};`;
      },
    };
  }

  onMount(() => {
    prevTargetPct = pct;
    wasRunning = $engine.running;
    if (initialDrain || get(pendingCtxDrainIntro)) {
      startDrainIntro(true);
    }
  });

  $effect(() => {
    const running = $engine.running;
    const drainRequested = $pendingCtxDrainIntro;
    const deferred = $deferCtxRingIntro;
    const nextPct = pct;

    untrack(() => {
      if (deferred) return;
      if (drainRequested && running) {
        startDrainIntro();
      } else if (running && !wasRunning) {
        startDrainIntro();
      } else if (!introActive) {
        drumDir = nextPct >= prevTargetPct ? 'up' : 'down';
        visualPct = nextPct;
        prevTargetPct = nextPct;
        pctVisible = true;
      }
      wasRunning = running;
    });
  });

  onDestroy(() => {
    if (rafId) cancelAnimationFrame(rafId);
    if (closeTimer) clearTimeout(closeTimer);
  });

  const displayPctInt = $derived(
    Math.min(100, Math.max(0, Math.round(introActive ? pct : visualPct))),
  );
  const strokeOffset = $derived(CIRC * (1 - Math.max(0, Math.min(100, visualPct)) / 100));
  const modelTokens = $derived(answerTokens + thinkingTokens);
  const totalToolsTokens = $derived(toolsTokens + toolOutputTokens);
  const sysW = $derived(segWidth(systemTokens));
  const toolsW = $derived(segWidth(totalToolsTokens));
  const userW = $derived(segWidth(userTokens));
  const modelW = $derived(segWidth(modelTokens));
  const effectivePromptForCache = $derived(lastRoundPromptTokens > 0 ? lastRoundPromptTokens : lastPromptTokens);
  const rawCachedForDisplay = $derived(
    lastRoundPromptTokens > 0 || lastRoundCachedTokens > 0 ? lastRoundCachedTokens : lastCachedTokens,
  );
  const effectiveCachedForDisplay = $derived(
    effectivePromptForCache > 0 ? Math.min(effectivePromptForCache, Math.max(0, rawCachedForDisplay)) : 0,
  );
  const hasCacheSample = $derived(effectivePromptForCache > 0);
  const cacheHitPct = $derived(
    hasCacheSample ? Math.min(100, Math.max(0, (effectiveCachedForDisplay / effectivePromptForCache) * 100)) : 0,
  );
</script>

<div
  class="context-circle-wrap"
  in:ctxRingIn
  onmouseenter={openTooltip}
  onmouseleave={scheduleCloseTooltip}
>
  <svg class="context-circle" width="30" height="30" viewBox="0 0 30 30" aria-hidden="true">
    <circle cx="15" cy="15" r={RADIUS} class="ctx-track" />
    <circle
      cx="15"
      cy="15"
      r={RADIUS}
      class="ctx-progress"
      class:is-raf={introActive}
      style="stroke-dasharray: {CIRC}; stroke-dashoffset: {strokeOffset}; transform: rotate(-90deg); transform-origin: 15px 15px;"
    />
  </svg>

  <span
    class="ctx-ring-center"
    class:visible={pctVisible}
    class:is-hundred={displayPctInt >= 100}
    aria-hidden="true"
  >
    <Odometer value={displayPctInt} direction={drumDir} duration={175} alignRight />
    <span class="ctx-ring-pct">%</span>
  </span>

  <div
    class="context-tooltip"
    class:open={tooltipOpen}
    onmouseenter={openTooltip}
    onmouseleave={scheduleCloseTooltip}
  >
    <div class="ctx-tooltip-head">
      <span class="ctx-head-label">Context window</span>
      <span class="ctx-head-vals">
        <span class="ctx-head-tokens">{label ? label.split(' (')[0] : `${fmtTokens(used)} / ${fmtTokens(max)}`}</span>
        <span class="ctx-head-pct">{pct.toFixed(1)}%</span>
      </span>
    </div>

    <div class="ctx-bar-track">
      <div class="ctx-seg seg-system" style="width: {sysW}%"></div>
      <div class="ctx-seg seg-tools" style="width: {toolsW}%"></div>
      <div class="ctx-seg seg-user" style="width: {userW}%"></div>
      <div class="ctx-seg seg-model" style="width: {modelW}%"></div>
    </div>

    <div class="ctx-divider"></div>

    <div class="ctx-rows">
      <button
        type="button"
        class="ctx-row ctx-expand-btn"
        onclick={toggleSystemExpanded}
        aria-expanded={systemExpanded}
      >
        <span class="ctx-row-label">
          <span class="ctx-dot dot-system"></span>
          <span>System prompt</span>
          <span class="ctx-chevron" class:open={systemExpanded}>
            <Icon name="chevron" size={11} />
          </span>
        </span>
        <span class="ctx-row-vals">
          <span class="ctx-row-tokens">{fmtTokens(systemTokens)}</span>
          <span class="ctx-row-pct">{fmtPct(systemTokens)}</span>
        </span>
      </button>

      <div class="ctx-subrows-wrap" class:open={systemExpanded}>
        <div class="ctx-subrows-clip">
          <div class="ctx-subrows">
            <div class="ctx-row ctx-subrow">
              <span class="ctx-row-label">Smills</span>
              <span class="ctx-row-vals">
                <span class="ctx-row-tokens">{fmtTokens(smillsSystemTokens)}</span>
                <span class="ctx-row-pct">{fmtPct(smillsSystemTokens)}</span>
              </span>
            </div>
            <div class="ctx-row ctx-subrow">
              <span class="ctx-row-label">User</span>
              <span class="ctx-row-vals">
                <span class="ctx-row-tokens">{fmtTokens(userSystemTokens)}</span>
                <span class="ctx-row-pct">{fmtPct(userSystemTokens)}</span>
              </span>
            </div>
          </div>
        </div>
      </div>

      <button
        type="button"
        class="ctx-row ctx-expand-btn"
        onclick={toggleToolsExpanded}
        aria-expanded={toolsExpanded}
      >
        <span class="ctx-row-label">
          <span class="ctx-dot dot-tools"></span>
          <span>Tools</span>
          <span class="ctx-chevron" class:open={toolsExpanded}>
            <Icon name="chevron" size={11} />
          </span>
        </span>
        <span class="ctx-row-vals">
          <span class="ctx-row-tokens">{fmtTokens(totalToolsTokens)}</span>
          <span class="ctx-row-pct">{fmtPct(totalToolsTokens)}</span>
        </span>
      </button>

      <div class="ctx-subrows-wrap" class:open={toolsExpanded}>
        <div class="ctx-subrows-clip">
          <div class="ctx-subrows">
            <div class="ctx-row ctx-subrow">
              <span class="ctx-row-label">Schemas</span>
              <span class="ctx-row-vals">
                <span class="ctx-row-tokens">{fmtTokens(toolsTokens)}</span>
                <span class="ctx-row-pct">{fmtPct(toolsTokens)}</span>
              </span>
            </div>
            <div class="ctx-row ctx-subrow">
              <span class="ctx-row-label">Outputs</span>
              <span class="ctx-row-vals">
                <span class="ctx-row-tokens">{fmtTokens(toolOutputTokens)}</span>
                <span class="ctx-row-pct">{fmtPct(toolOutputTokens)}</span>
              </span>
            </div>
          </div>
        </div>
      </div>

      <div class="ctx-row">
        <span class="ctx-row-label">
          <span class="ctx-dot dot-user"></span>
          <span>User</span>
        </span>
        <span class="ctx-row-vals">
          <span class="ctx-row-tokens">{fmtTokens(userTokens)}</span>
          <span class="ctx-row-pct">{fmtPct(userTokens)}</span>
        </span>
      </div>

      <button
        type="button"
        class="ctx-row ctx-expand-btn"
        onclick={toggleModelExpanded}
        aria-expanded={modelExpanded}
      >
        <span class="ctx-row-label">
          <span class="ctx-dot dot-model"></span>
          <span>Model</span>
          <span class="ctx-chevron" class:open={modelExpanded}>
            <Icon name="chevron" size={11} />
          </span>
        </span>
        <span class="ctx-row-vals">
          <span class="ctx-row-tokens">{fmtTokens(modelTokens)}</span>
          <span class="ctx-row-pct">{fmtPct(modelTokens)}</span>
        </span>
      </button>

      <div class="ctx-subrows-wrap" class:open={modelExpanded}>
        <div class="ctx-subrows-clip">
          <div class="ctx-subrows">
            <div class="ctx-row ctx-subrow">
              <span class="ctx-row-label">Answer</span>
              <span class="ctx-row-vals">
                <span class="ctx-row-tokens">{fmtTokens(answerTokens)}</span>
                <span class="ctx-row-pct">{fmtPct(answerTokens)}</span>
              </span>
            </div>
            <div class="ctx-row ctx-subrow">
              <span class="ctx-row-label">Thinking</span>
              <span class="ctx-row-vals">
                <span class="ctx-row-tokens">{fmtTokens(thinkingTokens)}</span>
                <span class="ctx-row-pct">{fmtPct(thinkingTokens)}</span>
              </span>
            </div>
          </div>
        </div>
      </div>
    </div>

    <div class="ctx-divider"></div>

    <div class="ctx-cache-section">
      <div class="ctx-row">
        <span class="ctx-row-label">
          <span class="ctx-dot dot-cache"></span>
          <span>Cache hit</span>
        </span>
        <span class="ctx-row-vals">
          <span class="ctx-row-tokens">{hasCacheSample ? fmtTokens(effectiveCachedForDisplay) : '—'}</span>
          <span class="ctx-row-pct">{hasCacheSample ? `${cacheHitPct.toFixed(1)}%` : '—'}</span>
        </span>
      </div>
      <div class="ctx-cache-track">
        <div class="ctx-cache-fill" style="width: {cacheHitPct}%"></div>
      </div>
    </div>
  </div>
</div>

<style>
  .context-circle-wrap {
    position: relative;
    width: 30px;
    height: 30px;
    display: flex;
    align-items: center;
    justify-content: center;
    cursor: default;
    flex-shrink: 0;
    isolation: isolate;
    transform: translate3d(0, 0, 0);
  }

  .context-circle {
    display: block;
  }

  .ctx-track {
    fill: none;
    stroke: rgba(255, 255, 255, 0.14);
    stroke-width: 2.1;
  }

  .ctx-progress {
    fill: none;
    stroke: #ffffff;
    stroke-width: 2.1;
    stroke-linecap: round;
    transition: stroke-dashoffset 420ms var(--ease);
  }

  .ctx-progress.is-raf {
    transition: none;
  }

  .ctx-ring-center {
    position: absolute;
    inset: 0;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    pointer-events: none;
    color: rgba(255, 255, 255, 0.92);
    font-family: var(--font-mono);
    font-variant-numeric: tabular-nums;
    font-size: 7.8px;
    font-weight: 700;
    letter-spacing: -0.05em;
    line-height: 1;
    opacity: 0;
    transform: translate3d(0, 0, 0) scale(0.84);
    transition:
      opacity 420ms cubic-bezier(0.22, 1, 0.36, 1),
      transform 420ms cubic-bezier(0.22, 1, 0.36, 1);
  }

  .ctx-ring-center.visible {
    opacity: 1;
    transform: translate3d(0, 0, 0) scale(1);
  }

  .ctx-ring-center.is-hundred {
    font-size: 6.8px;
  }

  .ctx-ring-pct {
    margin-left: 0.3px;
    opacity: 0.78;
    font-size: 0.86em;
  }

  :global(.light-theme) .ctx-track {
    stroke: rgba(0, 0, 0, 0.14);
  }

  :global(.light-theme) .ctx-progress {
    stroke: #121212;
  }

  :global(.light-theme) .ctx-ring-center {
    color: #121212;
  }

  .context-tooltip {
    position: absolute;
    bottom: calc(100% + 10px);
    right: 0;
    min-width: 248px;
    padding: 11px 14px;
    border-radius: 16px;
    background: #141414;
    border: none;
    outline: none;
    box-shadow: 0 12px 34px rgba(0, 0, 0, 0.72);
    opacity: 0;
    visibility: hidden;
    pointer-events: none;
    user-select: none;
    cursor: default;
    transform: translateY(4px);
    transition:
      opacity 160ms cubic-bezier(0.22, 1, 0.36, 1),
      transform 180ms cubic-bezier(0.22, 1, 0.36, 1),
      visibility 0ms linear 180ms;
    z-index: 400;
  }

  .context-tooltip::before {
    content: '';
    position: absolute;
    left: 0;
    right: 0;
    top: 100%;
    height: 14px;
    background: transparent;
  }

  .context-tooltip.open {
    opacity: 1;
    visibility: visible;
    pointer-events: auto;
    transform: translateY(0);
    transition:
      opacity 180ms cubic-bezier(0.22, 1, 0.36, 1),
      transform 200ms cubic-bezier(0.22, 1, 0.36, 1),
      visibility 0ms linear 0ms;
  }

  :global(.light-theme) .context-tooltip {
    background: #f5f5f5;
    box-shadow: 0 12px 30px rgba(0, 0, 0, 0.14);
  }

  .ctx-tooltip-head {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 12px;
    margin-bottom: 8px;
  }

  .ctx-head-label {
    font-family: var(--font-sans);
    font-size: 11.5px;
    font-weight: 500;
    color: #8a8a8a;
  }

  .ctx-head-vals {
    display: inline-flex;
    align-items: center;
    gap: 7px;
    font-family: var(--font-mono);
    font-variant-numeric: tabular-nums;
    font-size: 11px;
    line-height: 1;
  }

  .ctx-head-tokens {
    color: #ffffff;
    font-weight: 600;
  }

  .ctx-head-pct {
    color: #666666;
    font-weight: 500;
    min-width: 38px;
    text-align: right;
  }

  :global(.light-theme) .ctx-head-label {
    color: #666666;
  }

  :global(.light-theme) .ctx-head-tokens {
    color: #121212;
  }

  :global(.light-theme) .ctx-head-pct {
    color: #777777;
  }

  .ctx-bar-track {
    display: flex;
    align-items: stretch;
    height: 4px;
    width: 100%;
    background: rgba(255, 255, 255, 0.1);
    border-radius: 999px;
    overflow: hidden;
  }

  :global(.light-theme) .ctx-bar-track {
    background: rgba(0, 0, 0, 0.09);
  }

  .ctx-seg {
    height: 100%;
    transition: width 420ms var(--ease);
  }

  .seg-system {
    background: #686868;
  }

  .seg-tools {
    background: #969696;
  }

  .seg-user {
    background: #c8c8c8;
  }

  .seg-model {
    background: #ffffff;
  }

  :global(.light-theme) .seg-system {
    background: #b4b4b4;
  }

  :global(.light-theme) .seg-tools {
    background: #8a8a8a;
  }

  :global(.light-theme) .seg-user {
    background: #525252;
  }

  :global(.light-theme) .seg-model {
    background: #121212;
  }

  .ctx-divider {
    height: 1px;
    background: rgba(255, 255, 255, 0.08);
    margin: 9px 0 8px;
  }

  :global(.light-theme) .ctx-divider {
    background: rgba(0, 0, 0, 0.08);
  }

  .ctx-rows {
    display: flex;
    flex-direction: column;
    gap: 5px;
  }

  .ctx-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    width: 100%;
    font-family: var(--font-sans);
    font-size: 11.5px;
    line-height: 1.3;
  }

  .ctx-row-label {
    display: inline-flex;
    align-items: center;
    gap: 7px;
    color: rgba(255, 255, 255, 0.72);
    font-weight: 500;
  }

  :global(.light-theme) .ctx-row-label {
    color: rgba(18, 18, 18, 0.72);
  }

  .ctx-dot {
    width: 6px;
    height: 6px;
    border-radius: 50%;
    flex-shrink: 0;
  }

  .dot-system {
    background: #686868;
  }

  .dot-tools {
    background: #969696;
  }

  .dot-user {
    background: #c8c8c8;
  }

  .dot-model {
    background: #ffffff;
  }

  :global(.light-theme) .dot-system {
    background: #b4b4b4;
  }

  :global(.light-theme) .dot-tools {
    background: #8a8a8a;
  }

  :global(.light-theme) .dot-user {
    background: #525252;
  }

  :global(.light-theme) .dot-model {
    background: #121212;
  }

  .ctx-row-vals {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    font-family: var(--font-mono);
    font-variant-numeric: tabular-nums;
    font-size: 11px;
  }

  .ctx-row-tokens {
    color: #ffffff;
    font-weight: 600;
  }

  .ctx-row-pct {
    color: #666666;
    font-weight: 500;
    min-width: 40px;
    text-align: right;
  }

  :global(.light-theme) .ctx-row-tokens {
    color: #121212;
  }

  :global(.light-theme) .ctx-row-pct {
    color: #777777;
  }

  .ctx-expand-btn {
    padding: 0;
    border: none;
    outline: none;
    background: transparent;
    cursor: pointer;
    text-align: left;
  }

  .ctx-expand-btn:hover .ctx-row-label {
    color: #ffffff;
  }

  :global(.light-theme) .ctx-expand-btn:hover .ctx-row-label {
    color: #000000;
  }

  .ctx-chevron {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    color: #666666;
    transition: transform 200ms cubic-bezier(0.22, 1, 0.36, 1);
  }

  .ctx-chevron.open {
    transform: rotate(180deg);
  }

  .ctx-subrows-wrap {
    display: grid;
    grid-template-rows: 0fr;
    opacity: 0;
    visibility: hidden;
    transition:
      grid-template-rows 220ms cubic-bezier(0.22, 1, 0.36, 1),
      opacity 180ms cubic-bezier(0.22, 1, 0.36, 1),
      visibility 0ms linear 220ms;
  }

  .ctx-subrows-wrap.open {
    grid-template-rows: 1fr;
    opacity: 1;
    visibility: visible;
    transition:
      grid-template-rows 220ms cubic-bezier(0.22, 1, 0.36, 1),
      opacity 180ms cubic-bezier(0.22, 1, 0.36, 1),
      visibility 0ms linear 0ms;
  }

  .ctx-subrows-clip {
    overflow: hidden;
    min-height: 0;
  }

  .ctx-subrows {
    display: flex;
    flex-direction: column;
    gap: 4px;
    margin-top: 2px;
    padding-left: 10px;
    border-left: 1px solid rgba(255, 255, 255, 0.12);
  }

  :global(.light-theme) .ctx-subrows {
    border-left-color: rgba(0, 0, 0, 0.12);
  }

  .ctx-subrow .ctx-row-label {
    font-size: 11px;
    color: #8a8a8a;
  }

  :global(.light-theme) .ctx-subrow .ctx-row-label {
    color: #666666;
  }

  .ctx-cache-section {
    display: flex;
    flex-direction: column;
    gap: 5px;
  }

  .dot-cache {
    background: #ffffff;
  }

  :global(.light-theme) .dot-cache {
    background: #121212;
  }

  .ctx-cache-track {
    width: 100%;
    height: 3px;
    border-radius: 999px;
    background: rgba(255, 255, 255, 0.12);
    overflow: hidden;
  }

  :global(.light-theme) .ctx-cache-track {
    background: rgba(0, 0, 0, 0.1);
  }

  .ctx-cache-fill {
    height: 100%;
    border-radius: 999px;
    background: #ffffff;
    transition: width 420ms var(--ease);
  }

  :global(.light-theme) .ctx-cache-fill {
    background: #121212;
  }
</style>
