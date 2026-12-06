<script lang="ts">

  import { onDestroy } from 'svelte';
  import Icon from './Icon.svelte';
  import TelemetryBadge from './TelemetryBadge.svelte';
  import Odometer from './Odometer.svelte';
  import type { RealStats } from '../types';

  let {
    streaming,
    startTs,
    sentTs,
    firstTokenTs,
    tokens,
    stats,
    isCloud = false,
    onMerged,
  }: {
    streaming: boolean;
    startTs: number;
    sentTs?: number;
    firstTokenTs: number | null;
    tokens: number;
    stats: RealStats | null;
    isCloud?: boolean;
    onMerged?: () => void;
  } = $props();

  type Phase = 'live' | 'merging' | 'done';

  let phase = $state<Phase>(!streaming && stats ? 'done' : 'live');
  let now = $state(Date.now());
  let pillA = $state<HTMLDivElement>();
  let pillB = $state<HTMLDivElement>();
  let pillC = $state<HTMLDivElement>();

  const FLIGHT_MS = 980;
  const STAGGER_MS = 240;

  let ticker: ReturnType<typeof setInterval> | null = null;
  let timeouts: ReturnType<typeof setTimeout>[] = [];
  let mergeTimer: ReturnType<typeof setTimeout> | null = null;
  let mergeTriggered = false;
  const later = (fn: () => void, ms: number) => timeouts.push(setTimeout(fn, ms));

  onDestroy(() => {
    if (ticker) clearInterval(ticker);
    if (mergeTimer) clearTimeout(mergeTimer);
    timeouts.forEach(clearTimeout);
  });

  $effect(() => {
    ticker = setInterval(() => (now = Date.now()), 100);
    return () => {
      if (ticker) clearInterval(ticker);
      ticker = null;
    };
  });

  const liveElapsed = $derived(now - startTs);
  const elapsed = $derived(stats ? stats.total_time_ms : liveElapsed);

  let countShown = $state(tokens);
  let rateShown = $state(0);
  let finished = false;

  const latest: { tokens: number; firstTs: number | null } = { tokens: 0, firstTs: null };
  $effect(() => {
    latest.tokens = tokens;
    latest.firstTs = firstTokenTs;
  });

  $effect(() => {
    const iv = setInterval(() => {
      if (finished || !latest.firstTs || latest.tokens === 0) return;
      const r = latest.tokens / Math.max(0.3, (Date.now() - latest.firstTs) / 1000);
      if (Math.abs(r - rateShown) >= 0.05) rateShown = r;
    }, 1000);
    return () => clearInterval(iv);
  });

  $effect(() => {
    const iv = setInterval(() => {
      if (!finished && tokens !== countShown) countShown = tokens;
    }, 180);
    return () => clearInterval(iv);
  });

  $effect(() => {
    if (stats) {
      finished = true;
      rateShown = stats.tokens_per_sec;
      countShown = stats.completion_tokens;
    }
  });

  const effectiveStats = $derived.by<RealStats | null>(() => {
    if (stats) return stats;
    if (!streaming && (countShown > 0 || tokens > 0 || elapsed > 0)) {
      return {
        model_name: 'local',
        total_time_ms: elapsed,
        prompt_tokens: 0,
        completion_tokens: countShown || tokens,
        tokens_per_sec: rateShown,
      };
    }
    return null;
  });

  $effect(() => {
    if (streaming && (phase !== 'live' || mergeTriggered)) {
      phase = 'live';
      finished = false;
      mergeTriggered = false;
      if (mergeTimer) {
        clearTimeout(mergeTimer);
        mergeTimer = null;
      }
    }
  });

  $effect(() => {
    if (effectiveStats && !streaming && phase === 'live' && !mergeTriggered) {
      mergeTriggered = true;
      mergeTimer = setTimeout(() => {
        mergeTimer = null;
        startMerge();
      }, 1100);
    }
  });

  const showLive = $derived(streaming || phase !== 'done');

  function fmtElapsed(ms: number): string {
    const s = ms / 1000;
    if (s < 60) return `${s.toFixed(1)}s`;
    const m = Math.floor(s / 60);
    const r = Math.floor(s % 60);
    return `${m}m ${r}s`;
  }

  function pulsePillA() {
    if (!pillA) return;
    pillA.animate(
      [
        { transform: 'scale(1)' },
        { transform: 'scale(1.045)', offset: 0.42 },
        { transform: 'scale(1)' },
      ],
      {
        duration: 440,
        easing: 'cubic-bezier(0.22, 1, 0.36, 1)',
      },
    );
  }

  function glideIntoTimer(el: HTMLDivElement, targetX: number, onDone: () => void) {
    const dx = targetX - el.getBoundingClientRect().left;
    let called = false;
    const finish = () => {
      if (called) return;
      called = true;
      onDone();
    };

    const anim = el.animate(
      [
        { transform: 'translateX(0) scale(1)', opacity: 1, filter: 'blur(0px)' },
        { transform: `translateX(${dx * 0.7}px) scale(0.92)`, opacity: 0.85, filter: 'blur(0px)', offset: 0.55 },
        { transform: `translateX(${dx}px) scale(0.45)`, opacity: 0, filter: 'blur(2px)' },
      ],
      {
        duration: FLIGHT_MS,
        easing: 'cubic-bezier(0.32, 0, 0.2, 1)',
        fill: 'forwards',
      },
    );
    anim.onfinish = finish;
    setTimeout(finish, FLIGHT_MS + 50);
  }

  function finishMerge() {
    if (ticker) clearInterval(ticker);
    phase = 'done';
    requestAnimationFrame(() => {
      onMerged?.();
    });
  }

  function startMerge() {
    if (phase !== 'live') return;
    if (!pillA || !pillB || !pillC) {
      finishMerge();
      return;
    }
    phase = 'merging';
    const targetX = pillA.getBoundingClientRect().left;

    glideIntoTimer(pillB, targetX, () => {
      pulsePillA();
    });

    later(() => {
      const elC = pillC;
      if (!elC) {
        finishMerge();
        return;
      }
      glideIntoTimer(elC, targetX, () => {
        pulsePillA();
        finishMerge();
      });
    }, STAGGER_MS);
  }
</script>

{#if streaming || effectiveStats || countShown > 0 || tokens > 0}
  <div class="stats-wrap">
    {#if showLive}
      <div class="stats-row" aria-label="Generation stats">
        <div class="pill" bind:this={pillA}>
          <Icon name="timer" size={13} />
          <span class="mono"><Odometer value={fmtElapsed(elapsed)} /></span>
        </div>
        <div class="pill" bind:this={pillB}>
          <Icon name="gauge" size={13} />
          <span class="mono"><Odometer value="{rateShown.toFixed(1)} t/s" /></span>
        </div>
        <div class="pill" bind:this={pillC}>
          <Icon name="tokens" size={13} />
          <span class="mono"><Odometer value="{Math.round(countShown).toLocaleString('en-US').replace(/,/g, ' ')} tok" /></span>
        </div>
      </div>
    {:else if effectiveStats}
      <TelemetryBadge
        stats={effectiveStats}
        seamless
        sentTs={sentTs ?? startTs}
        repliedTs={startTs + Math.round(effectiveStats.total_time_ms || 0)}
      />
    {/if}
  </div>
{/if}

<style>
  .stats-wrap {
    display: flex;
    align-items: center;
    min-height: 18px;
    margin-top: -2px;
  }

  .stats-row {
    display: flex;
    align-items: center;
    gap: 12px;
  }

  .pill {
    position: relative;
    display: inline-flex;
    align-items: center;
    gap: 6px;
    color: var(--chat-text-dim, #e2e2e2);
    text-shadow: var(--chat-text-shadow, 0 1px 2px rgba(0, 0, 0, 0.75));
    font-size: 13px;
    line-height: 1;
    transform-origin: center center;
  }

  .pill :global(svg) {
    display: block;
    flex-shrink: 0;
    transform: translateY(-1px);
  }

  .mono {
    font-family: var(--font-mono);
    font-variant-numeric: tabular-nums;
  }
</style>
