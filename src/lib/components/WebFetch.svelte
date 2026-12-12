<script lang="ts">
  import { fly } from 'svelte/transition';
  import { cubicOut } from 'svelte/easing';
  import type { WebFetchRun } from '../types';

  let { run }: { run: WebFetchRun } = $props();

  const done = $derived(run?.status !== 'fetching');
  const cleanUrl = $derived(
    run?.displayUrl ||
    (run?.url || '').replace(/^https?:\/\//, '').replace(/^www\./, '')
  );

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
      }, 2850);
      return () => clearTimeout(t);
    }
  });

  function handleAnimationIteration() {
    if (wantStop) {
      isAnimating = false;
      wantStop = false;
    }
  }

  async function openExternalUrl() {
    if (!run?.url) return;
    try {
      const { openUrl } = await import('@tauri-apps/plugin-opener');
      await openUrl(run.url);
    } catch {
      window.open(run.url, '_blank');
    }
  }
</script>

{#if cleanUrl.trim().length > 0}
<div class="web-fetch">
  <button
    class="fetch-head"
    class:active={!done}
    onclick={openExternalUrl}
    type="button"
    title="Open {run.url} in browser"
    aria-label="Open page in browser"
  >
    <span class="fetch-icon" class:alive={isAnimating}>
      <svg
        width="14"
        height="14"
        viewBox="0 0 24 24"
        fill="none"
        stroke="currentColor"
        stroke-width="1.7"
        stroke-linecap="round"
        class="globe-svg-anim"
        class:is-active={isAnimating}
        onanimationiteration={handleAnimationIteration}
      >
        <circle cx="12" cy="12" r="9" />
        <path d="M3 12h18" />
        <path d="M12 3c2.2 2.5 3.5 5.6 3.5 9s-1.3 6.5-3.5 9c-2.2-2.5-3.5-5.6-3.5-9S9.8 5.5 12 3z" />
      </svg>
    </span>

    {#if !done}
      <span class="fetch-label wave">Opening page</span>
    {:else if run.error}
      <span class="fetch-label error">Failed to open</span>
    {:else}
      <span class="fetch-label done" in:fly={{ y: 3, duration: 250, easing: cubicOut }}>
        Opened page
      </span>
    {/if}

    <span class="fetch-url" title={run.url}>
      {cleanUrl}
    </span>
  </button>
</div>
{/if}

<style>
  .web-fetch {
    margin: 0;
    max-width: 100%;
  }

  .fetch-head {
    display: flex;
    align-items: center;
    gap: 7px;
    width: fit-content;
    max-width: 100%;
    padding: 4px 6px;
    margin-left: -6px;
    border-radius: 10px;
    border: none;
    background: none;
    cursor: pointer;
    user-select: none;
    transition: background var(--t-fast, 0.15s ease);
    animation: fetch-in 200ms var(--ease, ease);
    text-align: left;
  }

  @keyframes fetch-in {
    from {
      opacity: 0;
      transform: translateY(4px);
    }
    to {
      opacity: 1;
      transform: translateY(0);
    }
  }

  .fetch-head:hover {
    background: rgba(255, 255, 255, 0.04);
  }

  .fetch-icon {
    display: flex;
    align-items: center;
    flex-shrink: 0;
    color: rgba(255, 255, 255, 0.85);
    filter: drop-shadow(0 1px 2px rgba(0, 0, 0, 0.6));
    transition: color 0.15s ease;
  }

  .fetch-head.active .fetch-icon {
    color: #ffffff;
  }

  :global(.light-theme) .fetch-icon {
    color: rgba(0, 0, 0, 0.75);
    filter: none;
  }

  .globe-svg-anim {
    transform-origin: center center;
    transition: transform 0.4s cubic-bezier(0.16, 1, 0.3, 1), opacity 0.3s ease;
    transform: rotate(0deg) scale(1);
  }

  .globe-svg-anim.is-active {
    animation: globeSpinAccelerate 2.8s cubic-bezier(0.4, 0, 0.2, 1) infinite;
  }

  @keyframes globeSpinAccelerate {
    0% {
      transform: rotate(0deg) scale(0.96);
      opacity: 0.6;
    }
    30% {
      transform: rotate(90deg) scale(1.08);
      opacity: 0.9;
    }
    60% {
      transform: rotate(270deg) scale(1.14);
      opacity: 1;
    }
    85% {
      transform: rotate(340deg) scale(1.02);
      opacity: 0.85;
    }
    100% {
      transform: rotate(360deg) scale(0.96);
      opacity: 0.6;
    }
  }

  .fetch-label {
    font-size: 13.5px;
    font-weight: 500;
    letter-spacing: -0.1px;
    line-height: 1;
    color: rgba(255, 255, 255, 0.78);
    text-shadow: 0 1px 2px rgba(0, 0, 0, 0.75);
    transition: color 0.15s ease;
    flex-shrink: 0;
  }

  .fetch-head:hover .fetch-label.done {
    color: #ffffff;
  }

  :global(.light-theme) .fetch-label {
    color: rgba(0, 0, 0, 0.68);
    text-shadow: none;
  }

  .fetch-label.wave {
    background: linear-gradient(
      100deg,
      rgba(255, 255, 255, 0.72) 0%,
      rgba(255, 255, 255, 0.72) 36%,
      #ffffff 50%,
      rgba(255, 255, 255, 0.72) 64%,
      rgba(255, 255, 255, 0.72) 100%
    );
    background-size: 300% 100%;
    -webkit-background-clip: text;
    background-clip: text;
    color: transparent;
    text-shadow: none;
    filter: drop-shadow(0 1px 2px rgba(0, 0, 0, 0.7));
    animation: fetch-wave 3.2s linear infinite;
  }

  :global(.light-theme) .fetch-label.wave {
    background: linear-gradient(
      100deg,
      #6e6e6e 0%,
      #6e6e6e 36%,
      #111111 50%,
      #6e6e6e 64%,
      #6e6e6e 100%
    );
    background-size: 300% 100%;
    -webkit-background-clip: text;
    background-clip: text;
    color: transparent;
    filter: none;
  }

  @keyframes fetch-wave {
    from {
      background-position: 150% 0;
    }
    to {
      background-position: -150% 0;
    }
  }

  .fetch-label.error {
    color: #ef4444;
  }

  .fetch-url {
    font-family: var(--font-mono, monospace);
    font-size: 12.5px;
    color: #ffffff;
    text-shadow: 0 1px 2px rgba(0, 0, 0, 0.85);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    max-width: 460px;
    transition: color 0.15s ease;
  }

  .fetch-head:hover .fetch-url {
    color: #ffffff;
    text-decoration: underline;
  }

  :global(.light-theme) .fetch-url {
    color: rgba(0, 0, 0, 0.85);
    text-shadow: none;
  }
</style>
