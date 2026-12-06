<script lang="ts">
  let {
    status = 'idle',
    size = 14,
  }: {
    status?: 'running' | 'idle' | 'completed' | 'error';
    size?: number;
  } = $props();

  const isRunning = $derived(status === 'running');
  const isCompleted = $derived(status === 'completed');
</script>

<span
  class="sg-wrap"
  class:running={isRunning}
  class:completed={isCompleted}
  style="width:{size}px;height:{size}px;"
  aria-hidden="true"
>
  <svg width={size} height={size} viewBox="0 0 20 20" fill="none">
    {#if isRunning}
      <circle class="sg-core" cx="10" cy="10" r="2.6" fill="currentColor" />
      <g class="sg-orbit">
        <circle
          class="sg-ring"
          cx="10"
          cy="10"
          r="6.8"
          stroke="currentColor"
          stroke-width="1.45"
          stroke-dasharray="11 9"
          stroke-linecap="round"
        />
        <circle class="sg-sat" cx="10" cy="3.2" r="1.5" fill="currentColor" />
      </g>
    {:else if isCompleted}
      <circle cx="10" cy="10" r="6.8" stroke="currentColor" stroke-width="1.55" opacity="0.65" />
      <polyline
        points="7.1 10.2 9.1 12.2 13.1 8.1"
        stroke="currentColor"
        stroke-width="1.75"
        stroke-linecap="round"
        stroke-linejoin="round"
      />
    {:else}
      <circle cx="10" cy="7.2" r="2.6" stroke="currentColor" stroke-width="1.6" />
      <path
        d="M5.2 15.6c.7-2.4 2.5-3.6 4.8-3.6s4.1 1.2 4.8 3.6"
        stroke="currentColor"
        stroke-width="1.6"
        stroke-linecap="round"
      />
    {/if}
  </svg>
</span>

<style>
  .sg-wrap {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    flex-shrink: 0;
    color: rgba(255, 255, 255, 0.85);
    transition: color 220ms ease, transform 220ms cubic-bezier(0.16, 1, 0.3, 1);
  }

  :global(.light-theme) .sg-wrap {
    color: rgba(18, 18, 20, 0.82);
  }

  .sg-core {
    transform-origin: 10px 10px;
    animation: sg-breathe 1.8s ease-in-out infinite;
  }

  .sg-orbit {
    transform-origin: 10px 10px;
    animation: sg-spin 2.2s cubic-bezier(0.45, 0.05, 0.55, 0.95) infinite;
  }

  .sg-ring {
    opacity: 0.72;
  }

  @keyframes sg-spin {
    from {
      transform: rotate(0deg);
    }
    to {
      transform: rotate(360deg);
    }
  }

  @keyframes sg-breathe {
    0%,
    100% {
      transform: scale(0.85);
      opacity: 0.7;
    }
    50% {
      transform: scale(1.12);
      opacity: 1;
    }
  }
</style>
