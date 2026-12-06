<script lang="ts">

  import { onDestroy } from 'svelte';
  import { fly, fade } from 'svelte/transition';
  import { cubicOut } from 'svelte/easing';
  import Odometer from './Odometer.svelte';
  import Icon from './Icon.svelte';
  import type { WebSearchRun } from '../types';

  let { run }: { run: WebSearchRun } = $props();

  const fmtCount = (n: number): string => Math.round(n).toLocaleString('en-US').replace(/,/g, ' ');

  let open = $state(false);
  let openSubIdx = $state<Record<number, boolean>>({});

  const done = $derived(run?.status !== 'searching');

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
  const queriesList = $derived.by(() => {
    if (run?.queries && run.queries.length > 0) return run.queries;
    if (run?.subResults && run.subResults.length > 0) return run.subResults.map(s => s.query);
    if (run?.query && run.query.trim()) return [run.query.trim()];
    return [];
  });

  const isMulti = $derived(
    Boolean(
      (run?.subResults && run.subResults.length > 0) ||
      (run?.queries && run.queries.length > 1) ||
      queriesList.length > 1
    )
  );

  const queryCount = $derived(Math.max(1, queriesList.length));
  const resultsList = $derived(Array.isArray(run?.results) ? run.results : []);
  const count = $derived(resultsList.length);
  const canExpand = $derived(isMulti ? queriesList.length > 0 : count > 0);

  $effect(() => {
    if (!canExpand && open) {
      open = false;
    }
  });

  $effect(() => {
    if (queriesList.length === 1 && (resultsList.length > 0 || (run?.subResults?.[0]?.results?.length ?? 0) > 0)) {
      if (openSubIdx[0] === undefined) {
        openSubIdx[0] = true;
      }
    }
  });

  let displayCount = $state(0);
  let countTimer: ReturnType<typeof setInterval> | null = null;
  let counted = false;

  $effect(() => {
    if (done && count > 0 && !counted) {
      counted = true;
      let current = 0;
      countTimer = setInterval(() => {
        current += 1;
        displayCount = current;
        if (current >= count && countTimer) {
          clearInterval(countTimer);
          countTimer = null;
        }
      }, 45);
    }
  });

  onDestroy(() => {
    if (countTimer) clearInterval(countTimer);
  });

  function domainOf(url: string): string {
    try {
      return new URL(url).hostname.replace(/^www\./, '');
    } catch {
      return url.slice(0, 36);
    }
  }

  function faviconOf(url: string): string {
    try {
      const u = new URL(url);
      return `https://www.google.com/s2/favicons?domain=${u.hostname}&sz=32`;
    } catch {
      return '';
    }
  }

  const topFavicons = $derived.by(() => {
    const set = new Set<string>();
    const list: string[] = [];
    for (const src of resultsList) {
      try {
        const host = new URL(src.url).hostname;
        if (!set.has(host)) {
          set.add(host);
          list.push(host);
          if (list.length >= 3) break;
        }
      } catch {

      }
    }
    return list.map(h => `https://www.google.com/s2/favicons?domain=${h}&sz=32`);
  });

  async function openSource(url: string) {
    try {
      const { openUrl } = await import('@tauri-apps/plugin-opener');
      await openUrl(url);
    } catch {
      window.open(url, '_blank');
    }
  }

  function toggleSub(i: number, hasRes: boolean, e: MouseEvent) {
    e.stopPropagation();
    if (!hasRes) return;
    openSubIdx = { ...openSubIdx, [i]: !openSubIdx[i] };
  }
</script>

<div class="web-search">

  <button
    class="search-head"
    class:active={!done}
    class:is-open={open && canExpand}
    class:non-interactive={!canExpand}
    onclick={() => {
      if (canExpand) open = !open;
    }}
    aria-expanded={canExpand ? open : false}
    type="button"
  >

    <span class="search-icon" class:alive={isAnimating} class:search-jelly={isAnimating && isMulti}>
      {#if isMulti}

        <svg
          width="14"
          height="14"
          viewBox="0 0 24 24"
          fill="none"
          stroke="currentColor"
          class="magnifier-svg-anim"
          class:is-active={isAnimating}
          onanimationiteration={handleAnimationIteration}
          aria-hidden="true"
        >
          <defs>
            <clipPath id="lens-clip-{run?.id || 'live'}">
              <circle cx="10.5" cy="10.5" r="6.2" />
            </clipPath>
          </defs>

          {#if isAnimating}
            <g clip-path="url(#lens-clip-{run?.id || 'live'})">
              <circle cx="10.5" cy="10.5" r="6.2" fill="rgba(255, 255, 255, 0.12)" stroke="none" />

              <line class="magnifier-radar-beam" x1="10.5" y1="10.5" x2="16.5" y2="10.5" stroke="#ffffff" stroke-width="1.8" stroke-linecap="round" />

              <circle class="magnifier-focus-ring" cx="10.5" cy="10.5" r="2.8" stroke="#ffffff" stroke-width="1.2" fill="none" />

              <path class="magnifier-glint" d="M 7 8 A 4.5 4.5 0 0 1 13 6.5" stroke="rgba(255, 255, 255, 0.75)" stroke-width="1.1" stroke-linecap="round" fill="none" />
            </g>
          {/if}

          <circle cx="10.5" cy="10.5" r="6.5" stroke="currentColor" stroke-width="2" />

          <line class="magnifier-handle" x1="15.2" y1="15.2" x2="21" y2="21" stroke="currentColor" stroke-width="2.5" stroke-linecap="round" />
        </svg>
      {:else}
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
      {/if}
    </span>

    <div class="search-label-wrap">
      {#if isMulti || queriesList.length > 1}

        <span class="search-prefix" class:wave={!done}>
          {done ? 'Searched across' : 'Searching across'}
        </span>
        <span class="query-num-chip">
          <Odometer value={fmtCount(queryCount)} />
        </span>
        <span class="search-prefix" class:wave={!done}>
          {queryCount === 1 ? 'query' : 'queries'}
        </span>
      {:else if run.query && run.query.trim()}

        <span class="search-prefix" class:wave={!done}>
          {done ? 'Searched for' : 'Searching for'}
        </span>
        <span class="search-target" title={run.query.trim()}>
          {run.query.trim()}
        </span>
      {:else}

        <span class="search-prefix" class:wave={!done}>
          {done ? 'Searched across' : 'Searching across'}
        </span>
        <span class="query-num-chip">
          <Odometer value="1" />
        </span>
        <span class="search-prefix" class:wave={!done}>
          query
        </span>
      {/if}
    </div>

    {#if done && count > 0}
      <div class="search-meta" in:fade={{ duration: 240 }}>
        <span class="meta-count">
          Found <span class="search-count"><Odometer value={fmtCount(displayCount)} /></span> source{count === 1 ? '' : 's'}
        </span>
        {#if topFavicons.length > 0}
          <div class="favicon-cluster">
            {#each topFavicons as fav, i}
              <div class="fav-bubble" style="z-index: {3 - i}; margin-left: {i > 0 ? '-6px' : '0'};">
                <img src={fav} alt="" draggable="false" />
              </div>
            {/each}
          </div>
        {/if}
      </div>
    {/if}

    {#if canExpand}
      <span class="search-chevron" class:open={open}>
        <Icon name="chevron" size={13} />
      </span>
    {/if}
  </button>

  {#if canExpand}
    <div class="search-body" class:open={open}>
      <div class="search-drawer-inner">

        <div class="search-accent-line"></div>

        <div class="search-content">
          {#if isMulti}

            <div class="multi-query-list">
              {#each queriesList as qText, idx (qText + idx)}
                {@const subResult = run.subResults?.[idx]}
                {@const subList = subResult?.results || (resultsList.length && idx === 0 ? resultsList : [])}
                <div
                  class="sub-query-block"
                  style="animation-delay: {idx * 60}ms"
                  in:fly={{ y: 8, duration: 250, easing: cubicOut }}
                >
                  <button
                    class="sub-query-head"
                    class:non-interactive={subList.length === 0}
                    onclick={(e) => toggleSub(idx, subList.length > 0, e)}
                    type="button"
                  >
                  <span class="sub-globe-icon" class:alive={!done || isAnimating}>
                    <svg
                      width="13"
                      height="13"
                      viewBox="0 0 24 24"
                      fill="none"
                      stroke="currentColor"
                      stroke-width="1.7"
                      stroke-linecap="round"
                      class="globe-svg-anim"
                      class:is-active={!done || isAnimating}
                      onanimationiteration={handleAnimationIteration}
                    >
                      <circle cx="12" cy="12" r="9" />
                      <path d="M3 12h18" />
                      <path d="M12 3c2.2 2.5 3.5 5.6 3.5 9s-1.3 6.5-3.5 9c-2.2-2.5-3.5-5.6-3.5-9S9.8 5.5 12 3z" />
                    </svg>
                  </span>
                  <span class="sub-prefix">{subList.length > 0 || done ? 'Searched for' : 'Searching for'}</span>
                  <span class="sub-target">{qText}</span>
                  {#if subList.length > 0}
                    <span class="sub-count-tag">{subList.length} results</span>
                    <span class="sub-chevron" class:open={Boolean(openSubIdx[idx])}>
                      <Icon name="chevron" size={11} />
                    </span>
                  {/if}
                </button>

                <div class="sub-drawer" class:open={Boolean(openSubIdx[idx]) && subList.length > 0}>
                  <div class="sub-drawer-clip">
                    {#if subList.length > 0}
                      <div class="sub-results-card">
                        <div class="source-list">
                          {#each subList as src, i (src.url || i)}
                            <button
                              class="source-row"
                              style="animation-delay: {Math.min(i, 8) * 35}ms"
                              onclick={() => openSource(src.url)}
                              type="button"
                            >
                              <div class="source-avatar">
                                <img src={faviconOf(src.url)} alt="" draggable="false" />
                              </div>
                              <div class="source-main">
                                <div class="source-title-row">
                                  <span class="source-title">{src.title}</span>
                                </div>
                                {#if src.snippet}
                                  <div class="source-snippet">{src.snippet}</div>
                                {/if}
                                <div class="source-url-row">
                                  <span class="source-domain">{domainOf(src.url)}</span>
                                  {#if src.date}
                                    <span class="source-date">· {src.date}</span>
                                  {/if}
                                </div>
                              </div>
                              <span class="source-go"><Icon name="chevron" size={11} /></span>
                            </button>
                          {/each}
                        </div>
                      </div>
                    {/if}
                  </div>
                </div>
              </div>
            {/each}
          </div>
        {:else if resultsList.length > 0}

          <div class="single-results-card">
            <div class="source-list">
              {#each resultsList as src, i (src.url || i)}
                <button
                  class="source-row"
                  style="animation-delay: {Math.min(i, 8) * 35}ms"
                  onclick={() => openSource(src.url)}
                  type="button"
                >
                  <div class="source-avatar">
                    <img src={faviconOf(src.url)} alt="" draggable="false" />
                  </div>
                  <div class="source-main">
                    <div class="source-title-row">
                      <span class="source-title">{src.title}</span>
                    </div>
                    {#if src.snippet}
                      <div class="source-snippet">{src.snippet}</div>
                    {/if}
                    <div class="source-url-row">
                      <span class="source-domain">{domainOf(src.url)}</span>
                      {#if src.date}
                        <span class="source-date">· {src.date}</span>
                      {/if}
                    </div>
                  </div>
                  <span class="source-go"><Icon name="chevron" size={11} /></span>
                </button>
              {/each}
            </div>
          </div>
        {/if}
      </div>
    </div>
  </div>
  {/if}
</div>

<style>
  .web-search {
    margin: 0;
    max-width: 100%;
  }

  .search-head {
    display: flex;
    align-items: center;
    gap: 7px;
    width: fit-content;
    max-width: 100%;
    padding: 4px 6px;
    margin-left: -6px;
    border: none;
    border-radius: 10px;
    background: none;
    cursor: pointer;
    user-select: none;
    transition: background 0.2s cubic-bezier(0.16, 1, 0.3, 1);
    animation: search-in 280ms cubic-bezier(0.16, 1, 0.3, 1);
    text-align: left;
  }

  @keyframes search-in {
    from {
      opacity: 0;
      transform: translateY(4px) scale(0.99);
    }
    to {
      opacity: 1;
      transform: translateY(0) scale(1);
    }
  }

  .search-head:hover {
    background: rgba(255, 255, 255, 0.04);
  }

  .search-head.non-interactive {
    cursor: default;
  }

  .search-head.non-interactive:hover {
    background: none;
  }

  .search-head.non-interactive:hover .search-prefix {
    color: rgba(255, 255, 255, 0.78);
  }

  .search-icon {
    display: flex;
    align-items: center;
    justify-content: center;
    color: rgba(255, 255, 255, 0.85);
    filter: drop-shadow(0 1px 2px rgba(0, 0, 0, 0.6));
    transition: color 0.2s cubic-bezier(0.16, 1, 0.3, 1);
    flex-shrink: 0;
  }

  .search-head.active .search-icon {
    color: #ffffff;
  }

  :global(.light-theme) .search-icon {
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

  .magnifier-svg-anim {
    transform-origin: 10.5px 10.5px;
    display: block;
    overflow: visible;
    transition: transform 0.4s cubic-bezier(0.16, 1, 0.3, 1);
    transform: translate(0, 0) rotate(0deg) scale(1);
  }

  .magnifier-svg-anim.is-active {
    animation: magnifierScanning 2.4s cubic-bezier(0.45, 0.05, 0.55, 0.95) infinite;
  }

  @keyframes magnifierScanning {
    0% {
      transform: translate(0, 0) rotate(0deg) scale(1);
    }
    20% {
      transform: translate(-1.6px, -1.2px) rotate(-14deg) scale(1.08);
    }
    45% {
      transform: translate(1.6px, -1.4px) rotate(12deg) scale(1.12);
    }
    70% {
      transform: translate(1.1px, 1.3px) rotate(-8deg) scale(1.05);
    }
    88% {
      transform: translate(-0.8px, 0.7px) rotate(4deg) scale(0.98);
    }
    100% {
      transform: translate(0, 0) rotate(0deg) scale(1);
    }
  }

  .magnifier-radar-beam {
    transform-origin: 10.5px 10.5px;
    animation: magnifierRadar 1.2s linear infinite;
  }

  @keyframes magnifierRadar {
    from {
      transform: rotate(0deg);
      opacity: 0.95;
    }
    50% {
      opacity: 0.45;
    }
    to {
      transform: rotate(360deg);
      opacity: 0.95;
    }
  }

  .magnifier-focus-ring {
    transform-origin: 10.5px 10.5px;
    animation: magnifierPulse 1.6s cubic-bezier(0.16, 1, 0.3, 1) infinite;
  }

  @keyframes magnifierPulse {
    0% {
      transform: scale(0.3);
      opacity: 1;
    }
    60% {
      transform: scale(1.5);
      opacity: 0.3;
    }
    100% {
      transform: scale(2);
      opacity: 0;
    }
  }

  .magnifier-glint {
    animation: magnifierGlint 2.4s ease-in-out infinite;
  }

  @keyframes magnifierGlint {
    0%, 100% {
      opacity: 0.35;
    }
    50% {
      opacity: 0.95;
    }
  }

  .search-head.active .search-icon.search-jelly {
    animation: searchJellyBob 2.4s cubic-bezier(0.34, 1.2, 0.64, 1) infinite;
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

  @keyframes searchJellyBob {
    0%, 100% {
      transform: scale(1, 1) translateY(0);
    }
    30% {
      transform: scale(1.15, 0.88) translateY(1px);
    }
    60% {
      transform: scale(0.92, 1.14) translateY(-2px);
    }
    80% {
      transform: scale(1.04, 0.96) translateY(0);
    }
  }

  .search-label-wrap {
    display: flex;
    align-items: center;
    gap: 5px;
    font-size: 13.5px;
    font-weight: 500;
    letter-spacing: -0.1px;
    line-height: 1.25;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .search-prefix {
    color: rgba(255, 255, 255, 0.78);
    transition: color 0.2s cubic-bezier(0.16, 1, 0.3, 1);
    flex-shrink: 0;
    text-shadow: 0 1px 2px rgba(0, 0, 0, 0.75);
  }

  .search-head:hover .search-prefix {
    color: #ffffff;
  }

  .search-prefix.wave {
    background: linear-gradient(
      100deg,
      #8e8e8e 0%,
      #8e8e8e 36%,
      #ffffff 50%,
      #8e8e8e 64%,
      #8e8e8e 100%
    );
    background-size: 300% 100%;
    -webkit-background-clip: text;
    background-clip: text;
    color: transparent;
    animation: search-wave 3.2s linear infinite;
  }

  @keyframes search-wave {
    from { background-position: 150% 0; }
    to { background-position: -150% 0; }
  }

  .search-target {
    color: #ffffff;
    font-family: var(--font-sans);
    font-weight: 500;
    max-width: 320px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    text-shadow: 0 1px 2px rgba(0, 0, 0, 0.85);
  }

  .query-num-chip {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    color: #d8d8d8;
    font-weight: 600;
    font-family: var(--font-mono);
    font-size: 13px;
    padding: 0 1px;
    line-height: 1;
  }

  .search-meta {
    display: flex;
    align-items: center;
    gap: 8px;
    margin-left: 6px;
    flex-shrink: 0;
  }

  .meta-count {
    display: inline-flex;
    align-items: center;
    gap: 3px;
    font-size: 13px;
    color: rgba(255, 255, 255, 0.82);
    text-shadow: 0 1px 2px rgba(0, 0, 0, 0.75);
    font-weight: 500;
    line-height: 1.25;
  }

  :global(.light-theme) .meta-count {
    color: rgba(0, 0, 0, 0.65);
    text-shadow: none;
  }

  .search-count {
    font-family: var(--font-mono);
    font-size: 12.5px;
    font-weight: 600;
    color: #ffffff;
    text-shadow: 0 1px 2px rgba(0, 0, 0, 0.75);
    margin: 0 1px;
    display: inline-flex;
    align-items: center;
    vertical-align: middle;
  }

  :global(.light-theme) .search-count {
    color: #000000;
    text-shadow: none;
  }

  .favicon-cluster {
    display: inline-flex;
    align-items: center;
  }

  .fav-bubble {
    width: 17px;
    height: 17px;
    border-radius: 50%;
    background: #181818;
    border: 1.5px solid #0d0d0d;
    box-shadow: 0 1px 3px rgba(0, 0, 0, 0.4);
    display: flex;
    align-items: center;
    justify-content: center;
    overflow: hidden;
    flex-shrink: 0;
    position: relative;
    transition: transform 0.25s cubic-bezier(0.16, 1, 0.3, 1);
  }

  .search-head:hover .fav-bubble {
    transform: translateY(-1px);
  }

  .fav-bubble img {
    width: 11px;
    height: 11px;
    object-fit: contain;
    border-radius: 50%;
  }

  .search-chevron {
    display: flex;
    align-items: center;
    color: rgba(255, 255, 255, 0.85);
    filter: drop-shadow(0 1px 2px rgba(0, 0, 0, 0.6));
    transition: transform 0.35s cubic-bezier(0.16, 1, 0.3, 1);
    margin-left: 3px;
    flex-shrink: 0;
  }

  :global(.light-theme) .search-chevron {
    color: rgba(0, 0, 0, 0.75);
    filter: none;
  }

  .search-chevron.open {
    transform: rotate(180deg);
  }

  .search-body {
    display: grid;
    grid-template-rows: 0fr;
    opacity: 0;
    transition:
      grid-template-rows 0.52s cubic-bezier(0.16, 1, 0.3, 1),
      opacity 0.42s cubic-bezier(0.16, 1, 0.3, 1),
      margin-top 0.52s cubic-bezier(0.16, 1, 0.3, 1);
    margin-top: 0;
  }

  .search-body.open {
    grid-template-rows: 1fr;
    opacity: 1;
    margin-top: 7px;
  }

  .search-drawer-inner {
    overflow: hidden;
    min-height: 0;
    display: flex;
    align-items: stretch;
    gap: 12px;
    padding-left: 2px;
  }

  .sub-drawer {
    display: grid;
    grid-template-rows: 0fr;
    opacity: 0;
    transition:
      grid-template-rows 0.45s cubic-bezier(0.16, 1, 0.3, 1),
      opacity 0.35s cubic-bezier(0.16, 1, 0.3, 1),
      margin-top 0.45s cubic-bezier(0.16, 1, 0.3, 1);
    margin-top: 0;
  }

  .sub-drawer.open {
    grid-template-rows: 1fr;
    opacity: 1;
    margin-top: 4px;
  }

  .sub-drawer-clip {
    overflow: hidden;
    min-height: 0;
  }

  .search-accent-line {
    width: 2px;
    border-radius: 2px;
    background: rgba(255, 255, 255, 0.12);
    flex-shrink: 0;
    margin: 4px 0;
    transition: background 0.3s cubic-bezier(0.16, 1, 0.3, 1);
  }

  .search-head:hover + .search-body .search-accent-line,
  .search-body:hover .search-accent-line {
    background: rgba(255, 255, 255, 0.22);
  }

  .search-content {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .single-results-card,
  .sub-results-card {
    background: rgba(255, 255, 255, 0.035);
    border-radius: 14px;
    padding: 8px;
    max-width: 580px;
    box-shadow: 0 4px 20px rgba(0, 0, 0, 0.25);
  }

  .source-list {
    display: flex;
    flex-direction: column;
    gap: 3px;
    max-height: 280px;
    overflow-y: auto;

    -webkit-mask-image: linear-gradient(
      to bottom,
      transparent 0,
      #000 14px,
      #000 calc(100% - 16px),
      transparent 100%
    );
    mask-image: linear-gradient(
      to bottom,
      transparent 0,
      #000 14px,
      #000 calc(100% - 16px),
      transparent 100%
    );
  }

  .source-row {
    display: flex;
    align-items: flex-start;
    gap: 10px;
    width: 100%;
    padding: 7px 10px;
    border: none;
    border-radius: 10px;
    background: none;
    text-align: left;
    cursor: pointer;
    transition: background 0.18s cubic-bezier(0.16, 1, 0.3, 1);
    animation: source-fade-slide 340ms cubic-bezier(0.16, 1, 0.3, 1) backwards;
  }

  @keyframes source-fade-slide {
    from {
      opacity: 0;
      transform: translateY(6px);
    }
    to {
      opacity: 1;
      transform: translateY(0);
    }
  }

  .source-row:hover {
    background: rgba(255, 255, 255, 0.055);
  }

  .source-avatar {
    width: 18px;
    height: 18px;
    border-radius: 50%;
    background: #1e1e1e;
    display: flex;
    align-items: center;
    justify-content: center;
    flex-shrink: 0;
    margin-top: 2px;
    overflow: hidden;
  }

  .source-avatar img {
    width: 12px;
    height: 12px;
    object-fit: contain;
    border-radius: 50%;
  }

  .source-main {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .source-title-row {
    display: flex;
    align-items: center;
    gap: 6px;
  }

  .source-title {
    font-size: 13px;
    font-weight: 550;
    color: var(--text, #f0f0f0);
    text-shadow: 0 1px 2px rgba(0, 0, 0, 0.85);
    line-height: 1.35;
    display: -webkit-box;
    -webkit-line-clamp: 1;
    line-clamp: 1;
    -webkit-box-orient: vertical;
    overflow: hidden;
  }

  .source-row:hover .source-title {
    color: #ffffff;
    text-decoration: underline;
    text-underline-offset: 2px;
  }

  .source-snippet {
    font-size: 11.5px;
    color: rgba(255, 255, 255, 0.78);
    text-shadow: 0 1px 2px rgba(0, 0, 0, 0.85);
    line-height: 1.45;
    display: -webkit-box;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    -webkit-box-orient: vertical;
    overflow: hidden;
  }

  :global(.light-theme) .source-snippet {
    color: #444444;
    text-shadow: none;
  }

  .source-url-row {
    display: flex;
    align-items: center;
    gap: 5px;
    margin-top: 1px;
  }

  .source-domain {
    font-family: var(--font-mono);
    font-size: 10.5px;
    color: rgba(255, 255, 255, 0.65);
    text-shadow: 0 1px 2px rgba(0, 0, 0, 0.8);
  }

  .source-date {
    font-family: var(--font-mono);
    font-size: 10.5px;
    color: rgba(255, 255, 255, 0.45);
    text-shadow: 0 1px 2px rgba(0, 0, 0, 0.8);
    white-space: nowrap;
  }

  :global(.light-theme) .source-domain {
    color: #666666;
    text-shadow: none;
  }

  :global(.light-theme) .source-date {
    color: #888888;
    text-shadow: none;
  }

  .source-go {
    flex-shrink: 0;
    display: flex;
    align-items: center;
    color: rgba(255, 255, 255, 0.85);
    filter: drop-shadow(0 1px 2px rgba(0, 0, 0, 0.7));
    opacity: 0;
    transform: translateX(-3px);
    transition: opacity 0.2s cubic-bezier(0.16, 1, 0.3, 1), transform 0.2s cubic-bezier(0.16, 1, 0.3, 1);
    margin-top: 3px;
  }

  .source-row:hover .source-go {
    opacity: 1;
    transform: translateX(0);
  }

  .multi-query-list {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .sub-query-block {
    display: flex;
    flex-direction: column;
    gap: 4px;
    max-width: 580px;
    animation: source-fade-slide 320ms cubic-bezier(0.16, 1, 0.3, 1) backwards;
  }

  .sub-query-head {
    display: flex;
    align-items: center;
    gap: 7px;
    width: 100%;
    padding: 4px 6px;
    border: none;
    border-radius: 8px;
    background: none;
    cursor: pointer;
    text-align: left;
    transition: background 0.18s cubic-bezier(0.16, 1, 0.3, 1);
  }

  .sub-query-head:hover {
    background: rgba(255, 255, 255, 0.04);
  }

  .sub-query-head.non-interactive {
    cursor: default;
  }

  .sub-query-head.non-interactive:hover {
    background: none;
  }

  .sub-query-head.non-interactive:hover .sub-prefix {
    color: rgba(255, 255, 255, 0.75);
  }

  .sub-globe-icon {
    display: flex;
    align-items: center;
    color: rgba(255, 255, 255, 0.85);
    filter: drop-shadow(0 1px 2px rgba(0, 0, 0, 0.6));
    flex-shrink: 0;
  }

  :global(.light-theme) .sub-globe-icon {
    color: rgba(0, 0, 0, 0.75);
    filter: none;
  }

  .sub-globe-icon.alive svg {
    transform-origin: center center;
    animation: globeSpinAccelerate 2.8s cubic-bezier(0.4, 0, 0.2, 1) infinite;
  }

  .sub-prefix {
    font-size: 13px;
    color: rgba(255, 255, 255, 0.75);
    transition: color 0.18s cubic-bezier(0.16, 1, 0.3, 1);
    flex-shrink: 0;
    text-shadow: 0 1px 2px rgba(0, 0, 0, 0.7);
  }

  .sub-query-head:hover .sub-prefix {
    color: #ffffff;
  }

  .sub-target {
    font-size: 13px;
    color: #ffffff;
    font-weight: 500;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    max-width: 320px;
    text-shadow: 0 1px 2px rgba(0, 0, 0, 0.8);
  }

  .sub-count-tag {
    font-size: 11.5px;
    color: rgba(255, 255, 255, 0.75);
    text-shadow: 0 1px 2px rgba(0, 0, 0, 0.7);
    font-family: var(--font-mono);
    margin-left: auto;
    padding-left: 8px;
  }

  :global(.light-theme) .sub-count-tag {
    color: rgba(0, 0, 0, 0.6);
    text-shadow: none;
  }

  .sub-chevron {
    display: flex;
    align-items: center;
    color: rgba(255, 255, 255, 0.85);
    filter: drop-shadow(0 1px 2px rgba(0, 0, 0, 0.6));
    transition: transform 0.3s cubic-bezier(0.16, 1, 0.3, 1);
  }

  :global(.light-theme) .sub-chevron {
    color: rgba(0, 0, 0, 0.75);
    filter: none;
  }

  .sub-chevron.open {
    transform: rotate(180deg);
  }
</style>
