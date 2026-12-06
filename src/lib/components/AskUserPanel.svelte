<script lang="ts">
  import { untrack } from 'svelte';
  import { cubicOut } from 'svelte/easing';
  import type { AskUserOption, AskUserRequest } from '../types';

  interface Props {
    request: AskUserRequest;
    onSubmit: (payload: {
      skipped: boolean;
      selectedIndex: number | null;
      selectedLabel: string | null;
      customText: string | null;
    }) => void;
  }

  let { request, onSubmit }: Props = $props();

  let selectedIdx = $state<number | null>(null);
  let customMode = $state(false);
  let customText = $state('');
  let customInputEl = $state<HTMLInputElement | null>(null);
  let submitting = $state(false);

  let hoveredDetail = $state<{
    label: string;
    description?: string;
    x: number;
    y: number;
  } | null>(null);
  let hoverTimer: ReturnType<typeof setTimeout> | null = null;

  const options = $derived<AskUserOption[]>((request.options || []).slice(0, 5));
  const allowCustom = $derived(request.allow_custom !== false);

  const canSubmit = $derived.by(() => {
    if (submitting) return false;
    if (customMode) return customText.trim().length > 0;
    return selectedIdx !== null && selectedIdx >= 0 && selectedIdx < options.length;
  });

  let lastRequestId = '';

  $effect(() => {
    const reqId = request.request_id;
    if (reqId === lastRequestId) return;
    lastRequestId = reqId;

    untrack(() => {
      const optsLen = (request.options || []).slice(0, 5).length;
      const canCustom = request.allow_custom !== false;
      selectedIdx = optsLen > 0 ? 0 : null;
      customMode = optsLen === 0 && canCustom;
      customText = '';
      submitting = false;
      hoveredDetail = null;

      if (typeof document !== 'undefined') {
        const ae = document.activeElement as HTMLElement | null;
        if (ae && ae !== customInputEl) {
          ae.blur();
        }
      }
      if (customMode) {
        requestAnimationFrame(() => customInputEl?.focus());
      }
    });
  });

  function clearHover() {
    if (hoverTimer) {
      clearTimeout(hoverTimer);
      hoverTimer = null;
    }
    hoveredDetail = null;
  }

  function handleOptionEnter(e: MouseEvent, opt: AskUserOption) {
    const row = e.currentTarget as HTMLElement;
    const labelEl = row.querySelector('.au-opt-label') as HTMLElement | null;
    const hintEl = row.querySelector('.au-opt-hint') as HTMLElement | null;
    const labelClipped = labelEl ? labelEl.scrollWidth > labelEl.clientWidth + 2 : false;
    const hintClipped = hintEl ? hintEl.scrollWidth > hintEl.clientWidth + 2 : false;
    if (!labelClipped && !hintClipped) {
      clearHover();
      return;
    }
    const rect = row.getBoundingClientRect();
    if (hoverTimer) clearTimeout(hoverTimer);
    hoverTimer = setTimeout(() => {
      const winW = typeof window !== 'undefined' ? window.innerWidth : 1200;
      const centerX = rect.left + rect.width * 0.5;
      hoveredDetail = {
        label: opt.label,
        description: opt.description,
        x: Math.max(170, Math.min(centerX, winW - 170)),
        y: Math.max(48, rect.top - 8),
      };
    }, 180);
  }

  function selectOption(idx: number) {
    customMode = false;
    selectedIdx = idx;
    if (document.activeElement === customInputEl) {
      customInputEl?.blur();
    }
  }

  function activateCustom() {
    if (!allowCustom) return;
    selectedIdx = null;
    customMode = true;
    clearHover();
    customInputEl?.focus();
  }

  function doSubmit() {
    if (!canSubmit || submitting) return;
    submitting = true;
    clearHover();
    if (customMode) {
      onSubmit({
        skipped: false,
        selectedIndex: null,
        selectedLabel: null,
        customText: customText.trim(),
      });
    } else if (selectedIdx !== null && options[selectedIdx]) {
      onSubmit({
        skipped: false,
        selectedIndex: selectedIdx,
        selectedLabel: options[selectedIdx].label,
        customText: null,
      });
    }
  }

  function doSkip() {
    if (submitting) return;
    submitting = true;
    clearHover();
    onSubmit({
      skipped: true,
      selectedIndex: null,
      selectedLabel: null,
      customText: null,
    });
  }

  function onWindowKeydown(e: KeyboardEvent) {
    if (submitting) return;
    const activeEl = document.activeElement;
    const typingInCustom = activeEl === customInputEl;

    if (e.key === 'Escape') {
      e.preventDefault();
      e.stopPropagation();
      doSkip();
      return;
    }

    if (typingInCustom) {
      if (e.key === 'Enter' && !e.shiftKey) {
        e.preventDefault();
        doSubmit();
      } else if (e.key === 'ArrowUp' && options.length > 0 && customText.length === 0) {
        e.preventDefault();
        selectOption(options.length - 1);
      } else if (e.key === 'ArrowDown' && options.length > 0 && customText.length === 0) {
        e.preventDefault();
        selectOption(0);
      }
      return;
    }

    if (activeEl instanceof HTMLInputElement || activeEl instanceof HTMLTextAreaElement) {
      return;
    }

    const totalSlots = options.length + (allowCustom ? 1 : 0);
    if (e.key >= '1' && e.key <= '9') {
      const n = parseInt(e.key, 10) - 1;
      if (n < options.length) {
        e.preventDefault();
        selectOption(n);
      } else if (allowCustom && n === options.length) {
        e.preventDefault();
        activateCustom();
      }
      return;
    }

    if (e.key === 'ArrowDown' && totalSlots > 0) {
      e.preventDefault();
      const cur = customMode ? options.length : (selectedIdx ?? -1);
      const next = (cur + 1) % totalSlots;
      if (next < options.length) selectOption(next);
      else activateCustom();
      return;
    }

    if (e.key === 'ArrowUp' && totalSlots > 0) {
      e.preventDefault();
      const cur = customMode ? options.length : (selectedIdx ?? 0);
      const next = (cur - 1 + totalSlots) % totalSlots;
      if (next < options.length) selectOption(next);
      else activateCustom();
      return;
    }

    if (e.key === 'Enter' && !e.shiftKey) {
      e.preventDefault();
      doSubmit();
    }
  }

  function panelBlurSlide(
    _node: HTMLElement,
    { duration = 240 }: { duration?: number } = {},
  ) {
    return {
      duration,
      easing: cubicOut,
      css: (t: number, u: number) =>
        `opacity: ${t}; filter: blur(${(u * 7).toFixed(2)}px); transform: translate3d(0, ${(u * 8).toFixed(2)}px, 0) scale(${(0.98 + 0.02 * t).toFixed(4)});`,
    };
  }
</script>

<svelte:window onkeydown={onWindowKeydown} />

{#if hoveredDetail}
  <div
    class="au-tooltip"
    style="left: {hoveredDetail.x}px; top: {hoveredDetail.y}px;"
    role="tooltip"
  >
    <div class="au-tooltip-title">{hoveredDetail.label}</div>
    {#if hoveredDetail.description}
      <div class="au-tooltip-desc">{hoveredDetail.description}</div>
    {/if}
  </div>
{/if}

<div
  class="au-panel"
  role="dialog"
  aria-label="Answer agent question"
  onclick={e => e.stopPropagation()}
  onmousedown={e => e.stopPropagation()}
  in:panelBlurSlide={{ duration: 250 }}
  out:panelBlurSlide={{ duration: 180 }}
>
  <div class="au-header">
    <span class="au-header-icon" aria-hidden="true">
      <svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
        <path d="M21 11.5a8.38 8.38 0 0 1-.9 3.8 8.5 8.5 0 0 1-7.6 4.7 8.38 8.38 0 0 1-3.8-.9L3 21l1.9-5.7a8.38 8.38 0 0 1-.9-3.8 8.5 8.5 0 0 1 4.7-7.6 8.38 8.38 0 0 1 3.8-.9h.5a8.48 8.48 0 0 1 8 8v.5z" />
        <path class="au-q-mark" d="M9.8 9.3a2.2 2.2 0 0 1 4.2.7c0 1.3-2 1.9-2 1.9" />
        <circle class="au-q-dot" cx="12" cy="15.1" r="0.7" fill="currentColor" stroke="none" />
      </svg>
    </span>
    <span class="au-header-tag">Answer question</span>
  </div>

  <div class="au-question">{request.question}</div>

  <div class="au-options" role="radiogroup" aria-label={request.question}>
    {#each options as opt, idx (idx)}
      {@const isSelected = !customMode && selectedIdx === idx}
      <button
        type="button"
        class="au-opt-row"
        class:selected={isSelected}
        role="radio"
        aria-checked={isSelected}
        onclick={() => selectOption(idx)}
        ondblclick={() => { selectOption(idx); doSubmit(); }}
        onmouseenter={e => handleOptionEnter(e, opt)}
        onmouseleave={clearHover}
      >
        <span class="au-num" class:selected={isSelected}>{idx + 1}</span>
        <span class="au-opt-label">{opt.label}</span>
        {#if opt.description}
          <span class="au-opt-hint">{opt.description}</span>
        {/if}
      </button>
    {/each}

    {#if allowCustom}
      <div
        class="au-custom-wrap"
        class:selected={customMode}
        onclick={() => activateCustom()}
        role="presentation"
      >
        <span class="au-num" class:selected={customMode}>{options.length + 1}</span>
        <input
          bind:this={customInputEl}
          bind:value={customText}
          type="text"
          class="au-custom-input"
          tabindex={customMode ? 0 : -1}
          placeholder="Custom answer (type your own)..."
          autocomplete="off"
          spellcheck="false"
          onfocus={() => {
            selectedIdx = null;
            customMode = true;
            clearHover();
          }}
          oninput={() => {
            selectedIdx = null;
            customMode = true;
          }}
        />
      </div>
    {/if}
  </div>

  <div class="au-footer">
    <span class="au-kbd-hint">1–{options.length + (allowCustom ? 1 : 0)} to pick · ↵ submit</span>
    <div class="au-actions">
      <button type="button" class="au-skip-btn" onclick={doSkip} disabled={submitting}>
        Skip
      </button>
      <button
        type="button"
        class="au-submit-btn"
        class:ready={canSubmit}
        onclick={doSubmit}
        disabled={!canSubmit}
      >
        <span>Submit</span>
        <span class="au-enter-glyph" aria-hidden="true">↵</span>
      </button>
    </div>
  </div>
</div>

<style>

  .au-panel {
    width: 100%;
    margin-bottom: 7px;
    padding: 9px 11px 8px;
    border-radius: 26px;
    border: none !important;
    outline: none !important;
    background: rgba(8, 8, 10, 0.52);
    backdrop-filter: blur(20px);
    -webkit-backdrop-filter: blur(20px);
    box-shadow: 0 16px 42px rgba(0, 0, 0, 0.46);
    display: flex;
    flex-direction: column;
    gap: 4px;
    pointer-events: auto;
    box-sizing: border-box;
    user-select: none;
  }

  :global(.light-theme) .au-panel {
    background: rgba(244, 244, 248, 0.68);
    box-shadow: 0 12px 32px rgba(0, 0, 0, 0.14);
  }

  .au-header {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 0 3px;
  }

  .au-header-icon {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    color: rgba(255, 255, 255, 0.68);
    flex-shrink: 0;
  }

  .au-q-mark,
  .au-q-dot {
    animation: au-icon-pulse 2.6s ease-in-out infinite;
  }

  @keyframes au-icon-pulse {
    0%, 100% { opacity: 0.6; }
    50%      { opacity: 1; }
  }

  :global(.light-theme) .au-header-icon {
    color: rgba(0, 0, 0, 0.65);
  }

  .au-header-tag {
    font-size: 10.5px;
    font-weight: 600;
    letter-spacing: 0.2px;
    color: rgba(255, 255, 255, 0.5);
    line-height: 1.2;
  }

  :global(.light-theme) .au-header-tag {
    color: rgba(0, 0, 0, 0.52);
  }

  .au-question {
    font-size: 12.5px;
    font-weight: 600;
    line-height: 1.3;
    color: #ffffff;
    text-shadow: 0 1px 2px rgba(0, 0, 0, 0.55);
    padding: 0 3px 2px;
    user-select: text;
  }

  :global(.light-theme) .au-question {
    color: #111111;
    text-shadow: none;
  }

  .au-options {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .au-opt-row,
  .au-custom-wrap {
    width: 100%;
    height: 28px;
    padding: 0 9px 0 6px;
    border: none !important;
    outline: none !important;
    border-radius: 13px;
    background: rgba(255, 255, 255, 0.035);
    color: rgba(255, 255, 255, 0.86);
    font-family: var(--font-sans);
    font-size: 12px;
    display: flex;
    align-items: center;
    gap: 7px;
    cursor: pointer;
    text-align: left;
    box-sizing: border-box;
    transition:
      background 140ms cubic-bezier(0.16, 1, 0.3, 1),
      color 140ms ease;
  }

  .au-opt-row:hover,
  .au-custom-wrap:hover {
    background: rgba(255, 255, 255, 0.085);
    color: #ffffff;
  }

  .au-opt-row.selected,
  .au-custom-wrap.selected {
    background: rgba(255, 255, 255, 0.13);
    color: #ffffff;
  }

  :global(.light-theme) .au-opt-row,
  :global(.light-theme) .au-custom-wrap {
    background: rgba(0, 0, 0, 0.035);
    color: rgba(0, 0, 0, 0.82);
  }

  :global(.light-theme) .au-opt-row:hover,
  :global(.light-theme) .au-custom-wrap:hover {
    background: rgba(0, 0, 0, 0.075);
    color: #000000;
  }

  :global(.light-theme) .au-opt-row.selected,
  :global(.light-theme) .au-custom-wrap.selected {
    background: rgba(0, 0, 0, 0.12);
    color: #000000;
  }

  .au-num {
    width: 18px;
    height: 18px;
    min-width: 18px;
    border-radius: 7px;
    background: rgba(255, 255, 255, 0.09);
    color: rgba(255, 255, 255, 0.66);
    font-family: var(--font-mono, monospace);
    font-size: 10.5px;
    font-weight: 700;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    flex-shrink: 0;
    transition: background 150ms ease, color 150ms ease;
  }

  .au-num.selected {
    background: #ffffff;
    color: #000000;
  }

  :global(.light-theme) .au-num {
    background: rgba(0, 0, 0, 0.08);
    color: rgba(0, 0, 0, 0.62);
  }

  :global(.light-theme) .au-num.selected {
    background: #121212;
    color: #ffffff;
  }

  .au-opt-label {
    font-weight: 550;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    min-width: 0;
    max-width: 55%;
    flex-shrink: 0;
  }

  .au-opt-hint {
    font-size: 11px;
    color: rgba(255, 255, 255, 0.44);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    min-width: 0;
    flex: 1;
  }

  :global(.light-theme) .au-opt-hint {
    color: rgba(0, 0, 0, 0.46);
  }

  .au-custom-wrap {
    cursor: text;
  }

  .au-custom-input {
    flex: 1;
    min-width: 0;
    height: 100%;
    padding: 0;
    border: none !important;
    outline: none !important;
    background: transparent;
    color: #ffffff;
    font-family: var(--font-sans);
    font-size: 12px;
    font-weight: 500;
    cursor: text;
  }

  .au-custom-input::placeholder {
    color: rgba(255, 255, 255, 0.44);
    font-weight: 400;
  }

  :global(.light-theme) .au-custom-input {
    color: #111111;
  }

  :global(.light-theme) .au-custom-input::placeholder {
    color: rgba(0, 0, 0, 0.45);
  }

  .au-footer {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    padding: 2px 2px 0;
  }

  .au-kbd-hint {
    font-size: 10.5px;
    color: rgba(255, 255, 255, 0.36);
    padding-left: 3px;
  }

  :global(.light-theme) .au-kbd-hint {
    color: rgba(0, 0, 0, 0.44);
  }

  .au-actions {
    display: inline-flex;
    align-items: center;
    gap: 5px;
  }

  .au-skip-btn {
    height: 26px;
    padding: 0 11px;
    border: none !important;
    outline: none !important;
    border-radius: 999px;
    background: transparent;
    color: rgba(255, 255, 255, 0.58);
    font-family: var(--font-sans);
    font-size: 11.5px;
    font-weight: 550;
    cursor: pointer;
    transition: background 140ms ease, color 140ms ease;
  }

  .au-skip-btn:hover:not(:disabled) {
    background: rgba(255, 255, 255, 0.09);
    color: #ffffff;
  }

  :global(.light-theme) .au-skip-btn { color: rgba(0, 0, 0, 0.56); }
  :global(.light-theme) .au-skip-btn:hover:not(:disabled) { background: rgba(0, 0, 0, 0.07); color: #000000; }

  .au-submit-btn {
    height: 26px;
    padding: 0 13px;
    border: none !important;
    outline: none !important;
    border-radius: 999px;
    background: rgba(255, 255, 255, 0.14);
    color: rgba(255, 255, 255, 0.38);
    font-family: var(--font-sans);
    font-size: 11.5px;
    font-weight: 700;
    display: inline-flex;
    align-items: center;
    gap: 4px;
    cursor: default;
    transition: background 180ms ease, color 180ms ease, transform 140ms ease;
  }

  .au-submit-btn.ready {
    background: #ffffff;
    color: #000000;
    cursor: pointer;
  }

  .au-submit-btn.ready:hover {
    background: #f0f0f2;
    transform: translateY(-0.5px);
  }

  .au-submit-btn.ready:active {
    transform: scale(0.95);
  }

  :global(.light-theme) .au-submit-btn { background: rgba(0, 0, 0, 0.1); color: rgba(0, 0, 0, 0.36); }
  :global(.light-theme) .au-submit-btn.ready { background: #121212; color: #ffffff; }

  .au-enter-glyph {
    font-size: 10.5px;
    opacity: 0.7;
  }

  .au-tooltip {
    position: fixed;
    z-index: 9999;
    max-width: min(360px, 82vw);
    padding: 8px 11px;
    border-radius: 15px;
    border: none;
    background: rgba(10, 10, 12, 0.94);
    backdrop-filter: blur(20px);
    -webkit-backdrop-filter: blur(20px);
    box-shadow: 0 14px 36px rgba(0, 0, 0, 0.65);
    pointer-events: none;
    transform: translate(-50%, -100%);
    display: flex;
    flex-direction: column;
    gap: 2px;
    animation: au-tip-in 150ms cubic-bezier(0.16, 1, 0.3, 1) both;
  }

  :global(.light-theme) .au-tooltip {
    background: rgba(250, 250, 252, 0.97);
    box-shadow: 0 12px 30px rgba(0, 0, 0, 0.16);
  }

  .au-tooltip-title {
    font-size: 11.5px;
    font-weight: 650;
    color: #ffffff;
    line-height: 1.35;
  }

  .au-tooltip-desc {
    font-size: 11px;
    color: rgba(255, 255, 255, 0.68);
    line-height: 1.4;
  }

  :global(.light-theme) .au-tooltip-title { color: #111111; }
  :global(.light-theme) .au-tooltip-desc { color: rgba(0, 0, 0, 0.62); }

  @keyframes au-tip-in {
    from { opacity: 0; filter: blur(4px); transform: translate(-50%, calc(-100% + 4px)) scale(0.97); }
    to   { opacity: 1; filter: blur(0px); transform: translate(-50%, -100%) scale(1); }
  }
</style>
