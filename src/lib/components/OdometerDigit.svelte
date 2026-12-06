<script lang="ts">
  import { onDestroy, untrack } from 'svelte';

  let {
    char,
    duration = 180,
    direction = 'down',
  }: {
    char: string;
    duration?: number;
    direction?: 'up' | 'down';
  } = $props();

  const MIN_STEP_MS = 50;

  let committedChar = char;

  let shown = $state(char);
  let exiting = $state<string | null>(null);
  let rolling = $state(false);
  let animId = $state(0);

  let activeDuration = $state(duration);

  let lastFlipTime = 0;
  let endTimer: ReturnType<typeof setTimeout> | null = null;
  let stepTimer: ReturnType<typeof setTimeout> | null = null;

  function triggerFlip(nextChar: string, fast: boolean) {
    if (nextChar === committedChar) return;
    const prevChar = committedChar;
    committedChar = nextChar;

    const dur = fast ? Math.max(85, Math.round(duration * 0.55)) : duration;
    exiting = prevChar;
    shown = nextChar;
    activeDuration = dur;
    rolling = true;
    lastFlipTime = performance.now();
    animId += 1;

    if (endTimer) clearTimeout(endTimer);
    endTimer = setTimeout(() => {
      exiting = null;
      rolling = false;
      endTimer = null;
    }, dur + 24);
  }

  $effect(() => {
    const target = char;
    untrack(() => {
      if (target === committedChar && !stepTimer) return;

      const now = performance.now();
      const elapsed = now - lastFlipTime;

      if (rolling && elapsed < MIN_STEP_MS) {
        if (stepTimer) clearTimeout(stepTimer);
        stepTimer = setTimeout(() => {
          stepTimer = null;
          if (char !== committedChar) {
            triggerFlip(char, true);
          }
        }, Math.max(16, MIN_STEP_MS - elapsed));
      } else {
        if (stepTimer) {
          clearTimeout(stepTimer);
          stepTimer = null;
        }
        const isBurst = elapsed < duration * 1.1;
        triggerFlip(target, isBurst);
      }
    });
  });

  onDestroy(() => {
    if (endTimer) clearTimeout(endTimer);
    if (stepTimer) clearTimeout(stepTimer);
  });
</script>

<span
  class="digit-slot"
  class:rolling
  style="--roll-ms: {activeDuration}ms;"
  aria-hidden="true"
>
  {#if rolling && exiting !== null}
    {#key animId}
      <span class="digit-glyph d-out {direction}">{exiting}</span>
      <span class="digit-glyph d-in {direction}">{shown}</span>
    {/key}
  {:else}
    <span class="digit-glyph d-static">{shown}</span>
  {/if}
</span>

<style>
  .digit-slot {
    display: inline-grid;
    grid-template-areas: 'slot';
    align-items: center;
    justify-items: center;
    position: relative;
    min-width: 1ch;
    height: 1.24em;
    line-height: 1.24em;
    overflow: hidden;
    vertical-align: middle;
    contain: layout style;
  }

  .digit-slot.rolling {
    -webkit-mask-image: linear-gradient(
      to bottom,
      transparent 0%,
      rgba(0, 0, 0, 0.45) 14%,
      #000000 24%,
      #000000 76%,
      rgba(0, 0, 0, 0.45) 86%,
      transparent 100%
    );
    mask-image: linear-gradient(
      to bottom,
      transparent 0%,
      rgba(0, 0, 0, 0.45) 14%,
      #000000 24%,
      #000000 76%,
      rgba(0, 0, 0, 0.45) 86%,
      transparent 100%
    );
  }

  .digit-glyph {
    grid-area: slot;
    display: block;
    min-width: 1ch;
    height: 1.24em;
    line-height: 1.24em;
    text-align: center;
    font-variant-numeric: tabular-nums;
    user-select: none;
    pointer-events: none;
    backface-visibility: hidden;

    transform: translate3d(0, 0, 0);
  }

  .d-static {
    transform: translate3d(0, 0, 0);
  }

  .d-out.down {
    will-change: transform, opacity;
    animation: rollOutDown var(--roll-ms, 180ms) cubic-bezier(0.22, 1, 0.36, 1) forwards;
  }

  .d-in.down {
    will-change: transform, opacity;
    animation: rollInDown var(--roll-ms, 180ms) cubic-bezier(0.22, 1, 0.36, 1) forwards;
  }

  .d-out.up {
    will-change: transform, opacity;
    animation: rollOutUp var(--roll-ms, 180ms) cubic-bezier(0.22, 1, 0.36, 1) forwards;
  }

  .d-in.up {
    will-change: transform, opacity;
    animation: rollInUp var(--roll-ms, 180ms) cubic-bezier(0.22, 1, 0.36, 1) forwards;
  }

  @keyframes rollOutDown {
    0% {
      transform: translate3d(0, 0%, 0);
      opacity: 1;
    }
    100% {
      transform: translate3d(0, 105%, 0);
      opacity: 0;
    }
  }

  @keyframes rollInDown {
    0% {
      transform: translate3d(0, -105%, 0);
      opacity: 0;
    }
    100% {
      transform: translate3d(0, 0%, 0);
      opacity: 1;
    }
  }

  @keyframes rollOutUp {
    0% {
      transform: translate3d(0, 0%, 0);
      opacity: 1;
    }
    100% {
      transform: translate3d(0, -105%, 0);
      opacity: 0;
    }
  }

  @keyframes rollInUp {
    0% {
      transform: translate3d(0, 105%, 0);
      opacity: 0;
    }
    100% {
      transform: translate3d(0, 0%, 0);
      opacity: 1;
    }
  }
</style>
