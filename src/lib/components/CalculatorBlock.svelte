<script lang="ts">
  import { onDestroy } from 'svelte';
  import { slide, fade } from 'svelte/transition';
  import { cubicOut } from 'svelte/easing';
  import Icon from './Icon.svelte';
  import type { CalculatorRun } from '../types';
  import { evaluateMath } from '../math';

  let { calc }: { calc: CalculatorRun } = $props();

  let open = $state(false);
  let copied = $state(false);

  const done = $derived(calc.status !== 'calculating');
  const expression = $derived(calc.expression || '');

  let isAnimating = $state(false);
  let wantStop = $state(false);

  $effect(() => {
    if (!done) {
      isAnimating = true;
      wantStop = false;
    } else if (isAnimating) {
      wantStop = true;

      const t = setTimeout(() => {
        if (wantStop) {
          isAnimating = false;
          wantStop = false;
        }
      }, 2050);
      return () => clearTimeout(t);
    }
  });

  function handleAnimationIteration() {
    if (wantStop) {
      isAnimating = false;
      wantStop = false;
    }
  }

  const displayResult = $derived.by(() => {
    if (calc.result !== undefined && calc.result !== null && calc.result !== '') {
      return calc.result;
    }
    if (calc.error) return `Error: ${calc.error}`;
    const evaluated = evaluateMath(expression);
    return evaluated || calc.result || '';
  });

  let stage = $state<'spinner' | 'expanding' | 'typing' | 'revealed'>(
    calc.status === 'calculating' ? 'spinner' : 'revealed'
  );
  let revealedLen = $state(calc.status === 'calculating' ? 0 : 9999);
  let typingTimer: ReturnType<typeof setInterval> | null = null;
  let expandTimer: ReturnType<typeof setTimeout> | null = null;

  $effect(() => {
    if (!done) {
      stage = 'spinner';
      revealedLen = 0;
      if (typingTimer) { clearInterval(typingTimer); typingTimer = null; }
      if (expandTimer) { clearTimeout(expandTimer); expandTimer = null; }
    } else if (stage === 'spinner') {

      stage = 'expanding';
      expandTimer = setTimeout(() => {

        stage = 'typing';
        revealedLen = 1;
        const target = displayResult || '0';
        if (typingTimer) clearInterval(typingTimer);
        typingTimer = setInterval(() => {
          if (revealedLen < target.length) {
            revealedLen += 1;
          } else {
            stage = 'revealed';
            if (typingTimer) {
              clearInterval(typingTimer);
              typingTimer = null;
            }
          }
        }, 28);
      }, 500);
    }
  });

  onDestroy(() => {
    if (typingTimer) clearInterval(typingTimer);
    if (expandTimer) clearTimeout(expandTimer);
  });

  const visibleResult = $derived.by(() => {
    if (stage === 'revealed') return displayResult || '0';
    if (stage === 'typing') return (displayResult || '0').slice(0, revealedLen);
    return '';
  });

  async function copyResult() {
    if (!done || !displayResult) return;
    try {
      await navigator.clipboard.writeText(displayResult);
      copied = true;
      setTimeout(() => (copied = false), 1800);
    } catch {

    }
  }
</script>

<div class="calculator-block" class:is-done={done} class:is-open={open}>
  <button
    type="button"
    class="calc-head"
    class:active={isAnimating}
    onclick={() => (open = !open)}
    aria-expanded={open}
  >

    <span class="calc-icon-slot" class:calculating={isAnimating}>
      <svg
        width="14"
        height="14"
        viewBox="0 0 24 24"
        fill="none"
        stroke="currentColor"
        stroke-width="1.9"
        stroke-linecap="round"
        stroke-linejoin="round"
        class="calc-icon-svg"
        class:is-spinning={isAnimating}
        onanimationiteration={handleAnimationIteration}
        aria-hidden="true"
      >
        <rect width="16" height="20" x="4" y="2" rx="3" />
        <line x1="8" x2="16" y1="6" y2="6" class="calc-beam" class:active={isAnimating} />
        <circle cx="8" cy="11" r="1.2" fill="currentColor" class="calc-dot d1" class:active={isAnimating} />
        <circle cx="12" cy="11" r="1.2" fill="currentColor" class="calc-dot d2" class:active={isAnimating} />
        <circle cx="16" cy="11" r="1.2" fill="currentColor" class="calc-dot d3" class:active={isAnimating} />
        <circle cx="8" cy="15" r="1.2" fill="currentColor" class="calc-dot d4" class:active={isAnimating} />
        <circle cx="12" cy="15" r="1.2" fill="currentColor" class="calc-dot d5" class:active={isAnimating} />
        <circle cx="16" cy="15" r="1.2" fill="currentColor" class="calc-dot d6" class:active={isAnimating} />
      </svg>
    </span>

    <span class="calc-label-wrap">
      <span class="calc-prefix" class:wave={!done}>
        {done ? 'Calculated' : 'Calculating'}
      </span>
    </span>

    <span class="calc-chevron" class:rotate={open}>
      <Icon name="chevron" size={12} strokeWidth={2.2} />
    </span>
  </button>

  {#if open}
    <div class="calc-body" transition:slide={{ duration: 190, easing: cubicOut }}>
      <div class="calc-panel">
        <div class="calc-equation">
          {#if expression}
            <span class="expr-part">{expression}</span>
            <span class="eq-symbol">=</span>
          {/if}

          {#if stage === 'spinner'}
            <span class="calc-loader-slot" transition:fade={{ duration: 150 }}>
              <span class="calc-mini-spinner" aria-label="Calculating..."></span>
            </span>
          {:else}
            <span class="res-wrapper" class:expanding={stage === 'expanding'}>
              <span class="res-part">
                {visibleResult}
              </span>
            </span>
          {/if}
        </div>

        <button
          type="button"
          class="copy-btn"
          onclick={copyResult}
          disabled={!done}
          title="Copy result"
          aria-label="Copy result"
        >
          {#if copied}
            <Icon name="check" size={12} strokeWidth={2.2} />
          {:else}
            <Icon name="copy" size={12} strokeWidth={2} />
          {/if}
        </button>
      </div>
    </div>
  {/if}
</div>

<style>
  .calculator-block {
    margin: 4px 0;
    max-width: 100%;
  }

  .calc-head {
    display: inline-flex;
    align-items: center;
    gap: 7px;
    padding: 4px 8px;
    margin-left: -6px;
    border: none;
    border-radius: 10px;
    background: none;
    cursor: pointer;
    user-select: none;
    text-align: left;
    transition: background 0.18s cubic-bezier(0.16, 1, 0.3, 1);
  }

  .calc-head:hover {
    background: rgba(255, 255, 255, 0.05);
  }

  .calc-icon-slot {
    display: flex;
    align-items: center;
    justify-content: center;
    color: var(--text-faint, #737373);
    transition: color 0.18s ease;
    flex-shrink: 0;
  }

  .calc-head.active .calc-icon-slot,
  .calc-head:hover .calc-icon-slot {
    color: #ffffff;
  }

  .calc-icon-svg {
    display: block;
    transform-origin: center center;
    transition: transform 0.35s cubic-bezier(0.16, 1, 0.3, 1);
    transform: scale(1) rotate(0deg);
  }

  .calc-icon-svg.is-spinning {
    animation: calcWobble 2s cubic-bezier(0.45, 0.05, 0.55, 0.95) infinite;
  }

  @keyframes calcWobble {
    0%, 100% { transform: scale(1) rotate(0deg); }
    25% { transform: scale(1.08) rotate(-6deg); }
    75% { transform: scale(1.08) rotate(6deg); }
  }

  .calc-beam {
    opacity: 0.3;
    transition: opacity 0.3s ease;
  }

  .calc-beam.active {
    animation: beamShine 1.2s ease-in-out infinite alternate;
  }

  @keyframes beamShine {
    from { opacity: 0.35; stroke: rgba(255, 255, 255, 0.45); }
    to { opacity: 1; stroke: #ffffff; }
  }

  .calc-dot {
    opacity: 0.6;
    transition: opacity 0.3s ease, transform 0.3s ease;
  }

  .calc-dot.active {
    animation: dotPulse 1.4s ease-in-out infinite;
  }
  .calc-dot.d1 { animation-delay: 0s; }
  .calc-dot.d2 { animation-delay: 0.15s; }
  .calc-dot.d3 { animation-delay: 0.3s; }
  .calc-dot.d4 { animation-delay: 0.45s; }
  .calc-dot.d5 { animation-delay: 0.6s; }
  .calc-dot.d6 { animation-delay: 0.75s; }

  @keyframes dotPulse {
    0%, 100% { opacity: 0.35; transform: scale(0.9); }
    50% { opacity: 1; transform: scale(1.25); }
  }

  .calc-label-wrap {
    display: flex;
    align-items: center;
    font-size: 13.5px;
    line-height: 1.2;
    white-space: nowrap;
  }

  .calc-prefix {
    color: #7a7a7a;
    font-weight: 500;
    transition: color 0.18s ease;
    flex-shrink: 0;
  }

  .calc-head:hover .calc-prefix {
    color: #ffffff;
  }

  .calc-prefix.wave {
    background: linear-gradient(
      100deg,
      #737373 0%,
      #737373 36%,
      #ffffff 50%,
      #737373 64%,
      #737373 100%
    );
    background-size: 300% 100%;
    -webkit-background-clip: text;
    background-clip: text;
    color: transparent;
    animation: calc-wave 2.6s linear infinite;
  }

  @keyframes calc-wave {
    from { background-position: 150% 0; }
    to { background-position: -150% 0; }
  }

  .calc-chevron {
    color: var(--text-faint, #737373);
    display: inline-flex;
    align-items: center;
    transition: transform 0.22s cubic-bezier(0.16, 1, 0.3, 1);
    margin-left: 1px;
  }

  .calc-chevron.rotate {
    transform: rotate(180deg);
  }

  .calc-body {
    width: 100%;
    margin-top: 6px;
    overflow: hidden;
  }

  .calc-panel {
    display: inline-flex;
    align-items: center;
    gap: 12px;
    max-width: 100%;
    padding: 7px 14px;
    background: rgba(255, 255, 255, 0.055);
    border: none;
    border-radius: 18px;
    box-shadow: 0 4px 18px rgba(0, 0, 0, 0.4);
  }

  .calc-equation {
    display: inline-flex;
    align-items: center;
    gap: 7px;
    font-family: var(--font-mono, monospace);
    font-size: 13px;
    line-height: 1.4;
    overflow-x: auto;
    white-space: nowrap;
    user-select: text;
  }

  .expr-part {
    color: rgba(255, 255, 255, 0.65);
    font-weight: 400;
  }

  .eq-symbol {
    color: rgba(255, 255, 255, 0.35);
    font-weight: 600;
  }

  .res-wrapper {
    display: inline-flex;
    align-items: center;
    overflow: hidden;
    white-space: nowrap;
  }

  .res-wrapper.expanding {
    animation: panelStretch 0.5s cubic-bezier(0.16, 1, 0.3, 1) forwards;
  }

  @keyframes panelStretch {
    0% {
      max-width: 0px;
      opacity: 0.1;
    }
    100% {
      max-width: 600px;
      opacity: 1;
    }
  }

  .res-part {
    color: #ffffff;
    font-weight: 600;
    white-space: nowrap;
  }

  .calc-loader-slot {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    min-width: 16px;
    height: 16px;
  }

  .calc-mini-spinner {
    display: inline-block;
    width: 11px;
    height: 11px;
    border: 1.6px solid rgba(255, 255, 255, 0.18);
    border-top-color: #ffffff;
    border-radius: 50%;
    animation: miniSpinnerRotate 0.75s linear infinite;
  }

  @keyframes miniSpinnerRotate {
    to { transform: rotate(360deg); }
  }

  .copy-btn {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 22px;
    height: 22px;
    padding: 0;
    border: none;
    border-radius: 6px;
    background: transparent;
    color: rgba(255, 255, 255, 0.45);
    cursor: pointer;
    flex-shrink: 0;
    transition: all 0.15s ease;
  }

  .copy-btn:hover:not(:disabled) {
    color: #ffffff;
    background: rgba(255, 255, 255, 0.08);
  }

  .copy-btn:disabled {
    opacity: 0.3;
    cursor: default;
  }
</style>
