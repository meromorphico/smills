<script lang="ts">

  import { onMount, onDestroy, tick } from 'svelte';
  import { fade, fly } from 'svelte/transition';
  import { cubicOut } from 'svelte/easing';
  import Icon from './Icon.svelte';
  import PopoverTray from './PopoverTray.svelte';
  import Markdown from './Markdown.svelte';
  import { prepareStreamingSource } from '../markdown';
  import { downloads, downloadsOpen, startDownload, fmtBytes, dlKey, hideCard, revealCard } from '../stores/downloads';
  import { hardwareInfo, fetchHardwareInfo } from '../stores/hardware';
  import type { HfModel, HfModelDetails, HfQuant } from '../types';

  let { onclose }: { onclose: () => void } = $props();

  let query = $state('');
  let loading = $state(true);
  let errorNotice = $state('');
  let results = $state<HfModel[]>([]);
  let searchInput = $state<HTMLInputElement>();

  let hfListEl = $state<HTMLDivElement | null>(null);
  let hfDetailEl = $state<HTMLDivElement | null>(null);
  let hfListFadeTop = $state(false);
  let hfListFadeBot = $state(false);
  let hfDetailFadeTop = $state(false);
  let hfDetailFadeBot = $state(false);

  function updateHfScrollFades() {
    if (hfListEl) {
      const { scrollTop, scrollHeight, clientHeight } = hfListEl;
      hfListFadeTop = scrollTop > 4;
      hfListFadeBot = scrollHeight - scrollTop - clientHeight > 4;
    } else {
      hfListFadeTop = false;
      hfListFadeBot = false;
    }

    if (hfDetailEl) {
      const { scrollTop, scrollHeight, clientHeight } = hfDetailEl;
      hfDetailFadeTop = scrollTop > 4;
      hfDetailFadeBot = scrollHeight - scrollTop - clientHeight > 4;
    } else {
      hfDetailFadeTop = false;
      hfDetailFadeBot = false;
    }
  }

  $effect(() => {
    const _r = results.length;
    const _o = officialOnly;
    const _d = detail?.id;
    const _md = revealedMd.length;
    const _dl = detailLoading;
    const _l = loading;
    requestAnimationFrame(updateHfScrollFades);
  });

  type SortKey = 'trending' | 'likes' | 'downloads' | 'compat';
  const SORTS: { key: SortKey; label: string }[] = [
    { key: 'trending', label: 'Trending' },
    { key: 'likes', label: 'Most likes' },
    { key: 'downloads', label: 'Most downloads' },
    { key: 'compat', label: 'Fits my hardware' },
  ];
  let sortBy = $state<SortKey>('trending');
  let officialOnly = $state(false);
  let sortOpen = $state(false);
  let sortWrapEl = $state<HTMLElement>();

  type Fit = 'green' | 'yellow' | 'red';
  function fitOfBytes(bytes: number): Fit | null {
    const hw = $hardwareInfo;
    if (!hw || hw.gpu_vram_mb <= 0) return null;
    const vram = hw.gpu_vram_mb * 1_048_576;
    const ram = hw.total_ram_mb * 1_048_576;

    if (bytes <= vram * 0.9) return 'green';
    if (bytes <= vram + ram * 0.6) return 'yellow';
    return 'red';
  }

  function guessParams(id: string): number | null {
    const m = id.match(/(\d+(?:\.\d+)?)[bB](?![a-zA-Z])/);
    return m ? Math.round(parseFloat(m[1]) * 1e9) : null;
  }

  function fitOfModel(m: HfModel): Fit | null {
    const params = m.params_total ?? guessParams(m.id);

    return params ? fitOfBytes(params * 0.57) : null;
  }

  function fitTip(fit: Fit): string {
    if (fit === 'green') return 'The model fully fits in VRAM on this device.';
    if (fit === 'yellow') return 'The model fits only with part of its weights offloaded into system RAM.';
    return "This model doesn't fit in memory. Choose a different quant or a different model.";
  }

  function fitRank(fit: Fit | null): number {
    return fit === 'green' ? 0 : fit === 'yellow' ? 1 : fit === 'red' ? 3 : 2;
  }

  const shownResults = $derived(
    sortBy === 'compat'
      ? results

          .filter(m => {
            const f = fitOfModel(m);
            return f === 'green' || f === 'yellow';
          })
          .sort((a, b) => fitRank(fitOfModel(a)) - fitRank(fitOfModel(b)))
      : results,
  );

  let qtip = $state<{ x: number; y: number; text: string } | null>(null);
  function showQtip(e: MouseEvent, fit: Fit) {
    const r = (e.currentTarget as HTMLElement).getBoundingClientRect();
    qtip = { x: r.left + r.width / 2, y: r.top, text: fitTip(fit) };
  }
  function hideQtip() {
    qtip = null;
  }

  let selected = $state<HfModel | null>(null);
  let detail = $state<HfModelDetails | null>(null);
  let detailLoading = $state(false);
  let detailError = $state('');
  let readmeRaw = $state('');
  let revealedLen = $state(0);
  let selectToken = 0;
  let revealTimer: ReturnType<typeof setInterval> | null = null;

  let quants = $state<HfQuant[] | null>(null);
  let quantOpen = $state(false);
  let quantPickedLabel = $state<string | null>(null);
  let launching = $state(false);
  let launchBtnEl = $state<HTMLButtonElement>();
  let flightEl = $state<HTMLDivElement>();
  let flight = $state<{ x: number; y: number; dx: number; dy: number } | null>(null);

  const picked = $derived(quants?.find(q => q.label === quantPickedLabel) ?? null);
  const activeForModel = $derived(
    selected
      ? $downloads.find(
          x => x.model_id === selected?.id && (x.status === 'running' || x.status === 'paused'),
        )
      : undefined,
  );
  const downloadPct = $derived(
    activeForModel && activeForModel.total > 0
      ? Math.min(100, Math.round((activeForModel.downloaded / activeForModel.total) * 100))
      : 0,
  );

  let invokeFn: ((cmd: string, args?: Record<string, unknown>) => Promise<unknown>) | null = null;

  onMount(async () => {

    if (typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window) {
      try {
        const core = await import('@tauri-apps/api/core');
        invokeFn = core.invoke;
      } catch {
        invokeFn = null;
      }
    }
    if (!$hardwareInfo) await fetchHardwareInfo();
    await runSearch('');
    requestAnimationFrame(() => searchInput?.focus());
  });

  async function runSearch(q: string) {
    errorNotice = '';
    if (!invokeFn) {
      errorNotice = 'The desktop backend is required for Hugging Face search.';
      loading = false;
      return;
    }
    loading = true;
    try {
      results = (await invokeFn('hf_search_models', {
        query: q,
        sort: sortBy,
        official: officialOnly,
      })) as HfModel[];
    } catch (e) {
      errorNotice = String(e).replace(/^Error:\s*/, '') || 'Search failed.';
      results = [];
    } finally {
      loading = false;
    }
  }

  function setSort(key: SortKey) {
    sortOpen = false;
    if (sortBy === key) return;
    sortBy = key;
    runSearch(query);
  }

  function setOfficial(v: boolean) {
    if (officialOnly === v) return;
    officialOnly = v;
    runSearch(query);
  }

  function select(m: HfModel) {
    selectToken++;
    const token = selectToken;
    selected = m;
    detail = null;
    detailLoading = true;
    detailError = '';
    readmeRaw = '';
    revealedLen = 0;
    quants = null;
    quantOpen = false;
    quantPickedLabel = null;
    launching = false;
    stopReveal();

    if (!invokeFn) {
      detailLoading = false;
      detailError = 'The desktop backend is required.';
      return;
    }

    invokeFn('hf_model_details', { modelId: m.id })
      .then(d => {
        if (token !== selectToken) return;
        detail = d as HfModelDetails;
        detailLoading = false;
        if (!invokeFn) return;

        invokeFn('hf_quants', { modelId: m.id })
          .then(qs => {
            if (token !== selectToken) return;
            const list = qs as HfQuant[];
            quants = list;

            const pool =
              sortBy === 'compat' ? list.filter(q => fitOfBytes(q.size) !== 'red') : list;
            const preferred = pool.find(q => q.label === 'Q4_K_M') ?? pool[0] ?? list[0];
            quantPickedLabel = preferred?.label ?? null;
          })
          .catch(() => {
            if (token !== selectToken) return;
            quants = [];
          });
      })
      .catch(e => {
        if (token !== selectToken) return;
        detailLoading = false;
        detailError = String(e).replace(/^Error:\s*/, '') || 'Failed to load model.';
      });

    invokeFn('hf_readme', { modelId: m.id })
      .then(r => {
        if (token !== selectToken) return;
        readmeRaw = rewriteAssets(stripFrontMatter(String(r)), m.id);
        startReveal(token);
      })
      .catch(() => {
        if (token !== selectToken) return;
        readmeRaw = '';
      });
  }

  let flightAnim: Animation | null = null;

  function startDl() {
    if (!selected || !picked || launching || activeForModel) return;

    const runningCount = $downloads.filter(x => x.status === 'running').length;
    if (runningCount >= 2) {
      errorNotice = 'Only 2 parallel downloads  - ” pause or cancel the current ones first.';
      return;
    }

    const from = launchBtnEl?.getBoundingClientRect() ?? null;
    launching = true;
    const key = dlKey(selected.id, picked.parts[0]);
    hideCard(key);
    flyingKey = key;
    downloadsOpen.set(true);
    void runFlight(from, key);
  }

  async function runFlight(from: DOMRect | null, key: string) {
    startDownload(selected!.id, picked!.parts[0], picked!.parts, picked!.size).then(id => {
      if (id == null) {
        revealCard(key);
        errorNotice = 'Download failed to start.';
      }
    });
    const target = document.querySelector('.dl-nav-btn')?.getBoundingClientRect();
    if (!from || from.width <= 0 || !target || target.width <= 0) {
      revealCard(key);
      flyingKey = null;
      launching = false;
      return;
    }
    const cx = from.left + from.width / 2 - 17;
    const cy = from.top + from.height / 2 - 17;
    flight = {
      x: cx,
      y: cy,
      dx: target.left + target.width / 2 - (cx + 17),
      dy: target.top + target.height / 2 - (cy + 17),
    };
    await tick();
    const el = flightEl;
    if (!el || !flight) {
      revealCard(key);
      flyingKey = null;
      launching = false;
      return;
    }
    const anim = el.animate(
      [
        { transform: 'translate(0, 0) scale(0)', opacity: 0, offset: 0 },
        { transform: 'translate(0, -10px) scale(1.18)', opacity: 1, offset: 0.16 },
        { transform: 'translate(0, -72px) scale(1.1)', opacity: 1, offset: 0.38 },
        {
          transform: `translate(${flight.dx}px, ${flight.dy}px) scale(0.45)`,
          opacity: 0.95,
          offset: 0.9,
        },
        {
          transform: `translate(${flight.dx}px, ${flight.dy}px) scale(0.1)`,
          opacity: 0,
          offset: 1,
        },
      ],
      { duration: 550, easing: 'cubic-bezier(0.45, 0, 0.3, 1)', fill: 'forwards' },
    );
    flightAnim = anim;
    anim.onfinish = () => {
      flightAnim = null;
      if (flyingKey) {
        revealCard(flyingKey);
        flyingKey = null;
      }
      flight = null;
      launching = false;
    };
    setTimeout(() => {

      if (flyingKey === key) {
        flightAnim?.cancel();
        flightAnim = null;
        revealCard(key);
        flyingKey = null;
      }
      flight = null;
      if (launching) launching = false;
    }, 1500);
  }

  let flyingKey: string | null = null;

  onDestroy(() => {
    flightAnim?.cancel();
    flightAnim = null;
    if (flyingKey) revealCard(flyingKey);
    flyingKey = null;
    flight = null;
  });

  function startReveal(token: number) {
    revealedLen = 0;
    const total = readmeRaw.length;
    const step = Math.max(28, Math.ceil(total / 110));
    revealTimer = setInterval(() => {
      if (token !== selectToken) {
        stopReveal();
        return;
      }
      revealedLen = Math.min(total, revealedLen + step);
      if (revealedLen >= total) stopReveal();
    }, 24);
  }

  function stopReveal() {
    if (revealTimer) {
      clearInterval(revealTimer);
      revealTimer = null;
    }
  }

  const revealedMd = $derived(
    readmeRaw ? prepareStreamingSource(readmeRaw.slice(0, revealedLen)) : '',
  );
  const revealDone = $derived(readmeRaw.length > 0 && revealedLen >= readmeRaw.length);

  function stripFrontMatter(md: string): string {
    const m = md.match(/^\uFEFF?---[ \t]*\r?\n[\s\S]*?\r?\n---[ \t]*(?:\r?\n|$)/);
    return m ? md.slice(m[0].length) : md;
  }

  function rewriteAssets(md: string, repoId: string): string {
    const base = `https://huggingface.co/${repoId}/resolve/main`;
    const normalizeImgUrl = (src: string): string => {
      const trimmed = src.trim();
      if (/^(https?:|data:)/.test(trimmed)) {
        return trimmed.replace(
          /^(https?:\/\/huggingface\.co\/[^/]+\/[^/]+)\/blob\/(main|master)\//i,
          '$1/resolve/$2/',
        );
      }
      return `${base}/${trimmed.replace(/^\.?[/]/, '')}`;
    };
    return md
      .replace(/!\[([^\]]*)\]\(([^)\s]+)\)/g, (_full, alt: string, src: string) => {
        return `![${alt}](${normalizeImgUrl(src)})`;
      })
      .replace(/<img([^>]*?)src=["']([^"']+)["']/g, (_full, pre: string, src: string) => {
        return `<img${pre}src="${normalizeImgUrl(src)}"`;
      });
  }

  // в”Ђв”Ђ Debounced live search while typing в”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђ
  let debounce: ReturnType<typeof setTimeout> | null = null;
  const flush = () => {
    debounce = null;
    runSearch(query);
  };
  function onInput() {
    if (debounce) clearTimeout(debounce);
    debounce = setTimeout(flush, 350);
  }
  function onSearchKeydown(e: KeyboardEvent) {
    if (e.key === 'Enter') {
      if (debounce) clearTimeout(debounce);
      debounce = null;
      runSearch(query);
    }
  }

  function fmtNum(n: number): string {
    if (n >= 1_000_000) return `${(n / 1_000_000).toFixed(1)}M`;
    if (n >= 1_000) return `${(n / 1_000).toFixed(1)}K`;
    return String(n);
  }

  /** 27320697856 -> "27B"  - ” integer, no floating point */
  function fmtParams(n: number): string {
    if (n >= 1_000_000_000_000) return `${Math.round(n / 1_000_000_000_000)}T`;
    if (n >= 1_000_000_000) return `${Math.round(n / 1_000_000_000)}B`;
    if (n >= 1_000_000) return `${Math.round(n / 1_000_000)}M`;
    return String(n);
  }

  async function openOnHf() {
    if (!selected) return;
    const url = `https://huggingface.co/${selected.id}`;
    try {
      const { openUrl } = await import('@tauri-apps/plugin-opener');
      await openUrl(url);
    } catch {
      window.open(url, '_blank');
    }
  }

  function fmtAgo(iso: string): string {
    if (!iso) return '';
    const days = Math.floor((Date.now() - new Date(iso).getTime()) / 86_400_000);
    if (days <= 0) return 'today';
    if (days === 1) return 'yesterday';
    if (days < 30) return `${days} days ago`;
    const months = Math.floor(days / 30);
    if (months < 12) return `${months} mo ago`;
    return `${Math.floor(months / 12)} y ago`;
  }

  function onOverlayClick(e: MouseEvent) {
    if (e.target === e.currentTarget) onclose();
  }

  function onKeydown(e: KeyboardEvent) {
    if (e.key === 'Escape') {
      if (sortOpen) {
        sortOpen = false;
        return;
      }
      onclose();
    }
  }

  function onGlobalClick(e: MouseEvent) {
    if (sortOpen && sortWrapEl && !sortWrapEl.contains(e.target as Node)) sortOpen = false;
  }

  onDestroy(() => {
    if (debounce) clearTimeout(debounce);
    stopReveal();
  });
</script>

<svelte:window onkeydown={onKeydown} onclick={onGlobalClick} />

<div
  class="hf-overlay"
  onclick={onOverlayClick}
  onkeydown={e => e.key === 'Escape' && !sortOpen && onclose()}
  role="dialog"
  aria-modal="true"
  aria-label="New model from Hugging Face"
  tabindex="-1"
  transition:fade={{ duration: 180 }}
>
  <div
    class="hf-card"
    class:wide={!!selected}
    in:fly={{ y: 22, duration: 380, easing: cubicOut }}
    out:fade={{ duration: 140 }}
  >
    <header class="hf-head">
      <div class="hf-head-left">
        <div class="hf-title">New Model</div>
        <div class="hf-seg" class:alt={officialOnly} role="tablist" aria-label="Model source">
          <span class="hf-seg-knob" aria-hidden="true"></span>
          <button
            class="hf-seg-opt"
            class:active={!officialOnly}
            onclick={() => setOfficial(false)}
            role="tab"
            aria-selected={!officialOnly}
          >All</button>
          <button
            class="hf-seg-opt"
            class:active={officialOnly}
            onclick={() => setOfficial(true)}
            role="tab"
            aria-selected={officialOnly}
          >Official</button>
        </div>
      </div>
      <button class="icon-btn" onclick={onclose} aria-label="Close">
        <Icon name="close" size={16} />
      </button>
    </header>

    <div class="hf-search">
      <Icon name="external" size={15} />
      <input
        bind:this={searchInput}
        bind:value={query}
        oninput={onInput}
        onkeydown={onSearchKeydown}
        placeholder="Search models on Hugging Face..."
        aria-label="Search models on Hugging Face"
        spellcheck="false"
      />
      <div class="hf-sort-wrap" bind:this={sortWrapEl}>
        <button
          class="hf-sort-btn"
          class:active={sortOpen}
          onclick={() => (sortOpen = !sortOpen)}
          aria-label="Sort results"
          aria-expanded={sortOpen}
        >

          <svg
            viewBox="0 0 16 16"
            width="15"
            height="15"
            fill="none"
            stroke="currentColor"
            stroke-width="1.7"
            stroke-linecap="round"
            stroke-linejoin="round"
            aria-hidden="true"
          >
            <path d="M5.5 13V3M5.5 3 3.2 5.3M5.5 3l2.3 2.3" />
            <path d="M10.5 3v10M10.5 13l2.3-2.3M10.5 13l-2.3-2.3" />
          </svg>
        </button>
        {#if sortOpen}
          <PopoverTray
            class="hf-sort-menu"
            direction="down"
            align="end"
            role="menu"
          >
            {#each SORTS as s (s.key)}
              <button class="hf-sort-item" class:active={sortBy === s.key} data-popover-item onclick={() => setSort(s.key)} role="menuitem">
                <span>{s.label}</span>
                {#if sortBy === s.key}
                  <span class="hf-sort-check"><Icon name="check" size={12} strokeWidth={2.6} /></span>
                {/if}
              </button>
            {/each}
          </PopoverTray>
        {/if}
      </div>
    </div>

    <div class="hf-panels">

      <div
        class="hf-list"
        class:fade-top={hfListFadeTop}
        class:fade-bot={hfListFadeBot}
        bind:this={hfListEl}
        onscroll={updateHfScrollFades}
      >
        {#if loading}
          <div class="hf-loader">
            <div class="typing-dots hf-dots">
              <span></span><span></span><span></span>
            </div>
            <span class="hf-loader-text">Loading models</span>
          </div>
        {:else if errorNotice}
          <div class="hf-state">
            <Icon name="alert" size={16} />
            <span>{errorNotice}</span>
            <button class="btn btn-ghost hf-retry" onclick={() => runSearch(query)}>Retry</button>
          </div>
        {:else if results.length === 0}
          <div class="hf-state">
            <Icon name="info" size={16} />
            <span>Nothing found for "{query}"</span>
          </div>
        {:else}
          {#each shownResults as m, i (m.id)}
            <button
              class="hf-row"
              class:active={selected?.id === m.id}
              style="animation-delay: {Math.min(i, 14) * 35}ms"
              onclick={() => select(m)}
            >
              <span class="hf-avatar">
                <span class="hf-avatar-fallback" aria-hidden="true">{m.author.charAt(0).toUpperCase()}</span>
                {#if m.avatar_url}
                  <img
                    src={m.avatar_url}
                    alt="{m.author} logo"
                    loading="lazy"
                    onerror={e => (e.currentTarget as HTMLElement).style.setProperty('display', 'none')}
                  />
                {/if}
              </span>
              <span class="hf-row-info">
                <span class="hf-row-name">
                  <span class="hf-row-name-text">{m.id}</span>
                  {#if m.author === 'meromorphic'}
                    <span class="hf-official">
                      <Icon name="check" size={9} strokeWidth={3.4} />
                    </span>
                  {/if}
                </span>
                <span class="hf-row-meta">
                  <span class="hf-meta-item">{m.author}</span>
                  <span class="hf-meta-item"><Icon name="download" size={11} strokeWidth={2.2} /> {fmtNum(m.downloads)}</span>
                  <span class="hf-meta-item"><Icon name="heart" size={11} strokeWidth={2.2} /> {fmtNum(m.likes)}</span>
                  <span class="hf-meta-item">{fmtAgo(m.last_modified)}</span>
                </span>
              </span>
            </button>
          {/each}
        {/if}
      </div>

      {#if selected}
        <div
          class="hf-detail-shell"
          in:fly={{ x: 30, duration: 520, delay: 140, easing: cubicOut }}
          out:fade={{ duration: 110 }}
        >
          <div
            class="hf-detail"
            class:fade-top={hfDetailFadeTop}
            class:fade-bot={hfDetailFadeBot}
            bind:this={hfDetailEl}
            onscroll={updateHfScrollFades}
          >
          {#if detailLoading}
            <div class="hf-loader">
              <div class="typing-dots hf-dots">
                <span></span><span></span><span></span>
              </div>
              <span class="hf-loader-text">Loading model</span>
            </div>
          {:else if detailError}
            <div class="hf-state">
              <Icon name="alert" size={16} />
              <span>{detailError}</span>
            </div>
          {:else if detail}
            <div class="hf-detail-head">
              <span class="hf-avatar hf-avatar-lg">
                <span class="hf-avatar-fallback" aria-hidden="true">{detail.author.charAt(0).toUpperCase()}</span>
                {#if selected.avatar_url}
                  <img
                    src={selected.avatar_url}
                    alt="{detail.author} logo"
                    onerror={e => (e.currentTarget as HTMLElement).style.setProperty('display', 'none')}
                  />
                {/if}
              </span>
              <div class="hf-detail-id">
                <span class="hf-detail-name">
                  <span class="hf-detail-name-text">{detail.id}</span>
                  {#if detail.author === 'meromorphic' || selected.author === 'meromorphic'}
                    <span class="hf-official">
                      <Icon name="check" size={10} strokeWidth={3.4} />
                    </span>
                  {/if}
                </span>
                <span class="hf-detail-meta">
                  <span class="hf-meta-item"><Icon name="download" size={12} strokeWidth={2.2} /> {fmtNum(detail.downloads)}</span>
                  <span class="hf-meta-item"><Icon name="heart" size={12} strokeWidth={2.2} /> {fmtNum(detail.likes)}</span>
                </span>
              </div>
              <button class="hf-open-btn" onclick={openOnHf}>
                <svg class="hf-open-icon" width="16" height="16" viewBox="0 0 24 24" fill="none" aria-hidden="true">
                  <circle cx="12" cy="11.5" r="8.4" stroke="currentColor" stroke-width="1.8" />
                  <path d="M7.6 10.2C8.1 9.1 9.5 9.1 10 10.2M14 10.2C14.5 9.1 15.9 9.1 16.4 10.2" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" />
                  <circle cx="7.1" cy="12.1" r="0.85" fill="currentColor" />
                  <circle cx="16.9" cy="12.1" r="0.85" fill="currentColor" />
                  <path d="M9.1 12.6Q12 13.3 14.9 12.6C14.7 15.1 13.5 16.2 12 16.2C10.5 16.2 9.3 15.1 9.1 12.6Z" fill="currentColor" />
                  <path d="M4.6 20.6C3.7 19.3 3.2 17.5 3.4 15.9C3.6 15 4.6 15.1 5 16.1L5.6 14.3C5.9 13.6 6.8 13.8 6.8 14.7L6.9 16.7L7.8 14.7C8.1 14 9 14.4 8.8 15.2L8.3 17.3L9.4 15.9C9.9 15.3 10.7 15.9 10.2 16.7L9.3 18.8C8.6 20.3 6.4 21.4 4.6 20.6Z" fill="#ffffff" stroke="currentColor" stroke-width="1.55" stroke-linejoin="round" stroke-linecap="round" />
                  <path d="M19.4 20.6C20.3 19.3 20.8 17.5 20.6 15.9C20.4 15 19.4 15.1 19 16.1L18.4 14.3C18.1 13.6 17.2 13.8 17.2 14.7L17.1 16.7L16.2 14.7C15.9 14 15 14.4 15.2 15.2L15.7 17.3L14.6 15.9C14.1 15.3 13.3 15.9 13.8 16.7L14.7 18.8C15.4 20.3 17.6 21.4 19.4 20.6Z" fill="#ffffff" stroke="currentColor" stroke-width="1.55" stroke-linejoin="round" stroke-linecap="round" />
                </svg>
                <span>Open on HF</span>
              </button>
            </div>

            <div class="hf-specs">
              <div class="hf-spec" style="animation-delay: 80ms">
                <span class="hf-spec-label">Model size</span>
                <span class="hf-spec-value">{detail.params_total ? fmtParams(detail.params_total) : '—'}</span>
              </div>
              <div class="hf-spec" style="animation-delay: 160ms">
                <span class="hf-spec-label">Architecture</span>
                <span class="hf-spec-value">{detail.architecture ?? '—'}</span>
              </div>
            </div>

            <div class="hf-download" class:menu-open={quantOpen}>
              <div class="hf-dl-row">
                <button
                  class="hf-quant-select"
                  onclick={() => (quantOpen = !quantOpen)}
                  disabled={!quants || quants.length === 0}
                  aria-label="Choose quant"
                >
                  {#if !quants}
                    <span class="hf-quant-placeholder">Loading quants...</span>
                  {:else if picked}
                    <span class="hf-quant-label">{picked.label}</span>
                    {#if fitOfBytes(picked.size)}
                      <span
                        class="hf-qfit"
                        onmouseenter={e => showQtip(e, fitOfBytes(picked.size)!)}
                        onmouseleave={hideQtip}
                        aria-hidden="true"
                      >
                        <span class="hf-qdot {fitOfBytes(picked.size)}"></span>
                      </span>
                    {/if}
                    <span class="hf-quant-size">&middot; {fmtBytes(picked.size)}</span>
                  {:else}
                    <span class="hf-quant-placeholder">No quants found</span>
                  {/if}
                  <span class="hf-quant-chevron" class:open={quantOpen}>
                    <Icon name="chevron" size={13} />
                  </span>
                </button>

                <div class="hf-dl-launch">
                  {#if launching}
                    <button class="hf-dl-btn hf-dl-launching" tabindex="-1">
                      <Icon name="download" size={14} strokeWidth={2.2} />
                      <span>Download</span>
                    </button>
                  {:else if activeForModel}
                    <button
                      class="hf-dl-btn hf-dl-progress"
                      onclick={e => {
                        e.stopPropagation();
                        downloadsOpen.set(true);
                      }}
                    >
                      <Icon name="download" size={14} strokeWidth={2.2} />
                      <span>{downloadPct}%</span>
                    </button>
                  {:else}
                    <button
                      class="hf-dl-btn"
                      bind:this={launchBtnEl}
                      onclick={e => {
                        // the sidebar closes the panel on any window click  - ”
                        // don't let this click bubble up and kill it instantly
                        e.stopPropagation();
                        startDl();
                      }}
                      disabled={!picked}
                    >
                      <Icon name="download" size={14} strokeWidth={2.2} />
                      <span>Download</span>
                    </button>
                  {/if}
                </div>
              </div>

              {#if quantOpen && quants && quants.length > 0}
                <PopoverTray
                  class="hf-quant-menu"
                  direction="down"
                  align="start"
                  role="listbox"
                >
                  {#each quants.filter(q => sortBy !== 'compat' || fitOfBytes(q.size) !== 'red') as q (q.label)}
                    <button
                      class="hf-quant-item"
                      class:picked={q.label === quantPickedLabel}
                      data-popover-item
                      onclick={() => {
                        quantPickedLabel = q.label;
                        quantOpen = false;
                      }}
                      role="option"
                      aria-selected={q.label === quantPickedLabel}
                    >
                      <span class="hf-quant-item-left">
                        <span class="hf-quant-item-label">{q.label}</span>
                        {#if fitOfBytes(q.size)}
                          <span
                            class="hf-qfit"
                            onmouseenter={e => showQtip(e, fitOfBytes(q.size)!)}
                            onmouseleave={hideQtip}
                            aria-hidden="true"
                          >
                            <span class="hf-qdot {fitOfBytes(q.size)}"></span>
                          </span>
                        {/if}
                      </span>
                      <span class="hf-quant-item-size">{fmtBytes(q.size)}</span>
                    </button>
                  {/each}
                </PopoverTray>
              {/if}
            </div>

            <div class="hf-readme">
              <div class="hf-readme-head">README</div>
              {#if !readmeRaw}
                <div class="hf-readme-loading">
                  <div class="typing-dots hf-dots">
                    <span></span><span></span><span></span>
                  </div>
                </div>
              {:else}
                <div class="hf-readme-body">
                  <Markdown source={revealedMd} streaming={!revealDone} />
                </div>
              {/if}
            </div>
          {/if}
          </div>
        </div>
      {/if}
    </div>
  </div>
</div>

{#if flight}
  <div class="hf-flight" bind:this={flightEl} style="left: {flight.x}px; top: {flight.y}px">
    <span class="hf-flight-orb">
      <Icon name="download" size={15} strokeWidth={2.2} />
    </span>
  </div>
{/if}

{#if qtip}
  <div
    class="hf-qtip"
    style="left: {qtip.x}px; top: {qtip.y}px"
    transition:fade={{ duration: 120 }}
  >
    {qtip.text}
  </div>
{/if}

<style>
  .hf-overlay {
    position: fixed;
    top: 0;
    right: 0;
    bottom: 0;
    left: var(--sidebar-cur-w, 50px);
    background: rgba(0, 0, 0, 0.44);
    backdrop-filter: blur(5px);
    -webkit-backdrop-filter: blur(5px);
    border-radius: var(--win-radius, 14px);
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 12px;
    z-index: 1000;
  }

  .hf-card {
    width: min(620px, calc(100% - 36px));
    max-width: 100%;
    height: min(580px, calc(100% - 40px));
    max-height: 100%;
    display: flex;
    flex-direction: column;
    border-radius: 32px;
    background: #111111;
    overflow: hidden;
    box-shadow: 0 32px 90px rgba(0, 0, 0, 0.85);
    transition: width 0.65s cubic-bezier(0.34, 1.45, 0.5, 1);
  }

  .hf-card.wide {
    width: min(920px, calc(100% - 36px));
  }

  .hf-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 18px 22px 0;
  }

  .hf-head-left {
    display: flex;
    align-items: center;
    gap: 14px;
  }

  .hf-title {
    font-size: 18px;
    font-weight: 800;
    letter-spacing: -0.3px;
  }

  .hf-seg {
    position: relative;
    display: flex;
    padding: 3px;
    border-radius: 999px;
    background: rgba(255, 255, 255, 0.07);
    isolation: isolate;
  }

  .hf-seg-knob {
    position: absolute;
    top: 3px;
    bottom: 3px;
    left: 3px;
    width: calc(50% - 3px);
    border-radius: 999px;
    background: #fff;
    box-shadow: 0 2px 10px rgba(255, 255, 255, 0.18);
    transition: transform 0.32s cubic-bezier(0.34, 1.3, 0.5, 1);
    z-index: 0;
  }

  .hf-seg.alt .hf-seg-knob {
    transform: translateX(100%);
  }

  .hf-seg-opt {
    position: relative;
    z-index: 1;
    flex: 1;
    min-width: 74px;
    padding: 5px 12px;
    border: none;
    background: none;
    border-radius: 999px;
    font-family: var(--font-sans);
    font-size: 11.5px;
    font-weight: 700;
    text-align: center;
    color: var(--text-faint);
    cursor: pointer;
    transition: color 0.25s ease;
    white-space: nowrap;
  }

  .hf-seg-opt.active {
    color: #000;
  }

  .hf-search {
    display: flex;
    align-items: center;
    gap: 10px;
    margin: 12px 22px 12px;
    padding: 10px 18px;
    border-radius: 999px;
    background: rgba(255, 255, 255, 0.06);
    color: var(--text-faint);
    transition: background var(--t-fast);
  }

  .hf-search:focus-within {
    background: rgba(255, 255, 255, 0.09);
  }

  .hf-search input {
    flex: 1;
    border: none;
    background: none;
    outline: none;
    color: var(--text);
    font-family: var(--font-sans);
    font-size: 13px;
  }

  .hf-search input::placeholder {
    color: var(--text-faint);
  }

  .hf-sort-wrap {
    position: relative;
    display: flex;
    flex-shrink: 0;
  }

  .hf-sort-btn {
    width: 30px;
    height: 30px;
    display: flex;
    align-items: center;
    justify-content: center;
    border: none;
    border-radius: 999px;
    background: rgba(255, 255, 255, 0.07);
    color: var(--text-dim);
    cursor: pointer;
    transition: background var(--t-fast), color var(--t-fast);
  }

  .hf-sort-btn:hover,
  .hf-sort-btn.active {
    background: rgba(255, 255, 255, 0.13);
    color: var(--text);
  }

  :global(.hf-sort-menu) {
    position: absolute;
    top: calc(100% + 8px);
    right: 0;
    min-width: 156px;
    z-index: 60;
  }

  .hf-sort-item {
    width: 100%;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    padding: 7px 10px;
    border: none;
    border-radius: 15px;
    background: none;
    color: var(--text-dim);
    font-family: var(--font-sans);
    font-size: 12px;
    text-align: left;
    cursor: pointer;
    white-space: nowrap;
  }

  .hf-sort-item:hover {
    color: var(--text);
  }

  .hf-sort-item.active {
    color: #fff;
    font-weight: 700;
  }

  .hf-sort-check {
    display: flex;
    color: #fff;
  }

  .hf-panels {
    flex: 1;
    min-height: 0;
    display: grid;

    grid-template-columns: 1fr 0fr;
    grid-template-rows: minmax(0, 1fr);
    gap: 14px;
    padding: 0 22px 20px;

    transition: grid-template-columns 0.65s cubic-bezier(0.34, 1.45, 0.5, 1);
  }

  .hf-card.wide .hf-panels {
    grid-template-columns: clamp(240px, 34%, 320px) minmax(0, 1fr);
  }

  .hf-list {
    min-width: 0;
    overflow-y: auto;
    overflow-x: hidden;
    padding: 4px 6px 10px 0;
    display: flex;
    flex-direction: column;
    gap: 4px;
    --scroll-fade-top: 0px;
    --scroll-fade-bot: 0px;
    -webkit-mask-image: linear-gradient(
      to bottom,
      transparent 0px,
      rgba(0, 0, 0, 0.35) calc(var(--scroll-fade-top) * 0.42),
      #000 var(--scroll-fade-top),
      #000 calc(100% - var(--scroll-fade-bot)),
      rgba(0, 0, 0, 0.35) calc(100% - var(--scroll-fade-bot) * 0.42),
      transparent 100%
    );
    mask-image: linear-gradient(
      to bottom,
      transparent 0px,
      rgba(0, 0, 0, 0.35) calc(var(--scroll-fade-top) * 0.42),
      #000 var(--scroll-fade-top),
      #000 calc(100% - var(--scroll-fade-bot)),
      rgba(0, 0, 0, 0.35) calc(100% - var(--scroll-fade-bot) * 0.42),
      transparent 100%
    );
    transition:
      --scroll-fade-top 240ms cubic-bezier(0.16, 1, 0.3, 1),
      --scroll-fade-bot 240ms cubic-bezier(0.16, 1, 0.3, 1);
  }

  .hf-list.fade-top {
    --scroll-fade-top: 26px;
  }

  .hf-list.fade-bot {
    --scroll-fade-bot: 32px;
  }

  .hf-list::-webkit-scrollbar,
  .hf-detail::-webkit-scrollbar {
    width: 4px;
  }

  .hf-list::-webkit-scrollbar-track,
  .hf-detail::-webkit-scrollbar-track {
    background: transparent;
  }

  .hf-list::-webkit-scrollbar-thumb,
  .hf-detail::-webkit-scrollbar-thumb {
    background: rgba(255, 255, 255, 0.08);
    border-radius: 4px;
    transition: background 0.2s ease;
  }

  .hf-list:hover::-webkit-scrollbar-thumb,
  .hf-detail:hover::-webkit-scrollbar-thumb {
    background: rgba(255, 255, 255, 0.18);
  }

  .hf-list::-webkit-scrollbar-thumb:hover,
  .hf-detail::-webkit-scrollbar-thumb:hover {
    background: rgba(255, 255, 255, 0.35);
  }

  .hf-loader {
    flex: 1;
    min-height: 180px;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 14px;
  }

  .hf-dots span {
    width: 7px;
    height: 7px;
  }

  .hf-loader-text {
    font-size: 12px;
    color: var(--text-faint);
    font-family: var(--font-mono);
  }

  .hf-state {
    flex: 1;
    min-height: 140px;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 10px;
    color: var(--text-dim);
    font-size: 12.5px;
    text-align: center;
    padding: 0 24px;
  }

  .hf-retry {
    padding: 6px 16px;
    font-size: 12px;
  }

  .hf-row {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 10px 10px;
    border: none;
    border-radius: 16px;
    background: none;
    color: inherit;
    text-align: left;
    cursor: pointer;
    transition: background var(--t-fast);
    animation: settings-card-in 0.45s var(--ease) both;
    flex-shrink: 0;
  }

  .hf-row:hover {
    background: rgba(255, 255, 255, 0.05);
  }

  .hf-row.active {
    background: rgba(255, 255, 255, 0.09);
  }

  .hf-avatar {
    position: relative;
    width: 36px;
    height: 36px;
    min-width: 36px;
    display: flex;
    align-items: center;
    justify-content: center;
    border-radius: 12px;
    background: rgba(255, 255, 255, 0.08);
    color: #fff;
    font-family: var(--font-mono);
    font-size: 15px;
    font-weight: 700;
    overflow: hidden;
  }

  .hf-avatar img {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    object-fit: cover;
    z-index: 1;
  }

  .hf-avatar-fallback {
    position: absolute;
    inset: 0;
    display: flex;
    align-items: center;
    justify-content: center;
    z-index: 0;
  }

  .hf-row-info {
    display: flex;
    flex-direction: column;
    gap: 1px;
    min-width: 0;
  }

  .hf-row-name {
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: 13.5px;
    font-weight: 600;
    color: var(--text);
    min-width: 0;
  }

  .hf-row-name-text {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .hf-official {
    width: 14px;
    height: 14px;
    min-width: 14px;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    border-radius: 50%;
    background: #fff;
    color: #000;
    box-shadow: 0 0 8px rgba(255, 255, 255, 0.25);
    flex-shrink: 0;
  }

  .hf-row-meta {
    display: flex;
    align-items: center;
    gap: 10px;
    font-size: 11px;
    color: var(--text-faint);
    font-family: var(--font-mono);
    white-space: nowrap;
    overflow: hidden;
  }

  .hf-meta-item {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    flex-shrink: 0;
  }

  .hf-meta-item :global(svg) {
    color: var(--text-faint);
    flex-shrink: 0;
  }

  .hf-download {
    position: relative;
    display: flex;
    flex-direction: column;
    gap: 0;
    animation: jelly-in 0.6s var(--ease) 200ms both;
  }

  .hf-download.menu-open {
    z-index: 5;
  }

  .hf-dl-row {
    display: flex;
    align-items: center;
    gap: 10px;
  }

  .hf-quant-select {
    flex: 1;
    min-width: 0;
    display: flex;
    align-items: center;
    gap: 7px;
    padding: 9px 15px;
    border: none;
    border-radius: 999px;
    background: rgba(255, 255, 255, 0.06);
    color: var(--text);
    font-family: var(--font-sans);
    font-size: 12.5px;
    cursor: pointer;
    transition: background var(--t-fast);
  }

  .hf-quant-select:hover:not(:disabled) {
    background: rgba(255, 255, 255, 0.09);
  }

  .hf-quant-select:disabled {
    cursor: default;
    opacity: 0.6;
  }

  .hf-quant-label {
    font-weight: 700;
    color: #fff;
  }

  .hf-quant-size {
    color: var(--text-faint);
    font-family: var(--font-mono);
    font-size: 11.5px;
  }

  .hf-quant-placeholder {
    color: var(--text-faint);
    flex: 1;
  }

  .hf-quant-chevron {
    margin-left: auto;
    display: flex;
    color: var(--text-faint);
    transition: transform 0.3s var(--ease);
  }

  .hf-quant-chevron.open {
    transform: rotate(180deg);
  }

  .hf-dl-launch {
    flex-shrink: 0;
    display: flex;
  }

  .hf-dl-btn {
    display: inline-flex;
    align-items: center;
    gap: 7px;
    padding: 10px 18px;
    border: none;
    border-radius: 999px;
    background: #fff;
    color: #000;
    font-family: var(--font-sans);
    font-size: 12.5px;
    font-weight: 800;
    cursor: pointer;
    white-space: nowrap;
    transition: box-shadow var(--t-fast), transform var(--t-fast);
  }

  .hf-dl-btn:hover:not(:disabled) {
    box-shadow: 0 0 22px rgba(255, 255, 255, 0.3);
    transform: translateY(-1px);
  }

  .hf-dl-btn:disabled {
    opacity: 0.4;
    cursor: default;
  }

  .hf-dl-launching {
    animation: dl-launch 0.5s cubic-bezier(0.55, 0, 0.85, 0.36) both;
    pointer-events: none;
  }

  @keyframes dl-launch {
    0% { transform: scale(1); opacity: 1; }
    28% { transform: scale(1.09); opacity: 1; }
    62% { transform: scale(0.72); opacity: 0.95; }
    100% { transform: scale(0.06); opacity: 0; }
  }

  .hf-dl-progress {
    animation: jelly-in 0.55s cubic-bezier(0.34, 1.45, 0.5, 1) both;
    min-width: 118px;
    justify-content: center;
  }

  :global(.hf-quant-menu) {
    position: absolute;
    top: calc(100% + 7px);
    left: 0;
    right: 0;
    z-index: 30;
  }

  :global(.hf-quant-menu .bluma-tray-content) {
    max-height: 176px;
    overflow-y: auto;
  }

  :global(.hf-quant-menu .bluma-tray-content::-webkit-scrollbar) {
    width: 4px;
  }

  :global(.hf-quant-menu .bluma-tray-content::-webkit-scrollbar-track) {
    background: transparent;
  }

  :global(.hf-quant-menu .bluma-tray-content::-webkit-scrollbar-thumb) {
    background: rgba(255, 255, 255, 0.14);
    border-radius: 4px;
  }

  .hf-quant-item {
    width: 100%;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    padding: 6px 12px;
    border: none;
    border-radius: 15px;
    background: none;
    color: var(--text);
    font-family: var(--font-sans);
    font-size: 12px;
    text-align: left;
    cursor: pointer;
  }

  .hf-quant-item.picked {
    background: rgba(255, 255, 255, 0.075);
  }

  .hf-quant-item-label {
    font-weight: 700;
    color: #fff;
  }

  .hf-quant-item-left {
    display: flex;
    align-items: center;
    gap: 7px;
    min-width: 0;
  }

  .hf-qfit {
    position: relative;
    display: inline-flex;
    align-items: center;
    padding: 4px;
    margin: -4px;
    cursor: default;
  }

  .hf-qdot {
    width: 8px;
    height: 8px;
    border-radius: 50%;
    flex-shrink: 0;
  }

  .hf-qdot.green {
    background: #4ade80;
    box-shadow: 0 0 7px rgba(74, 222, 128, 0.55);
  }

  .hf-qdot.yellow {
    background: #fbbf24;
    box-shadow: 0 0 7px rgba(251, 191, 36, 0.5);
  }

  .hf-qdot.red {
    background: #f87171;
    box-shadow: 0 0 7px rgba(248, 113, 113, 0.5);
  }

  .hf-quant-item-size {
    color: var(--text-faint);
    font-family: var(--font-mono);
    font-size: 11.5px;
  }

  .hf-flight {
    position: fixed;
    z-index: 2000;
    pointer-events: none;
    will-change: transform;
  }

  .hf-qtip {
    position: fixed;
    transform: translate(-50%, calc(-100% - 9px));
    max-width: 230px;
    width: max-content;
    padding: 9px 13px;
    border-radius: 18px;
    background: rgba(24, 24, 24, 0.98);
    backdrop-filter: blur(24px);
    -webkit-backdrop-filter: blur(24px);
    border: none;
    outline: none;
    box-shadow: 0 16px 40px rgba(0, 0, 0, 0.85);
    font-family: var(--font-sans);
    font-size: 11px;
    line-height: 1.5;
    color: var(--text-dim);
    text-align: left;
    pointer-events: none;
    z-index: 3000;
  }

  .hf-flight-orb {
    width: 34px;
    height: 34px;
    display: flex;
    align-items: center;
    justify-content: center;
    border-radius: 50%;
    background: #fff;
    color: #000;
    box-shadow: 0 0 26px rgba(255, 255, 255, 0.55);
  }

  .hf-detail-shell {
    flex: 1;
    min-width: 0;
    min-height: 0;
    display: flex;
    flex-direction: column;
    border-radius: 22px;
    background: rgba(255, 255, 255, 0.04);
    overflow: hidden;
  }

  .hf-detail {
    flex: 1;
    min-width: 0;
    min-height: 0;
    overflow-y: auto;
    overflow-x: hidden;
    display: flex;
    flex-direction: column;
    gap: 12px;
    padding: 16px 14px 16px 18px;
    --scroll-fade-top: 0px;
    --scroll-fade-bot: 0px;
    -webkit-mask-image: linear-gradient(
      to bottom,
      transparent 0px,
      rgba(0, 0, 0, 0.35) calc(var(--scroll-fade-top) * 0.42),
      #000 var(--scroll-fade-top),
      #000 calc(100% - var(--scroll-fade-bot)),
      rgba(0, 0, 0, 0.35) calc(100% - var(--scroll-fade-bot) * 0.42),
      transparent 100%
    );
    mask-image: linear-gradient(
      to bottom,
      transparent 0px,
      rgba(0, 0, 0, 0.35) calc(var(--scroll-fade-top) * 0.42),
      #000 var(--scroll-fade-top),
      #000 calc(100% - var(--scroll-fade-bot)),
      rgba(0, 0, 0, 0.35) calc(100% - var(--scroll-fade-bot) * 0.42),
      transparent 100%
    );
    transition:
      --scroll-fade-top 240ms cubic-bezier(0.16, 1, 0.3, 1),
      --scroll-fade-bot 240ms cubic-bezier(0.16, 1, 0.3, 1);
  }

  .hf-detail.fade-top {
    --scroll-fade-top: 26px;
  }

  .hf-detail.fade-bot {
    --scroll-fade-bot: 32px;
  }

  @keyframes jelly-in {
    0% { opacity: 0; transform: translateY(12px) scale(0.94); }
    55% { opacity: 1; transform: translateY(-3px) scale(1.03); }
    78% { transform: translateY(1px) scale(0.995); }
    100% { opacity: 1; transform: translateY(0) scale(1); }
  }

  .hf-detail-head {
    display: flex;
    align-items: center;
    gap: 14px;
    animation: jelly-in 0.6s var(--ease) both;
  }

  .hf-avatar-lg {
    width: 48px;
    height: 48px;
    min-width: 48px;
    border-radius: 16px;
    font-size: 19px;
  }

  .hf-detail-id {
    display: flex;
    flex-direction: column;
    gap: 3px;
    min-width: 0;
  }

  .hf-detail-name {
    display: flex;
    align-items: center;
    gap: 7px;
    font-size: 16px;
    font-weight: 800;
    color: #fff;
    letter-spacing: -0.2px;
    min-width: 0;
  }

  .hf-detail-name-text {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .hf-open-btn {
    margin-left: auto;
    display: inline-flex;
    align-items: center;
    gap: 7px;
    padding: 8px 15px;
    border: none;
    border-radius: 999px;
    background: #fff;
    color: #000;
    font-family: var(--font-sans);
    font-size: 12px;
    font-weight: 700;
    cursor: pointer;
    flex-shrink: 0;
    transition: all var(--t-fast);
  }

  .hf-open-btn:hover {
    box-shadow: 0 0 20px rgba(255, 255, 255, 0.25);
    transform: translateY(-1px);
  }

  .hf-open-btn:active {
    transform: translateY(0);
  }

  .hf-open-icon {
    flex-shrink: 0;
    transition: transform 0.2s cubic-bezier(0.34, 1.45, 0.5, 1);
  }

  .hf-open-btn:hover .hf-open-icon {
    transform: scale(1.1);
  }

  .hf-detail-meta {
    display: flex;
    align-items: center;
    gap: 14px;
    font-size: 12px;
    color: var(--text-faint);
    font-family: var(--font-mono);
  }

  .hf-specs {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 10px;
  }

  .hf-spec {
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding: 12px 14px;
    border-radius: 18px;
    background: rgba(255, 255, 255, 0.05);
    min-width: 0;
    animation: jelly-in 0.6s var(--ease) both;
  }

  .hf-spec-label {
    font-size: 12.5px;
    font-weight: 700;
    color: #fff;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .hf-spec-value {
    font-size: 11.5px;
    color: var(--text-faint);
    font-family: var(--font-mono);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .hf-readme {
    display: flex;
    flex-direction: column;
    gap: 10px;
    padding: 16px 18px;
    border-radius: 22px;
    background: rgba(255, 255, 255, 0.04);
    animation: jelly-in 0.6s var(--ease) 120ms both;
    flex: 1;

  }

  .hf-readme-head {
    font-size: 14px;
    font-weight: 800;
    color: #fff;
  }

  .hf-readme-loading {
    display: flex;
    align-items: center;
    justify-content: center;
    flex: 1;
    min-height: 140px;
  }

  .hf-readme-body {
    min-width: 0;
    font-size: 12.5px;
    line-height: 1.55;
    color: var(--text-dim);
  }

  .hf-readme-body :global(h1),
  .hf-readme-body :global(h2),
  .hf-readme-body :global(h3),
  .hf-readme-body :global(h4) {
    color: var(--text);
    letter-spacing: -0.2px;
    margin: 14px 0 6px;
  }

  .hf-readme-body :global(h1) { font-size: 17px; }
  .hf-readme-body :global(h2) { font-size: 15px; }
  .hf-readme-body :global(h3) { font-size: 13.5px; }

  .hf-readme-body :global(p) {
    margin: 6px 0;
  }

  .hf-readme-body :global(a) {
    color: var(--text);
    text-decoration: underline;
    text-underline-offset: 2px;
  }

  .hf-readme-body :global(ul),
  .hf-readme-body :global(ol) {
    padding-left: 20px;
    margin: 6px 0;
  }

  .hf-readme-body :global(img) {
    max-width: 100%;
    max-height: 150px;
    object-fit: contain;
    border-radius: 12px;
    margin: 8px 0;
  }

  .hf-readme-body :global(code) {
    font-family: var(--font-mono);
    font-size: 11.5px;
    background: rgba(255, 255, 255, 0.07);
    padding: 2px 6px;
    border-radius: 6px;
  }

  .hf-readme-body :global(pre) {
    background: #0a0a0a;
    border: 1px solid var(--line);
    border-radius: 12px;
    padding: 12px;
    overflow-x: auto;
    margin: 8px 0;
  }

  .hf-readme-body :global(pre code) {
    background: none;
    padding: 0;
  }

  .hf-readme-body :global(table) {
    border-collapse: collapse;
    margin: 8px 0;
    font-size: 11.5px;
    width: 100%;
  }

  .hf-readme-body :global(th),
  .hf-readme-body :global(td) {
    border: 1px solid var(--line);
    padding: 5px 9px;
    text-align: left;
  }

  .hf-readme-body :global(blockquote) {
    margin: 10px 0;
    padding: 10px 14px;
    border-left: 3px solid rgba(255, 255, 255, 0.35);
    border-radius: 6px;
    background: rgba(255, 255, 255, 0.05);
    color: var(--text-dim);
  }

  .hf-readme-body :global(blockquote p:first-child) {
    margin-top: 0;
  }

  .hf-readme-body :global(blockquote p:last-child) {
    margin-bottom: 0;
  }

  .hf-readme-body :global(hr) {
    border: none;
    border-top: 1px solid var(--line);
    margin: 12px 0;
  }
</style>
