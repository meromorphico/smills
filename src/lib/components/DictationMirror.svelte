<script lang="ts">
  import { onDestroy, tick, untrack } from 'svelte';
  import type { DictationWord } from '../audio/dictationController.svelte';
  import type { DictationVisualPhase } from './VoiceDictationOverlay.svelte';
  import { sttStore } from '../stores/sttStore.svelte';

  interface RenderedChar {
    id: number;
    ch: string;
    fresh: boolean;
  }

  interface RenderedWord {
    id: number;
    chars: RenderedChar[];
  }

  interface QueuedChar {
    newWord: boolean;
    ch: string;
  }

  const TYPE_SPEED_CPS = 34;

  let {
    phase = 'idle',
    baseText = '',
    words = [],
    mirrorEl = $bindable<HTMLElement | null>(null),
    caretAnchorEl = $bindable<HTMLElement | null>(null),
    onCharPop,
  }: {
    phase: DictationVisualPhase;
    baseText: string;
    words: DictationWord[];
    mirrorEl?: HTMLElement | null;
    caretAnchorEl?: HTMLElement | null;
    onCharPop?: (charEl: HTMLElement) => void;
  } = $props();

  let renderedWords = $state<RenderedWord[]>([]);
  let charQueue: QueuedChar[] = [];
  let wordSeq = 0;
  let charSeq = 0;
  let rafId = 0;
  let lastStepMs = 0;
  let charBudget = 0;
  let destroyed = false;

  const targetWords = $derived(words.map(w => w.text).filter(Boolean));

  function normWord(w: string): string {
    return w.toLowerCase().replace(/^[^\p{L}\p{N}]+|[^\p{L}\p{N}]+$/gu, '');
  }

  function makeQuietChars(text: string): RenderedChar[] {
    const out: RenderedChar[] = [];
    for (let i = 0; i < text.length; i++) {
      out.push({ id: ++charSeq, ch: text[i], fresh: false });
    }
    return out;
  }

  function stopTypingLoop() {
    if (rafId) {
      cancelAnimationFrame(rafId);
      rafId = 0;
    }
    lastStepMs = 0;
    charBudget = 0;
  }

  function startTypingLoop() {
    if (rafId || destroyed) return;
    lastStepMs = performance.now();
    rafId = requestAnimationFrame(stepTyping);
  }

  function stepTyping(now: number) {
    rafId = 0;
    if (destroyed || charQueue.length === 0) {
      stopTypingLoop();
      return;
    }

    const dtSec = Math.min(0.1, Math.max(0, (now - lastStepMs) / 1000));
    lastStepMs = now;
    charBudget += dtSec * TYPE_SPEED_CPS;

    const addedIds: number[] = [];
    const nextWords = [...renderedWords];
    let mutated = false;

    while (charBudget >= 1 && charQueue.length > 0) {
      charBudget -= 1;
      const item = charQueue.shift()!;
      const id = ++charSeq;
      const newChar: RenderedChar = { id, ch: item.ch, fresh: true };

      if (item.newWord || nextWords.length === 0) {
        nextWords.push({ id: ++wordSeq, chars: [newChar] });
      } else {
        const lastIdx = nextWords.length - 1;
        nextWords[lastIdx] = {
          ...nextWords[lastIdx],
          chars: [...nextWords[lastIdx].chars, newChar],
        };
      }
      if (!/\s/.test(item.ch)) {
        addedIds.push(id);
      }
      mutated = true;
    }

    if (mutated) {
      renderedWords = nextWords;
      void tick().then(() => {
        if (destroyed) return;
        if (mirrorEl) {
          mirrorEl.scrollTop = mirrorEl.scrollHeight;
          for (const id of addedIds) {
            const el = mirrorEl.querySelector(`[data-cid="${id}"]`) as HTMLElement | null;
            if (el) onCharPop?.(el);
          }
        }
      });
    }

    if (charQueue.length > 0) {
      rafId = requestAnimationFrame(stepTyping);
    } else {
      stopTypingLoop();
    }
  }

  $effect(() => {
    const el = mirrorEl;
    if (el && phase !== 'idle') {
      void tick().then(() => {
        if (mirrorEl === el) el.scrollTop = el.scrollHeight;
      });
    }
  });

  $effect(() => {
    const targets = targetWords;
    const p = phase;

    if (p === 'idle') {
      stopTypingLoop();
      charQueue = [];
      const curLen = untrack(() => renderedWords.length);
      if (curLen > 0) renderedWords = [];
      return;
    }

    const curWords = untrack(() => renderedWords);
    const nextWords: RenderedWord[] = [];
    let modified = false;
    let partialTail = '';
    let startIdx = 0;

    const limit = Math.min(curWords.length, targets.length);
    while (startIdx < limit) {
      const curW = curWords[startIdx];
      const curText = curW.chars.map(c => c.ch).join('');
      const tgtText = targets[startIdx];

      if (curText === tgtText) {
        nextWords.push(curW);
        startIdx++;
        continue;
      }

      const normCur = normWord(curText);
      const normTgt = normWord(tgtText);
      if (normCur && normCur === normTgt) {

        nextWords.push({ id: curW.id, chars: makeQuietChars(tgtText) });
        modified = true;
        startIdx++;
        continue;
      }

      if (startIdx === curWords.length - 1 && normCur && normTgt.startsWith(normCur)) {
        const prefixLen = Math.min(curText.length, tgtText.length);
        const alignedPrefix = tgtText.slice(0, prefixLen);
        nextWords.push({
          id: curW.id,
          chars: curText === alignedPrefix ? curW.chars : makeQuietChars(alignedPrefix),
        });
        if (curText !== alignedPrefix) modified = true;
        partialTail = tgtText.slice(prefixLen);
        startIdx++;
      }
      break;
    }

    if (nextWords.length !== curWords.length) {
      modified = true;
    }

    const nextQueue: QueuedChar[] = [];
    for (let i = 0; i < partialTail.length; i++) {
      nextQueue.push({ newWord: false, ch: partialTail[i] });
    }
    for (let wi = startIdx; wi < targets.length; wi++) {
      const wText = targets[wi];
      for (let ci = 0; ci < wText.length; ci++) {
        nextQueue.push({ newWord: ci === 0, ch: wText[ci] });
      }
    }

    if (p === 'settling') {
      stopTypingLoop();
      charQueue = [];
      for (const item of nextQueue) {
        const c: RenderedChar = { id: ++charSeq, ch: item.ch, fresh: false };
        if (item.newWord || nextWords.length === 0) {
          nextWords.push({ id: ++wordSeq, chars: [c] });
        } else {
          const lastIdx = nextWords.length - 1;
          nextWords[lastIdx] = {
            ...nextWords[lastIdx],
            chars: [...nextWords[lastIdx].chars, c],
          };
        }
        modified = true;
      }
      if (modified) {
        renderedWords = nextWords;
        void tick().then(() => {
          if (mirrorEl) mirrorEl.scrollTop = mirrorEl.scrollHeight;
        });
      }
      return;
    }

    if (modified) {
      renderedWords = nextWords;
    }

    charQueue = nextQueue;
    if (charQueue.length > 0) {
      startTypingLoop();
    } else {
      stopTypingLoop();
    }
  });

  onDestroy(() => {
    destroyed = true;
    stopTypingLoop();
  });
</script>

{#if phase !== 'idle'}
  <div class="dictation-word-mirror" bind:this={mirrorEl} aria-hidden="true">
    {#if baseText}<span class="word-settled">{baseText}{#if renderedWords.length > 0 && !/\s$/.test(baseText)}{' '}{/if}</span>{/if}{#each renderedWords as w, wi (w.id)}{#if wi > 0}{' '}{/if}<span class="vc-word">{#each w.chars as c (c.id)}<span
      class={c.fresh ? 'vc-ch is-fresh' : 'vc-ch is-quiet'}
      data-cid={c.id}
    >{c.ch}</span>{/each}</span>{/each}<span
      class="vc-caret-slot"
      class:is-listening={phase === 'listening'}
      class:is-thinking={phase === 'loading' || phase === 'processing'}
      class:is-settling={phase === 'settling'}
      bind:this={caretAnchorEl}
      aria-hidden="true"
    ></span>{#if renderedWords.length === 0 && !baseText && (phase === 'loading' || phase === 'listening')}<span
      class="vc-ph"
      class:is-loading={phase === 'loading'}
    >{phase === 'loading'
      ? sttStore.loadPercent !== null && sttStore.loadPercent > 0
        ? `Loading Model... ${sttStore.loadPercent}%`
        : 'Loading Model...'
      : 'Listening…'}</span>{/if}
  </div>
{/if}

<style>
  .dictation-word-mirror {
    position: absolute;
    inset: 0;
    z-index: 2;
    pointer-events: none;
    overflow-y: auto;
    padding: 4px 54px 6px 2px;
    font-family: var(--font-sans);
    font-size: 14px;
    line-height: 1.5;
    color: #ffffff;
    white-space: pre-wrap;
    word-break: normal;
    overflow-wrap: break-word;
  }

  :global(.light-theme) .dictation-word-mirror {
    color: #111111;
  }

  .dictation-word-mirror::-webkit-scrollbar {
    display: none;
  }

  .word-settled {
    display: inline;
  }

  .vc-word {
    display: inline-block;
    white-space: nowrap;
  }

  .vc-ch {
    display: inline-block;
    white-space: pre;
  }

  .vc-ch.is-fresh {
    animation: vc-pop 280ms cubic-bezier(0.34, 1.56, 0.64, 1) both;
    will-change: opacity, filter, transform;
  }

  @keyframes vc-pop {
    0% {
      opacity: 0;
      transform: scale(0.35);
      filter: blur(2px);
    }
    45% {
      opacity: 1;
    }
    100% {
      opacity: 1;
      transform: scale(1);
      filter: blur(0);
    }
  }

  .vc-caret-slot {
    display: inline-block;
    vertical-align: middle;
    margin-left: 6px;
    height: 1.2em;
    width: 6px;
    transition: width 250ms cubic-bezier(0.3, 1.4, 0.5, 1);
  }

  .vc-caret-slot.is-listening {
    width: 14px;
  }

  .vc-caret-slot.is-thinking {
    width: 36px;
  }

  .vc-caret-slot.is-settling {
    width: 6px;
  }

  .vc-ph {
    color: rgba(255, 255, 255, 0.5);
    margin-left: 2px;
    transition: opacity 220ms ease, filter 220ms ease;
  }

  .vc-ph.is-loading {
    animation: dict-loading-pulse 1.5s ease-in-out infinite;
  }

  :global(.light-theme) .vc-ph {
    color: rgba(18, 18, 20, 0.5);
  }

  @keyframes dict-loading-pulse {
    0%, 100% { opacity: 0.45; }
    50% { opacity: 0.88; }
  }
</style>
