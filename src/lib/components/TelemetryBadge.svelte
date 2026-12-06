<script lang="ts">
  import Icon from './Icon.svelte';
  import type { RealStats } from '../types';
  import { formatPreciseDateTime } from '../utils/timeFormat';

  let {
    stats,
    seamless = false,
    sentTs,
    repliedTs,
  }: {
    stats: RealStats;
    seamless?: boolean;
    sentTs?: number;
    repliedTs?: number;
  } = $props();

  function fmtTime(ms: number): string {
    const s = ms / 1000;
    if (s < 60) return `${s.toFixed(1)}s`;
    const m = Math.floor(s / 60);
    const r = Math.floor(s % 60);
    return `${m}m ${r}s`;
  }

  function formatModelParts(rawName?: string | null): { name: string; quant: string | null } {
    const clean = (rawName || '').trim().replace(/\.gguf$/i, '');
    if (!clean) return { name: 'Unknown', quant: null };

    const match = clean.match(
      /^(.*?)(?:[-_.])((?:UD-)?(?:I?Q\d+(?:_[A-Z0-9]+)*|B?F(?:16|32)|MXFP\d+|FP\d+))$/i,
    );
    if (match && match[1]) {
      return {
        name: match[1],
        quant: match[2].toUpperCase(),
      };
    }
    return { name: clean, quant: null };
  }

  function formatTtft(ms?: number | null): string {
    if (typeof ms !== 'number' || Number.isNaN(ms) || ms < 0) return '—';
    if (ms < 1000) return `${Math.round(ms)} ms`;
    return `${(ms / 1000).toFixed(2)}s`;
  }

  const modelInfo = $derived(formatModelParts(stats.model_name));

  let triggerEl = $state<HTMLElement | null>(null);
  let panelEl = $state<HTMLElement | null>(null);
  let dropBelow = $state(false);
  let alignRight = $state(false);

  function updatePlacement() {
    if (!triggerEl || !panelEl) return;
    const trigRect = triggerEl.getBoundingClientRect();
    const container = triggerEl.closest('.chat-messages, .code-conversation') as HTMLElement | null;
    const bounds = container
      ? container.getBoundingClientRect()
      : { top: 44, bottom: window.innerHeight, left: 0, right: window.innerWidth };
    const panelH = panelEl.offsetHeight || 160;
    const panelW = panelEl.offsetWidth || 220;
    const spaceAbove = trigRect.top - bounds.top;
    const spaceBelow = bounds.bottom - trigRect.bottom;
    dropBelow = spaceAbove < panelH + 12 && spaceBelow > spaceAbove;
    alignRight = trigRect.left + panelW > bounds.right - 12 && trigRect.right - panelW >= bounds.left + 12;
  }
</script>

<div
  class="telemetry-trigger"
  class:seamless
  bind:this={triggerEl}
  onmouseenter={updatePlacement}
  role="group"
>
  <Icon name="timer" size={13} />
  <span>{fmtTime(stats.total_time_ms)}</span>

  <div class="telemetry-panel" class:drop-below={dropBelow} class:align-right={alignRight} bind:this={panelEl}>
    <div class="telemetry-row">
      <span class="telemetry-label">Model</span>
      <span class="telemetry-value telemetry-model">
        <span class="model-base">{modelInfo.name}</span>
        {#if modelInfo.quant}
          <span class="model-quant">{modelInfo.quant}</span>
        {/if}
      </span>
    </div>
    <div class="telemetry-row">
      <span class="telemetry-label">Speed</span>
      <span class="telemetry-value">{stats.tokens_per_sec.toFixed(1)} tok/s</span>
    </div>
    <div class="telemetry-row">
      <span class="telemetry-label">Prompt tokens</span>
      <span class="telemetry-value">{stats.prompt_tokens}</span>
    </div>
    {#if stats.prompt_tokens > 0}
      {@const cachedToks = stats.cached_tokens ?? 0}
      {@const hitPct = Math.min(100, Math.round((cachedToks / stats.prompt_tokens) * 100))}
      <div class="telemetry-row">
        <span class="telemetry-label">Cache hit</span>
        <span class="telemetry-value">{cachedToks.toLocaleString()} ({hitPct}%)</span>
      </div>
    {/if}
    <div class="telemetry-row">
      <span class="telemetry-label">Generated tokens</span>
      <span class="telemetry-value">{stats.completion_tokens}</span>
    </div>
    {#if stats.reasoning_tokens !== undefined && stats.reasoning_tokens > 0}
      <div class="telemetry-row">
        <span class="telemetry-label">Thinking tokens</span>
        <span class="telemetry-value">{stats.reasoning_tokens}</span>
      </div>
    {/if}
    {#if stats.ttft_ms !== undefined && stats.ttft_ms > 0}
      <div class="telemetry-row">
        <span class="telemetry-label">TTFT</span>
        <span class="telemetry-value">{formatTtft(stats.ttft_ms)}</span>
      </div>
    {/if}
    {#if stats.cost_usd != null && stats.cost_usd > 0}
      <div class="telemetry-row">
        <span class="telemetry-label">Cost</span>
        <span class="telemetry-value">${stats.cost_usd < 0.01 ? stats.cost_usd.toFixed(5) : stats.cost_usd.toFixed(4)}</span>
      </div>
    {/if}
    <div class="telemetry-row">
      <span class="telemetry-label">Total time</span>
      <span class="telemetry-value">{fmtTime(stats.total_time_ms)}</span>
    </div>
    {#if sentTs || repliedTs}
      <div class="telemetry-timestamps">
        {#if sentTs}<span>Sent: {formatPreciseDateTime(sentTs)}</span>{/if}
        {#if sentTs && repliedTs}<span class="ts-dot">•</span>{/if}
        {#if repliedTs}<span>Replied: {formatPreciseDateTime(repliedTs)}</span>{/if}
      </div>
    {/if}
  </div>
</div>

<style>
  .telemetry-trigger {
    position: relative;
    cursor: default;
  }

  .telemetry-trigger.seamless {
    margin: 0;
    padding: 0;
    font-size: 13px;
    line-height: 1;
    color: var(--chat-text-dim, #e2e2e2);
    text-shadow: var(--chat-text-shadow, 0 1px 2px rgba(0, 0, 0, 0.75));
    display: inline-flex;
    gap: 6px;
    align-items: center;
    font-family: var(--font-mono);
    font-variant-numeric: tabular-nums;
    cursor: default;
  }

  .telemetry-trigger.seamless :global(svg) {
    display: block;
    flex-shrink: 0;
    transform: translateY(-1px);
  }

  .telemetry-panel {

    position: absolute;
    bottom: calc(100% + 8px);
    left: 0;
    padding: 7px 10px !important;
    border-radius: 13px !important;
    border: none !important;
    outline: none !important;
    background: #0e0e0e !important;
    backdrop-filter: blur(16px);
    -webkit-backdrop-filter: blur(16px);
    box-shadow: 0 12px 32px rgba(0, 0, 0, 0.58) !important;
    display: flex;
    flex-direction: column;
    gap: 2.5px;
    min-width: 185px !important;
    width: max-content;
    max-width: 360px;
    overflow: hidden;
    opacity: 0;
    pointer-events: none;
    transform: translateY(6px) scale(0.94);
    transform-origin: bottom left;
    filter: blur(2px);
    transition:
      opacity 0.22s cubic-bezier(0.16, 1, 0.3, 1),
      transform 0.35s cubic-bezier(0.34, 1.56, 0.64, 1),
      filter 0.22s ease;
    will-change: transform, opacity, filter;
    z-index: 300;
  }

  .telemetry-panel.drop-below {
    bottom: auto;
    top: calc(100% + 8px);
    transform: translateY(-6px) scale(0.94);
    transform-origin: top left;
  }

  .telemetry-panel.align-right {
    left: auto;
    right: 0;
    transform-origin: bottom right;
  }

  .telemetry-panel.drop-below.align-right {
    transform-origin: top right;
  }

  .telemetry-trigger:hover .telemetry-panel {
    opacity: 1;
    pointer-events: auto;
    transform: translateY(0) scale(1);
    filter: blur(0px);
  }

  :global(.light-theme) .telemetry-panel {
    background: #f6f6f6 !important;
    box-shadow: 0 10px 28px rgba(0, 0, 0, 0.16) !important;
  }

  .telemetry-row {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: 14px;
    font-size: 11px;
    line-height: 1.28;
    padding: 0 !important;
  }

  .telemetry-label {
    color: var(--text-dim, #8a8a8a) !important;
    white-space: nowrap;
    font-size: 11px;
  }

  .telemetry-value {
    font-family: var(--font-mono) !important;
    font-size: 11px !important;
    font-weight: 600;
    color: var(--text, #f2f2f2) !important;
    text-align: right;
    white-space: nowrap;
    font-variant-numeric: tabular-nums;
  }

  .telemetry-model {
    display: inline-flex;
    align-items: baseline;
    gap: 5px;
  }

  .model-base {
    color: var(--text, #f2f2f2);
  }

  .model-quant {
    color: var(--text-dim, #888888);
    font-weight: 500;
  }

  .telemetry-timestamps {
    margin-top: 3px;
    padding-top: 5px;
    border-top: 1px solid var(--line, rgba(255, 255, 255, 0.08));
    display: flex;
    align-items: center;
    gap: 5px;
    font-family: var(--font-mono);
    font-size: 10px;
    line-height: 1.25;
    color: var(--text-dim, #8a8a8a);
    white-space: nowrap;
    font-variant-numeric: tabular-nums;
  }

  .ts-dot {
    opacity: 0.55;
  }
</style>
