<script lang="ts">
  import Icon from './Icon.svelte';
  import PixelTriDots from './PixelTriDots.svelte';
  import type { DictationState } from '../audio/dictationController.svelte';

  let {
    state = 'idle',
    disabled = false,
    onClick,
    onContextMenu,
  }: {
    state: DictationState;
    disabled?: boolean;
    onClick: () => void;
    onContextMenu: (e: MouseEvent) => void;
  } = $props();

  const ariaLabel = $derived(
    state === 'loading'
      ? 'Loading speech model'
      : state === 'listening'
        ? 'Stop dictation'
        : state === 'processing'
          ? 'Finalizing dictation'
          : 'Voice dictation',
  );

  const tooltipText = $derived(
    state === 'idle'
      ? 'Voice dictation'
      : ariaLabel,
  );
</script>

<button
  type="button"
  class="icon-btn mic-btn"
  class:is-loading={state === 'loading'}
  class:is-listening={state === 'listening'}
  class:is-processing={state === 'processing'}
  onclick={onClick}
  oncontextmenu={onContextMenu}
  {disabled}
  aria-label={ariaLabel}
  data-tooltip={tooltipText}
>
  <span class="mic-morph">
    <span class="mic-layer mic-layer-icon" class:visible={state === 'idle'}>
      <Icon name="mic" size={19} />
    </span>

    <span class="mic-layer mic-layer-dots" class:visible={state === 'loading' || state === 'processing'}>
      <PixelTriDots size="sm" />
    </span>

    <span class="mic-layer mic-layer-stop" class:visible={state === 'listening'}>
      <span class="mic-stop-shape"></span>
    </span>
  </span>
</button>

<style>
  .icon-btn.mic-btn {
    width: 30px;
    height: 30px;
    min-width: 30px;
    padding: 0;
    border-radius: 50%;
    border: none;
    background: transparent !important;
    color: rgba(255, 255, 255, 0.85);
    filter: drop-shadow(0 1px 2px rgba(0, 0, 0, 0.4));
    cursor: pointer;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    position: relative;
    transition:
      color 260ms cubic-bezier(0.22, 1, 0.36, 1),
      transform 340ms cubic-bezier(0.22, 1, 0.36, 1),
      opacity 240ms ease;
  }

  .icon-btn.mic-btn:hover:not(:disabled) {
    color: #ffffff;
    background: transparent !important;
    transform: scale(1.06);
  }

  .icon-btn.mic-btn:active:not(:disabled) {
    transform: scale(0.94);
  }

  .icon-btn.mic-btn.is-loading {
    transform: scale(0.88);
    color: rgba(255, 255, 255, 0.9);
  }

  .icon-btn.mic-btn.is-listening,
  .icon-btn.mic-btn.is-processing {
    transform: scale(1);
    color: #ffffff;
  }

  .icon-btn.mic-btn:disabled {
    opacity: 0.4;
    cursor: default;
  }

  :global(.light-theme) .icon-btn.mic-btn {
    color: rgba(0, 0, 0, 0.75);
    filter: none;
  }

  :global(.light-theme) .icon-btn.mic-btn:hover:not(:disabled),
  :global(.light-theme) .icon-btn.mic-btn.is-loading,
  :global(.light-theme) .icon-btn.mic-btn.is-listening,
  :global(.light-theme) .icon-btn.mic-btn.is-processing {
    color: #121212;
  }

  .mic-morph {
    position: relative;
    width: 30px;
    height: 30px;
    display: block;
  }

  .mic-layer {
    position: absolute;
    inset: 0;
    display: flex;
    align-items: center;
    justify-content: center;
    opacity: 0;
    transform: scale(0.48);
    pointer-events: none;
    will-change: opacity, transform;
    transition:
      opacity 340ms cubic-bezier(0.22, 1, 0.36, 1),
      transform 380ms cubic-bezier(0.22, 1, 0.36, 1);
  }

  .mic-layer.visible {
    opacity: 1;
    transform: scale(1);
  }

  .mic-stop-shape {
    width: 12px;
    height: 12px;
    border-radius: 4px;
    background: #ffffff;
    will-change: border-radius, transform;
  }

  .mic-layer-stop.visible .mic-stop-shape {
    animation: mic-stop-loop 2.2s cubic-bezier(0.45, 0, 0.55, 1) infinite;
  }

  :global(.light-theme) .mic-stop-shape {
    background: #121212;
  }

  @keyframes mic-stop-loop {
    0% { border-radius: 4px; transform: rotate(0deg) scale(1); }
    16% { border-radius: 50%; transform: rotate(0deg) scale(1); }
    30% { border-radius: 4px; transform: rotate(0deg) scale(1); }
    46% { border-radius: 4px; transform: rotate(90deg) scale(1.06); }
    62% { border-radius: 4px; transform: rotate(0deg) scale(0.97); }
    78% { border-radius: 50%; transform: rotate(0deg) scale(1); }
    100% { border-radius: 4px; transform: rotate(0deg) scale(1); }
  }


  .icon-btn.mic-btn::after {
    content: attr(data-tooltip);
    position: absolute;
    top: calc(100% + 8px);
    left: 50%;
    padding: 4px 10px;
    border-radius: 9999px;
    background: #101010;
    border: none;
    outline: none;
    box-shadow: 0 10px 28px rgba(0, 0, 0, 0.78);
    color: #f0f0f0;
    font-family: var(--font-sans);
    font-size: 11px;
    font-weight: 600;
    line-height: 1.25;
    white-space: nowrap;
    pointer-events: none;
    z-index: 30;
    visibility: hidden;
    opacity: 0;
    transform: translateX(-50%) translateY(-4px) scale(0.94);
    transition:
      opacity 180ms cubic-bezier(0.22, 1, 0.36, 1) 120ms,
      transform 220ms cubic-bezier(0.22, 1, 0.36, 1) 120ms,
      visibility 0ms linear 300ms;
  }

  .icon-btn.mic-btn:hover:not(:disabled)::after {
    visibility: visible;
    opacity: 1;
    transform: translateX(-50%) translateY(0) scale(1);
    transition:
      opacity 180ms cubic-bezier(0.22, 1, 0.36, 1) 120ms,
      transform 220ms cubic-bezier(0.22, 1, 0.36, 1) 120ms,
      visibility 0ms linear 120ms;
  }

  :global(.light-theme) .icon-btn.mic-btn::after {
    background: #f5f5f5;
    border: none;
    box-shadow: 0 10px 26px rgba(0, 0, 0, 0.18);
    color: #121212;
  }
</style>
