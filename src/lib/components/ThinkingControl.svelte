<script lang="ts">
  import { onDestroy, tick, untrack } from 'svelte';
  import { cubicOut } from 'svelte/easing';
  import {
    EFFORT_LABELS,
    formatBudgetLabel,
    modelThinkingRegistry,
    thinkingPrefs,
    getActiveThinking,
    initThinkingListeners,
    syncModelCapability,
    setModelThinkingEnabled,
    setModelThinkingEffort,
    setModelThinkingBudget,
    type ThinkingEffort,
  } from '../stores/thinking';

  interface Props {
    cloudModel?: string | null;
    localModel?: string | null;
    localPath?: string | null;
    disabled?: boolean;
  }

  let { cloudModel = null, localModel = null, localPath = null, disabled = false }: Props = $props();

  $effect(() => {
    void initThinkingListeners();
    void syncModelCapability(cloudModel, localModel, localPath);
  });

  const active = $derived(
    getActiveThinking(cloudModel, localModel, $modelThinkingRegistry, $thinkingPrefs),
  );

  const isVisible = $derived(!!active && active.capability.kind !== 'none');
  const isEnabled = $derived(!!active?.enabled);
  const canDisable = $derived(!!active?.capability.can_disable);
  const hasEffort = $derived(
    !!active && active.capability.kind === 'effort' && active.capability.efforts.length > 0,
  );
  const hasBudget = $derived(
    !!active && active.capability.kind === 'budget' && (active.capability.budgets?.length ?? 0) > 0,
  );
  const hasOptions = $derived(hasEffort || hasBudget);
  const showEffortSlot = $derived(isVisible && hasOptions && isEnabled);
  const currentEffortLabel = $derived(
    !active
      ? ''
      : hasBudget
        ? formatBudgetLabel(active.budget)
        : (EFFORT_LABELS[active.effort] ?? active.effort),
  );

  let popoverOpen = $state(false);
  let wrapEl = $state<HTMLDivElement | null>(null);
  let slotEl = $state<HTMLSpanElement | null>(null);
  let measureEl = $state<HTMLSpanElement | null>(null);

  let steadyText = $state('');
  let isSwapping = $state(false);
  let slotWidth = $state<number | null>(null);
  let morphChars = $state<Array<{ ch: string; key: number; state: 'idle' | 'in' | 'out' }>>([]);
  let charKeySeq = 0;
  let morphTimers: ReturnType<typeof setTimeout>[] = [];
  let widthRafId = 0;

  function smoothRevealX(
    node: HTMLElement,
    { duration = 260 }: { duration?: number } = {},
  ) {
    const width = Math.ceil(node.offsetWidth);
    return {
      duration,
      easing: cubicOut,
      css: (t: number, u: number) =>
        `overflow: hidden;` +
        `width: ${(t * width).toFixed(2)}px;` +
        `margin-right: ${(-8 * u).toFixed(2)}px;` +
        `opacity: ${Math.min(1, t * 1.18).toFixed(3)};` +
        (u > 0.01 ? `filter: blur(${(u * 4).toFixed(2)}px);` : '') +
        `transform: scale(${(0.86 + 0.14 * t).toFixed(3)});`,
    };
  }

  function clearMorphTimers() {
    for (const t of morphTimers) clearTimeout(t);
    morphTimers = [];
    if (widthRafId) {
      cancelAnimationFrame(widthRafId);
      widthRafId = 0;
    }
  }

  function getExactWidth(el: HTMLElement | null): number {
    if (!el) return 0;
    const w = parseFloat(getComputedStyle(el).width);
    return Number.isFinite(w) && w > 0 ? w : el.offsetWidth;
  }

  function measureTargetSpanWidth(): number {
    return getExactWidth(measureEl);
  }

  function settleSteady(text: string) {
    clearMorphTimers();
    steadyText = text;
    isSwapping = false;
    slotWidth = null;
    morphChars = [];
  }

  function animateEffortSwap(fromText: string, toText: string, fromW: number, toW: number) {
    clearMorphTimers();
    isSwapping = true;
    slotWidth = fromW > 0 ? fromW : null;

    const oldLetters = fromText.split('').map(ch => ({
      ch,
      key: ++charKeySeq,
      state: 'idle' as 'idle' | 'in' | 'out',
    }));
    morphChars = oldLetters;

    if (toW > 0) {
      widthRafId = requestAnimationFrame(() => {
        widthRafId = 0;
        slotWidth = toW;
      });
    }

    const eraseStep = 20;
    for (let i = oldLetters.length - 1; i >= 0; i--) {
      const stepIdx = oldLetters.length - 1 - i;
      const t = setTimeout(() => {
        morphChars = morphChars.map((item, idx) =>
          idx === i ? { ...item, state: 'out' } : item,
        );
      }, stepIdx * eraseStep);
      morphTimers.push(t);
    }

    const eraseDoneMs = oldLetters.length * eraseStep + 75;
    const startRevealTimer = setTimeout(() => {
      morphChars = [];
      const nextLetters = toText.split('');
      const stepIn = 24;
      nextLetters.forEach((ch, idx) => {
        const t = setTimeout(() => {
          morphChars = [...morphChars, { ch, key: ++charKeySeq, state: 'in' }];
        }, idx * stepIn);
        morphTimers.push(t);
      });

      const finishMs = nextLetters.length * stepIn + 210;
      const finishTimer = setTimeout(() => {
        settleSteady(toText);
      }, finishMs);
      morphTimers.push(finishTimer);
    }, eraseDoneMs);
    morphTimers.push(startRevealTimer);
  }

  let prevModelKey: string | null = null;
  let wasVisible = false;

  $effect(() => {
    if (disabled) popoverOpen = false;
  });

  $effect(() => {
    const modelKey = active?.modelKey ?? null;
    const nextLabel = currentEffortLabel;
    const visible = showEffortSlot;

    untrack(() => {
      if (!visible || !nextLabel) {
        popoverOpen = false;
        prevModelKey = modelKey;
        wasVisible = false;
        settleSteady(nextLabel);
        return;
      }

      if (prevModelKey !== modelKey) {
        popoverOpen = false;
        prevModelKey = modelKey;
      }

      if (!wasVisible || !steadyText) {
        wasVisible = true;
        settleSteady(nextLabel);
        return;
      }

      if (steadyText !== nextLabel) {
        const fromW = getExactWidth(slotEl);
        const toW = measureTargetSpanWidth();
        const fromText = steadyText;
        steadyText = nextLabel;
        animateEffortSwap(fromText, nextLabel, fromW, toW);
      }
    });
  });

  $effect(() => {
    currentEffortLabel;
    showEffortSlot;
    const el = measureEl;
    if (!el) return;

    const syncIfSwapping = () => {
      if (!isSwapping || widthRafId !== 0) return;
      const w = measureTargetSpanWidth();
      if (w > 0 && Math.abs((slotWidth ?? 0) - w) > 0.25) {
        slotWidth = w;
      }
    };

    void tick().then(() => syncIfSwapping());

    const ro = new ResizeObserver(() => syncIfSwapping());
    ro.observe(el);

    let cancelled = false;
    if (typeof document !== 'undefined' && document.fonts?.ready) {
      void document.fonts.ready.then(() => {
        if (!cancelled) syncIfSwapping();
      });
    }

    return () => {
      cancelled = true;
      ro.disconnect();
    };
  });

  function handleBulbClick(e: MouseEvent) {
    e.stopPropagation();
    if (!active || disabled) return;
    if (!active.capability.can_disable) {
      if (hasOptions) {
        popoverOpen = !popoverOpen;
      }
      return;
    }
    const nextEnabled = !active.enabled;
    if (!nextEnabled) popoverOpen = false;
    setModelThinkingEnabled(active.modelKey, nextEnabled, active.effort, active.budget);
  }

  function handleEffortTriggerClick(e: MouseEvent) {
    e.stopPropagation();
    if (!active || disabled || !hasOptions || !active.enabled) return;
    popoverOpen = !popoverOpen;
  }

  function handleSelectEffort(lvl: ThinkingEffort, e: MouseEvent) {
    e.stopPropagation();
    if (!active || disabled) return;
    popoverOpen = false;
    if (active.effort !== lvl) {
      setModelThinkingEffort(active.modelKey, lvl);
    }
  }

  function handleSelectBudget(b: number, e: MouseEvent) {
    e.stopPropagation();
    if (!active || disabled) return;
    popoverOpen = false;
    if (active.budget !== b) {
      setModelThinkingBudget(active.modelKey, b);
    }
  }

  function onWindowClick(e: MouseEvent) {
    if (!popoverOpen) return;
    const target = e.target as Node | null;
    if (wrapEl && target && wrapEl.contains(target)) return;
    popoverOpen = false;
  }

  function onWindowKeydown(e: KeyboardEvent) {
    if (e.key === 'Escape' && popoverOpen) {
      popoverOpen = false;
    }
  }

  onDestroy(() => {
    clearMorphTimers();
  });

  const bulbTooltip = $derived.by(() => {
    if (!active) return '';
    if (!active.capability.can_disable) return 'Thinking always on';
    return active.enabled ? 'Disable thinking' : 'Enable thinking';
  });
</script>

<svelte:window onclick={onWindowClick} onkeydown={onWindowKeydown} />

{#if isVisible && active}
  <div
    class="thinking-control-wrap"
    class:is-enabled={isEnabled}
    class:has-effort={showEffortSlot}
    class:is-open={popoverOpen}
    transition:smoothRevealX={{ duration: 260 }}
    bind:this={wrapEl}
  >
    <div
      class="thinking-pill"
      class:active={isEnabled}
      class:expanded={showEffortSlot}
      class:popover-open={popoverOpen}
    >
      <button
        type="button"
        class="bulb-btn"
        class:lit={isEnabled}
        class:locked={!canDisable}
        disabled={disabled}
        onclick={handleBulbClick}
        aria-label={bulbTooltip}
        aria-pressed={isEnabled}
        data-tooltip={!popoverOpen ? bulbTooltip : undefined}
      >
        <svg
          class="bulb-svg"
          width="17"
          height="17"
          viewBox="0 0 24 24"
          fill="none"
          stroke="currentColor"
          stroke-width="1.85"
          stroke-linecap="round"
          stroke-linejoin="round"
          style="overflow: visible;"
          aria-hidden="true"
        >
          <path
            class="bulb-core-fill"
            d="M12 3a6.5 6.5 0 0 0-3.7 11.8c.7.5 1.2 1.3 1.2 2.2h5c0-.9.5-1.7 1.2-2.2A6.5 6.5 0 0 0 12 3z"
          />
          <g class="bulb-dome-group">
            <path
              class="bulb-filament"
              pathLength="16"
              d="M10.5 16.5V12.2L12 10.6L13.5 12.2V16.5"
            />
            <path
              class="bulb-glass"
              d="M12 3a6.5 6.5 0 0 0-3.7 11.8c.7.5 1.2 1.3 1.2 2.2h5c0-.9.5-1.7 1.2-2.2A6.5 6.5 0 0 0 12 3z"
            />
          </g>
          <path class="bulb-base" d="M9 18h6" />
          <path class="bulb-base" d="M10 21h4" />
          <g class="bulb-rays">
            <path class="bulb-ray ray-c" pathLength="10" d="M12 1.1V-0.5" />
            <path class="bulb-ray ray-l1" pathLength="10" d="M6.1 3.6L5.0 2.5" />
            <path class="bulb-ray ray-r1" pathLength="10" d="M17.9 3.6L19.0 2.5" />
            <path class="bulb-ray ray-l2" pathLength="10" d="M3.8 8.3L2.2 8.0" />
            <path class="bulb-ray ray-r2" pathLength="10" d="M20.2 8.3L21.8 8.0" />
          </g>
        </svg>
      </button>

      {#if hasOptions}
        <div class="effort-drawer" class:open={showEffortSlot}>
          <div class="effort-drawer-clip">
            <button
              type="button"
              class="effort-trigger"
              class:open={popoverOpen}
              disabled={disabled || !isEnabled}
              tabindex={showEffortSlot ? 0 : -1}
              onclick={handleEffortTriggerClick}
              aria-haspopup="listbox"
              aria-expanded={popoverOpen}
              aria-label="Thinking effort"
            >
              <span class="effort-measure" bind:this={measureEl} aria-hidden="true">
                <span class="effort-steady">{currentEffortLabel}</span>
              </span>
              <span
                class="effort-text-slot"
                class:is-swapping={isSwapping}
                bind:this={slotEl}
                style={isSwapping && slotWidth !== null ? `width: ${slotWidth}px;` : undefined}
              >
                {#if isSwapping}
                  {#each morphChars as item (item.key)}
                    <span
                      class="effort-ch"
                      class:is-in={item.state === 'in'}
                      class:is-out={item.state === 'out'}
                    >{item.ch === ' ' ? '\u00A0' : item.ch}</span>
                  {/each}
                {:else}
                  <span class="effort-steady">{steadyText}</span>
                {/if}
              </span>
            </button>
          </div>
        </div>
      {/if}
    </div>

    {#if popoverOpen && hasOptions && isEnabled}
      <div class="effort-popover" role="listbox" aria-label="Thinking options">
        {#if hasBudget}
          {#each active.capability.budgets ?? [] as b, i (b)}
            <button
              type="button"
              role="option"
              class="effort-option"
              class:selected={active.budget === b}
              style="--opt-delay: {i * 22}ms"
              aria-selected={active.budget === b}
              onclick={(e) => handleSelectBudget(b, e)}
            >
              <span class="effort-option-label">{formatBudgetLabel(b)}</span>
              <span class="effort-option-dot" class:visible={active.budget === b}></span>
            </button>
          {/each}
        {:else}
          {#each active.capability.efforts as lvl, i (lvl)}
            <button
              type="button"
              role="option"
              class="effort-option"
              class:selected={active.effort === lvl}
              style="--opt-delay: {i * 22}ms"
              aria-selected={active.effort === lvl}
              onclick={(e) => handleSelectEffort(lvl, e)}
            >
              <span class="effort-option-label">{EFFORT_LABELS[lvl] ?? lvl}</span>
              <span class="effort-option-dot" class:visible={active.effort === lvl}></span>
            </button>
          {/each}
        {/if}
      </div>
    {/if}
  </div>
{/if}

<style>
  .thinking-control-wrap {
    position: relative;
    left: 2px;
    top: 1px;
    display: inline-flex;
    align-items: center;
    height: 30px;
    flex-shrink: 0;
  }

  .thinking-pill {
    display: inline-flex;
    align-items: center;
    height: 30px;
    border: none;
    outline: none;
    border-radius: 9999px;
    background: transparent;
    box-shadow: none;
    transition:
      background-color 200ms cubic-bezier(0.22, 1, 0.36, 1),
      padding 340ms cubic-bezier(0.22, 1, 0.36, 1);
  }

  .thinking-pill.expanded {
    background: transparent;
    padding-right: 4px;
  }

  .thinking-pill:hover,
  .thinking-pill.popover-open {
    background: rgba(255, 255, 255, 0.08);
  }

  :global(.light-theme) .thinking-pill:hover,
  :global(.light-theme) .thinking-pill.popover-open {
    background: rgba(0, 0, 0, 0.065);
  }

  .bulb-btn {
    position: relative;
    width: 30px;
    height: 30px;
    min-width: 30px;
    padding: 0;
    border: none;
    outline: none;
    border-radius: 50%;
    background: transparent;
    color: rgba(255, 255, 255, 0.42);
    display: inline-flex;
    align-items: center;
    justify-content: center;
    cursor: pointer;
    flex-shrink: 0;
    transition:
      color 260ms cubic-bezier(0.22, 1, 0.36, 1),
      opacity 220ms ease;
  }

  .bulb-btn:hover:not(:disabled) {
    color: rgba(255, 255, 255, 0.88);
  }

  .bulb-btn.lit {
    color: #ffffff;
  }

  .bulb-btn.lit:hover:not(:disabled) {
    color: #ffffff;
  }

  .bulb-btn:disabled {
    opacity: 0.4;
    cursor: default;
  }

  .bulb-svg {
    display: block;
    transition: transform 200ms cubic-bezier(0.22, 1, 0.36, 1);
  }

  .bulb-btn:active:not(:disabled) .bulb-svg {
    transform: scale(0.92);
  }

  .bulb-dome-group {
    transform-origin: 12px 10.5px;
    transition: transform 320ms cubic-bezier(0.22, 1, 0.36, 1);
  }

  .bulb-btn:hover:not(:disabled) .bulb-dome-group {
    transform: scale(1.045);
  }

  .bulb-core-fill {
    fill: currentColor;
    stroke: none;
    opacity: 0;
    transition: opacity 280ms cubic-bezier(0.22, 1, 0.36, 1);
  }

  .bulb-btn:hover:not(:disabled) .bulb-core-fill {
    opacity: 0.14;
  }

  .bulb-btn.lit .bulb-core-fill {
    opacity: 0.22;
  }

  .bulb-btn.lit:hover:not(:disabled) .bulb-core-fill {
    opacity: 0.32;
  }

  .bulb-filament {
    stroke-width: 1.5;
    stroke-dasharray: 16;
    stroke-dashoffset: 16;
    opacity: 0.25;
    transition:
      stroke-dashoffset 360ms cubic-bezier(0.22, 1, 0.36, 1),
      opacity 260ms ease;
  }

  .bulb-btn.lit .bulb-filament {
    stroke-dashoffset: 0;
    opacity: 0.9;
  }

  .bulb-btn:hover:not(:disabled) .bulb-filament {
    stroke-dashoffset: 0;
    opacity: 1;
  }

  .bulb-ray {
    stroke-width: 1.65;
    stroke-dasharray: 10;
    stroke-dashoffset: 10;
    opacity: 0;
    transition:
      stroke-dashoffset 260ms cubic-bezier(0.22, 1, 0.36, 1) 0ms,
      opacity 180ms ease 0ms;
  }

  .bulb-btn:hover:not(:disabled) .bulb-ray {
    stroke-dashoffset: 0;
    opacity: 0.92;
  }

  .bulb-btn:hover:not(:disabled) .ray-c {
    transition-delay: 25ms;
  }

  .bulb-btn:hover:not(:disabled) .ray-l1,
  .bulb-btn:hover:not(:disabled) .ray-r1 {
    transition-delay: 65ms;
  }

  .bulb-btn:hover:not(:disabled) .ray-l2,
  .bulb-btn:hover:not(:disabled) .ray-r2 {
    transition-delay: 105ms;
  }

  :global(.light-theme) .bulb-btn {
    color: rgba(0, 0, 0, 0.36);
  }

  :global(.light-theme) .bulb-btn:hover:not(:disabled) {
    color: rgba(0, 0, 0, 0.8);
  }

  :global(.light-theme) .bulb-btn.lit {
    color: #121212;
  }

  :global(.light-theme) .bulb-btn.lit .bulb-core-fill {
    opacity: 0.16;
  }

  .bulb-btn[data-tooltip]::after {
    content: attr(data-tooltip);
    position: absolute;
    bottom: calc(100% + 10px);
    left: 50%;
    padding: 4px 10px;
    border-radius: 9999px;
    background: #141414;
    border: none;
    outline: none;
    box-shadow: 0 6px 18px rgba(0, 0, 0, 0.42);
    color: #f0f0f0;
    font-family: var(--font-sans);
    font-size: 11px;
    font-weight: 600;
    line-height: 1.25;
    white-space: nowrap;
    pointer-events: none;
    visibility: hidden;
    z-index: 400;
    opacity: 0;
    transform: translateX(-50%) translateY(4px) scale(0.94);
    transition:
      opacity 160ms cubic-bezier(0.22, 1, 0.36, 1) 140ms,
      transform 200ms cubic-bezier(0.22, 1, 0.36, 1) 140ms,
      visibility 0ms linear 300ms;
  }

  .bulb-btn[data-tooltip]:hover:not(:disabled)::after {
    visibility: visible;
    opacity: 1;
    transform: translateX(-50%) translateY(0) scale(1);
    transition:
      opacity 180ms cubic-bezier(0.22, 1, 0.36, 1) 140ms,
      transform 220ms cubic-bezier(0.22, 1, 0.36, 1) 140ms,
      visibility 0ms linear 140ms;
  }

  :global(.light-theme) .bulb-btn[data-tooltip]::after {
    background: #f5f5f5;
    box-shadow: 0 6px 18px rgba(0, 0, 0, 0.14);
    color: #121212;
  }

  .effort-drawer {
    display: grid;
    grid-template-columns: 0fr;
    opacity: 0;
    visibility: hidden;
    transition:
      grid-template-columns 340ms cubic-bezier(0.22, 1, 0.36, 1),
      opacity 220ms cubic-bezier(0.22, 1, 0.36, 1),
      visibility 0ms linear 340ms;
  }

  .effort-drawer.open {
    grid-template-columns: 1fr;
    opacity: 1;
    visibility: visible;
    transition:
      grid-template-columns 340ms cubic-bezier(0.22, 1, 0.36, 1),
      opacity 240ms cubic-bezier(0.22, 1, 0.36, 1),
      visibility 0ms linear 0ms;
  }

  .effort-drawer-clip {
    overflow: hidden;
    min-width: 0;
    display: flex;
    align-items: center;
  }

  .effort-trigger {
    position: relative;
    display: inline-flex;
    align-items: center;
    justify-content: flex-start;
    height: 24px;
    padding: 0 7px 0 0;
    border: none;
    outline: none;
    border-radius: 9999px;
    background: transparent;
    color: rgba(255, 255, 255, 0.9);
    font-family: var(--font-sans);
    font-size: 12.5px;
    font-weight: 500;
    letter-spacing: 0.01em;
    line-height: 1;
    white-space: nowrap;
    cursor: pointer;
    filter: blur(4px);
    transform: translateX(-4px);
    transition:
      color 180ms ease,
      filter 240ms cubic-bezier(0.22, 1, 0.36, 1),
      transform 260ms cubic-bezier(0.22, 1, 0.36, 1);
  }

  .effort-drawer.open .effort-trigger {
    filter: none;
    transform: none;
  }

  .effort-drawer.open .effort-trigger:active:not(:disabled) {
    transform: scale(0.95);
  }

  .effort-trigger:hover:not(:disabled),
  .effort-trigger.open {
    color: #ffffff;
  }

  .effort-trigger:disabled {
    cursor: default;
    opacity: 0.45;
  }

  :global(.light-theme) .effort-trigger {
    color: rgba(18, 18, 18, 0.85);
  }

  :global(.light-theme) .effort-trigger:hover:not(:disabled),
  :global(.light-theme) .effort-trigger.open {
    color: #000000;
  }

  .effort-measure {
    position: absolute;
    left: 0;
    top: 0;
    display: inline-flex;
    align-items: center;
    visibility: hidden;
    pointer-events: none;
    white-space: pre;
    font: inherit;
    letter-spacing: inherit;
  }

  .effort-text-slot {
    display: inline-flex;
    align-items: center;
    justify-content: flex-start;
    overflow: visible;
    white-space: pre;
    transform: translateY(1px);
    transition: width 280ms cubic-bezier(0.22, 1, 0.36, 1);
  }

  .effort-steady {
    display: inline;
    white-space: pre;
  }

  .effort-ch {
    display: inline-block;
    transition:
      opacity 140ms cubic-bezier(0.22, 1, 0.36, 1),
      transform 160ms cubic-bezier(0.22, 1, 0.36, 1);
  }

  .effort-ch.is-in {
    animation: effort-ch-in 200ms cubic-bezier(0.22, 1, 0.36, 1) forwards;
  }

  .effort-ch.is-out {
    opacity: 0;
    transform: translateY(-2.5px) scale(0.86);
  }

  @keyframes effort-ch-in {
    0% {
      opacity: 0;
      transform: translateY(3px) scale(0.88);
    }
    100% {
      opacity: 1;
      transform: none;
    }
  }

  .effort-popover {
    position: absolute;
    bottom: calc(100% + 9px);
    right: 0;
    min-width: 96px;
    padding: 4px;
    border-radius: 16px;
    background: #141414;
    border: none;
    outline: none;
    box-shadow: 0 14px 36px rgba(0, 0, 0, 0.62);
    display: flex;
    flex-direction: column;
    gap: 1px;
    z-index: 200;
    user-select: none;
    cursor: default;
    transform-origin: bottom right;
    animation: effort-pop-in 200ms cubic-bezier(0.22, 1, 0.36, 1) forwards;
  }

  :global(.light-theme) .effort-popover {
    background: #f5f5f5;
    box-shadow: 0 12px 28px rgba(0, 0, 0, 0.14);
  }

  @keyframes effort-pop-in {
    0% {
      opacity: 0;
      transform: translateY(6px) scale(0.93);
    }
    100% {
      opacity: 1;
      transform: none;
    }
  }

  .effort-option {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    width: 100%;
    padding: 5px 10px;
    border: none;
    outline: none;
    border-radius: 12px;
    background: transparent;
    color: rgba(242, 242, 242, 0.72);
    font-family: var(--font-sans);
    font-size: 12px;
    font-weight: 500;
    line-height: 1.25;
    text-align: left;
    user-select: none;
    cursor: pointer;
    animation: effort-opt-in 200ms cubic-bezier(0.22, 1, 0.36, 1) var(--opt-delay, 0ms) both;
    transition:
      background-color 150ms ease,
      color 150ms ease,
      transform 140ms ease;
  }

  @keyframes effort-opt-in {
    0% {
      opacity: 0;
      transform: translateY(4px);
    }
    100% {
      opacity: 1;
      transform: none;
    }
  }

  .effort-option:hover {
    background: rgba(255, 255, 255, 0.08);
    color: #ffffff;
  }

  .effort-option.selected {
    background: rgba(255, 255, 255, 0.11);
    color: #ffffff;
    font-weight: 600;
  }

  .effort-option:active {
    transform: scale(0.96);
  }

  :global(.light-theme) .effort-option {
    color: rgba(18, 18, 18, 0.7);
  }

  :global(.light-theme) .effort-option:hover {
    background: rgba(0, 0, 0, 0.06);
    color: #000000;
  }

  :global(.light-theme) .effort-option.selected {
    background: rgba(0, 0, 0, 0.09);
    color: #000000;
  }

  .effort-option-label {
    pointer-events: none;
  }

  .effort-option-dot {
    pointer-events: none;
    width: 5px;
    height: 5px;
    border-radius: 50%;
    background: #ffffff;
    opacity: 0;
    transform: scale(0.4);
    transition:
      opacity 180ms ease,
      transform 220ms cubic-bezier(0.34, 1.56, 0.64, 1);
  }

  .effort-option-dot.visible {
    opacity: 1;
    transform: scale(1);
  }

  :global(.light-theme) .effort-option-dot {
    background: #121212;
  }
</style>
