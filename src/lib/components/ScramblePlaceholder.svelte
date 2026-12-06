<script lang="ts">
  import { onDestroy, onMount, untrack } from 'svelte';

  const DEFAULT_PHRASES = [
    'Whisper to the void...',
    'Ask your own silicon...',
    'Think on your own weights...',
    'Offline mind, zero trace...',
    'Speak to local intelligence...',
    'Pure privacy. Raw compute...',
    'Prompt the machine within...',
  ];

  const CLOUD_PHRASES = [
    'Ask anything about the universe...',
    'Explore any idea at full speed...',
    'What are we solving today?',
  ];

  let {
    visible = true,
    phrases,
    isCloud = false,
  }: {
    visible?: boolean;
    phrases?: string[];
    isCloud?: boolean;
  } = $props();

  let phraseIdx = $state(0);
  let phase = $state<'in' | 'out'>('in');
  let cycleKey = $state(0);

  let holdTimer: ReturnType<typeof setTimeout> | null = null;
  let swapTimer: ReturnType<typeof setTimeout> | null = null;

  const activePhrases = $derived(phrases ?? (isCloud ? CLOUD_PHRASES : DEFAULT_PHRASES));
  const currentWords = $derived(
    (activePhrases[phraseIdx % activePhrases.length] ?? DEFAULT_PHRASES[0]).split(' ')
  );

  function clearTimers() {
    if (holdTimer) {
      clearTimeout(holdTimer);
      holdTimer = null;
    }
    if (swapTimer) {
      clearTimeout(swapTimer);
      swapTimer = null;
    }
  }

  function scheduleCycle() {
    clearTimers();
    if (!visible || activePhrases.length < 2) return;

    holdTimer = setTimeout(() => {
      phase = 'out';
      const outDuration = Math.min(520, currentWords.length * 42 + 240);
      swapTimer = setTimeout(() => {
        if (!visible) return;
        phraseIdx = (phraseIdx + 1) % activePhrases.length;
        phase = 'in';
        cycleKey += 1;
        scheduleCycle();
      }, outDuration);
    }, 4500);
  }

  onMount(() => {
    if (visible) {
      phase = 'in';
      cycleKey += 1;
      scheduleCycle();
    }
  });

  $effect(() => {
    const isVis = visible;
    const cloudMode = isCloud;
    untrack(() => {
      void cloudMode;
      if (isVis) {
        phraseIdx = 0;
        phase = 'in';
        cycleKey += 1;
        scheduleCycle();
      } else {
        clearTimers();
      }
    });
  });

  onDestroy(clearTimers);
</script>

{#if visible}
  {#key cycleKey}
    <div class="scramble-ph" class:is-out={phase === 'out'} aria-hidden="true">
      {#each currentWords as word, idx (idx)}
        <span
          class="ph-word"
          style="--delay: {idx * (phase === 'out' ? 28 : 48)}ms;"
        >{word}</span>{#if idx < currentWords.length - 1}{' '}{/if}
      {/each}
    </div>
  {/key}
{/if}

<style>
  .scramble-ph {
    position: absolute;
    top: 0;
    left: 0;
    width: 100%;
    padding: 4px 54px 6px 2px;
    font-family: var(--font-sans);
    font-size: 14px;
    line-height: 1.5;
    color: rgba(255, 255, 255, 0.70);
    text-shadow: 0 1px 2px rgba(0, 0, 0, 0.4);
    pointer-events: none;
    user-select: none;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    z-index: 0;
  }

  :global(.light-theme) .scramble-ph {
    color: rgba(0, 0, 0, 0.60);
    text-shadow: none;
  }

  .ph-word {
    display: inline-block;
    white-space: nowrap;
    animation: ph-letter-in 380ms cubic-bezier(0.22, 1, 0.36, 1) var(--delay) both;
  }

  .scramble-ph.is-out .ph-word {
    animation: ph-letter-out 240ms cubic-bezier(0.4, 0, 0.2, 1) var(--delay) both;
  }

  @keyframes ph-letter-in {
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

  @keyframes ph-letter-out {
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
</style>
