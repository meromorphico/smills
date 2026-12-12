<script lang="ts">
  import { onMount, tick } from 'svelte';
  import { invoke, Channel } from '@tauri-apps/api/core';
  import { openUrl } from '@tauri-apps/plugin-opener';
  import { openrouterStore } from '../../stores/openrouterStore.svelte';
  import { groqStore } from '../../stores/groqStore.svelte';
  import { geminiStore } from '../../stores/geminiStore.svelte';
  import { selectCloudModel } from '../../stores/config';
  import { portal, blurFade } from '../../utils/cloudUi';
  import PopoverTray from '../PopoverTray.svelte';
  import type {
    OpenRouterAuthStatus,
    OpenRouterModel
  } from '../../types/openrouter';
  import type { GroqAuthStatus } from '../../types/groq';
  import type { GeminiAuthStatus } from '../../types/gemini';

  type CloudScreen =
    | 'providers'
    | 'auth'
    | 'manual_key'
    | 'catalog'
    | 'groq_key'
    | 'groq_catalog'
    | 'gemini_key'
    | 'gemini_catalog';
  type FilterMode = 'all' | 'free' | 'provider';

  interface Props {
    selectedCloudModelId?: string | null;
    isGlass?: boolean;
    onSelectModel: (model: { id: string }) => void;
  }

  let { selectedCloudModelId = null, isGlass = false, onSelectModel }: Props = $props();

  let screen = $state<CloudScreen>(
    selectedCloudModelId?.startsWith('groq:') && groqStore.connected
      ? 'groq_catalog'
      : selectedCloudModelId?.startsWith('gemini:') && geminiStore.connected
        ? 'gemini_catalog'
        : openrouterStore.connected
          ? 'catalog'
          : 'providers'
  );
  let screenBlurring = $state(false);
  let screenTimer: ReturnType<typeof setTimeout> | null = null;

  function goToScreen(next: CloudScreen) {
    if (screen === next) return;
    screenBlurring = true;
    if (screenTimer) clearTimeout(screenTimer);
    screenTimer = setTimeout(() => {
      screen = next;
      requestAnimationFrame(() => {
        screenBlurring = false;
        if (next === 'catalog' || next === 'groq_catalog' || next === 'gemini_catalog') {
          tick().then(() => checkScrollFades());
        }
      });
    }, 145);
  }

  let oauthPending = $state(false);
  let manualKeyInput = $state('');
  let showKeyChars = $state(false);
  let authBusy = $state(false);
  let authError = $state<string | null>(null);

  let showInstruction = $state(false);
  let instructionPinned = $state(false);
  let instrCloseTimer: ReturnType<typeof setTimeout> | null = null;
  let instrPos = $state({ top: 0, left: 0, width: 320, minHeight: 280 });

  function updateInstructionBounds() {
    const card = popoverRootEl?.closest('.ms-panel') ?? popoverRootEl;
    if (!card) return;
    const r = card.getBoundingClientRect();
    const gap = 10;
    const fitsRight = r.right + gap + r.width + 12 <= window.innerWidth;
    instrPos = {
      top: r.top,
      left: fitsRight ? r.right + gap : Math.max(12, r.left - r.width - gap),
      width: r.width,
      minHeight: r.height
    };
  }

  function openInstruction() {
    if (instrCloseTimer) clearTimeout(instrCloseTimer);
    updateInstructionBounds();
    showInstruction = true;
  }
  function scheduleCloseInstruction() {
    if (instructionPinned) return;
    if (instrCloseTimer) clearTimeout(instrCloseTimer);
    instrCloseTimer = setTimeout(() => {
      showInstruction = false;
    }, 260);
  }

  let filterMenuOpen = $state(false);
  let providersSubOpen = $state(false);
  let providerSearch = $state('');
  let filterCascadeTimer: ReturnType<typeof setTimeout> | null = null;
  let filterBtnEl = $state<HTMLButtonElement | null>(null);
  let filterBtnRect = $state({ top: 0, bottom: 0, right: 0, left: 0 });

  let providersTriggerEl = $state<HTMLElement | null>(null);
  let filterMenuEl = $state<HTMLElement | null>(null);
  let providersCascadePos = $state({ top: 0, left: 0 });

  function updateFilterMenuBounds() {
    if (!filterBtnEl) return;
    const r = filterBtnEl.getBoundingClientRect();
    filterBtnRect = { top: r.top, bottom: r.bottom, right: r.right, left: r.left };
  }

  function openProvidersCascade() {
    if (filterCascadeTimer) clearTimeout(filterCascadeTimer);
    if (providersTriggerEl && filterMenuEl) {
      const pRect = providersTriggerEl.getBoundingClientRect();
      const menuRect = filterMenuEl.getBoundingClientRect();
      const fitsRight = menuRect.right + 8 + 216 <= window.innerWidth;
      providersCascadePos = {
        top: Math.max(12, Math.min(pRect.top - 8, window.innerHeight - 280)),
        left: fitsRight ? menuRect.right + 8 : menuRect.left - 216 - 8
      };
    }
    providersSubOpen = true;
  }
  function scheduleCloseProvidersCascade() {
    if (filterCascadeTimer) clearTimeout(filterCascadeTimer);
    filterCascadeTimer = setTimeout(() => {
      providersSubOpen = false;
    }, 180);
  }

  let listBlurring = $state(false);
  let listFilterTimer: ReturnType<typeof setTimeout> | null = null;

  function applyFilterWithBlur(nextMode: FilterMode, nextAuthor: string | null = null) {
    if (openrouterStore.filterMode === nextMode && openrouterStore.selectedAuthor === nextAuthor) {
      filterMenuOpen = false;
      providersSubOpen = false;
      return;
    }
    hoveredModel = null;
    filterMenuOpen = false;
    providersSubOpen = false;
    listBlurring = true;

    if (listFilterTimer) clearTimeout(listFilterTimer);
    listFilterTimer = setTimeout(() => {
      openrouterStore.filterMode = nextMode;
      openrouterStore.selectedAuthor = nextAuthor;
      tick().then(() => {
        if (listEl) listEl.scrollTop = 0;
        checkScrollFades();
        requestAnimationFrame(() => {
          listBlurring = false;
        });
      });
    }, 135);
  }

  let listEl = $state<HTMLDivElement | null>(null);
  let canScrollTop = $state(false);
  let canScrollBottom = $state(false);

  function checkScrollFades() {
    if (!listEl) return;
    const { scrollTop, scrollHeight, clientHeight } = listEl;
    canScrollTop = scrollTop > 3;
    canScrollBottom = scrollHeight - scrollTop - clientHeight > 3;
  }

  $effect(() => {
    if (!listEl) return;
    const ro = new ResizeObserver(() => checkScrollFades());
    ro.observe(listEl);
    checkScrollFades();
    return () => ro.disconnect();
  });

  let hoveredModel = $state<OpenRouterModel | null>(null);
  let cardAnchorTop = $state(0);
  let cardAnchorLeft = $state(0);
  let cardWidth = 276;
  let hoverLeaveTimer: ReturnType<typeof setTimeout> | null = null;
  let popoverRootEl = $state<HTMLDivElement | null>(null);

  function computeHoverPosition(rowEl: HTMLElement) {
    const parentPanel = popoverRootEl?.closest('.ms-panel') ?? popoverRootEl;
    const rootRect = parentPanel?.getBoundingClientRect();
    const rowRect = rowEl.getBoundingClientRect();
    const rightEdge = (rootRect ? rootRect.right : rowRect.right) + 10;
    const vw = window.innerWidth;
    const vh = window.innerHeight;

    const fitsRight = rightEdge + cardWidth + 12 <= vw;
    cardAnchorLeft = fitsRight
      ? rightEdge
      : Math.max(12, (rootRect ? rootRect.left : rowRect.left) - cardWidth - 10);

    const approxCardHeight = 290;
    cardAnchorTop = Math.max(12, Math.min(rowRect.top - 12, vh - approxCardHeight - 12));
  }

  function onRowMouseEnter(model: OpenRouterModel, e: MouseEvent) {
    if (hoverLeaveTimer) clearTimeout(hoverLeaveTimer);
    hoveredModel = model;
    const el = e.currentTarget as HTMLElement;
    computeHoverPosition(el);
  }

  function onHoverZoneEnter() {
    if (hoverLeaveTimer) clearTimeout(hoverLeaveTimer);
  }

  function onHoverZoneLeave() {
    if (hoverLeaveTimer) clearTimeout(hoverLeaveTimer);
    hoverLeaveTimer = setTimeout(() => {
      hoveredModel = null;
    }, 150);
  }

  function onDocClickCloud(e: MouseEvent) {
    if (!filterMenuOpen) return;
    const target = e.target as HTMLElement | null;
    if (!target) return;
    if (
      target.closest('.filter-menu') ||
      target.closest('.providers-cascade') ||
      target.closest('.filter-circle-btn')
    ) {
      return;
    }
    filterMenuOpen = false;
    providersSubOpen = false;
  }

  $effect(() => {
    document.addEventListener('click', onDocClickCloud);
    return () => document.removeEventListener('click', onDocClickCloud);
  });

  const authorCounts = $derived.by(() => {
    const counts = new Map<string, number>();
    for (const m of openrouterStore.models) {
      counts.set(m.author, (counts.get(m.author) ?? 0) + 1);
    }
    return Array.from(counts.entries())
      .map(([author, count]) => ({ author, count }))
      .sort((a, b) => b.count - a.count || a.author.localeCompare(b.author));
  });

  const filteredAuthors = $derived.by(() => {
    const q = providerSearch.trim().toLowerCase();
    if (!q) return authorCounts;
    return authorCounts.filter((a) => a.author.includes(q));
  });

  const filteredModels = $derived.by(() => {
    const q = openrouterStore.searchQuery.trim().toLowerCase();
    return openrouterStore.models.filter((m) => {
      if (openrouterStore.filterMode === 'free' && !m.is_free) return false;
      if (
        openrouterStore.filterMode === 'provider' &&
        openrouterStore.selectedAuthor &&
        m.author !== openrouterStore.selectedAuthor
      ) {
        return false;
      }
      if (!q) return true;
      return (
        m.display_name.toLowerCase().includes(q) ||
        m.id.toLowerCase().includes(q) ||
        m.author.includes(q)
      );
    });
  });

  const groqFilteredModels = $derived.by(() => {
    const q = groqStore.searchQuery.trim().toLowerCase();
    if (!q) return groqStore.models;
    return groqStore.models.filter(
      (m) =>
        m.display_name.toLowerCase().includes(q) ||
        m.id.toLowerCase().includes(q) ||
        m.author.toLowerCase().includes(q)
    );
  });

  const geminiFilteredModels = $derived.by(() => {
    const q = geminiStore.searchQuery.trim().toLowerCase();
    if (!q) return geminiStore.models;
    return geminiStore.models.filter(
      (m) =>
        m.display_name.toLowerCase().includes(q) ||
        m.id.toLowerCase().includes(q) ||
        m.author.toLowerCase().includes(q)
    );
  });

  function truncateDesc(desc: string, max = 140): { text: string; truncated: boolean } {
    if (!desc) return { text: 'No description provided.', truncated: false };
    if (desc.length <= max) return { text: desc, truncated: false };
    return { text: desc.slice(0, max).trimEnd() + '...', truncated: true };
  }

  async function startOAuth() {
    authError = null;
    oauthPending = true;
    try {
      const onAuthUrl = new Channel<string>();
      onAuthUrl.onmessage = (url) => {
        openUrl(url).catch(() => {});
      };
      const status = await invoke<OpenRouterAuthStatus>('openrouter_start_oauth_pkce', {
        onAuthUrl
      });
      openrouterStore.setConnected(status);
      oauthPending = false;
      goToScreen('catalog');
      await openrouterStore.loadModels(false);
    } catch (e) {
      oauthPending = false;
      authError = String(e);
    }
  }

  async function cancelOAuth() {
    oauthPending = false;
    await invoke('openrouter_cancel_oauth').catch(() => {});
  }

  async function submitManualKey(e: Event) {
    e.preventDefault();
    authError = null;
    authBusy = true;
    try {
      const status = await invoke<OpenRouterAuthStatus>('openrouter_connect_with_api_key', {
        apiKey: manualKeyInput
      });
      openrouterStore.setConnected(status);
      manualKeyInput = '';
      showInstruction = false;
      instructionPinned = false;
      goToScreen('catalog');
      await openrouterStore.loadModels(false);
    } catch (err) {
      authError = String(err);
    } finally {
      authBusy = false;
    }
  }

  async function disconnectAccount() {
    await openrouterStore.disconnect();
    if (
      selectedCloudModelId &&
      !selectedCloudModelId.startsWith('groq:') &&
      !selectedCloudModelId.startsWith('gemini:')
    ) {
      selectCloudModel(null);
    }
    hoveredModel = null;
    goToScreen('providers');
  }

  async function submitGroqKey(e: Event) {
    e.preventDefault();
    authError = null;
    authBusy = true;
    try {
      const status = await invoke<GroqAuthStatus>('groq_connect_with_api_key', {
        apiKey: manualKeyInput
      });
      groqStore.setConnected(status);
      manualKeyInput = '';
      goToScreen('groq_catalog');
      await groqStore.loadModels(false);
    } catch (err) {
      authError = String(err);
    } finally {
      authBusy = false;
    }
  }

  async function disconnectGroq() {
    await groqStore.disconnect();
    if (selectedCloudModelId?.startsWith('groq:')) {
      selectCloudModel(null);
    }
    goToScreen('providers');
  }

  async function submitGeminiKey(e: Event) {
    e.preventDefault();
    authError = null;
    authBusy = true;
    try {
      const status = await invoke<GeminiAuthStatus>('gemini_connect_with_api_key', {
        apiKey: manualKeyInput
      });
      geminiStore.setConnected(status);
      manualKeyInput = '';
      goToScreen('gemini_catalog');
      await geminiStore.loadModels(false);
    } catch (err) {
      authError = String(err);
    } finally {
      authBusy = false;
    }
  }

  async function disconnectGemini() {
    await geminiStore.disconnect();
    if (selectedCloudModelId?.startsWith('gemini:')) {
      selectCloudModel(null);
    }
    goToScreen('providers');
  }

  function handleBack() {
    authError = null;
    hoveredModel = null;
    if (screen === 'manual_key') {
      showInstruction = false;
      instructionPinned = false;
      goToScreen('auth');
    } else if (
      screen === 'auth' ||
      screen === 'catalog' ||
      screen === 'groq_key' ||
      screen === 'groq_catalog' ||
      screen === 'gemini_key' ||
      screen === 'gemini_catalog'
    ) {
      goToScreen('providers');
    }
  }

  onMount(() => {
    Promise.all([
      openrouterStore.ensureInitialized(),
      groqStore.ensureInitialized(),
      geminiStore.ensureInitialized()
    ]).then(() => {
      if (selectedCloudModelId?.startsWith('groq:') && groqStore.connected) {
        screen = 'groq_catalog';
      } else if (selectedCloudModelId?.startsWith('gemini:') && geminiStore.connected) {
        screen = 'gemini_catalog';
      } else if (openrouterStore.connected && screen === 'providers') {
        screen = 'catalog';
      }
    });

    return () => {
      if (screenTimer) clearTimeout(screenTimer);
      if (instrCloseTimer) clearTimeout(instrCloseTimer);
      if (filterCascadeTimer) clearTimeout(filterCascadeTimer);
      if (listFilterTimer) clearTimeout(listFilterTimer);
      if (hoverLeaveTimer) clearTimeout(hoverLeaveTimer);
    };
  });
</script>

<div class="cloud-root" data-openrouter-ui="true" class:glass={isGlass} bind:this={popoverRootEl}>
  <div class="cloud-stage" class:is-blurring={screenBlurring}>
    {#if screen === 'providers'}

      <div class="providers-list">
        <button
          type="button"
          class="provider-card"
          onclick={() => goToScreen(openrouterStore.connected ? 'catalog' : 'auth')}
        >
          <span class="provider-logo" aria-hidden="true">
            <svg viewBox="0 0 24 24" fill="currentColor" fill-rule="evenodd">
              <path
                d="M18.654 3.87a5.087 5.087 0 110 10.174L23.7 19.09c.64.641.187 1.737-.72 1.737H8.48a8.479 8.479 0 010-16.958h10.175zM8.479 7.26a5.087 5.087 0 100 10.176 5.087 5.087 0 000-10.175z"
              />
            </svg>
          </span>
          <span class="provider-meta">
            <span class="provider-name">OpenRouter</span>
            <span class="provider-sub">
              {openrouterStore.connected ? 'Connected • Browse models' : '400+ cloud & free models'}
            </span>
          </span>
          <span class="provider-chevron" aria-hidden="true">
            <svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.6">
              <path d="M6 3.5 10.5 8 6 12.5" stroke-linecap="round" stroke-linejoin="round" />
            </svg>
          </span>
        </button>

        <button
          type="button"
          class="provider-card"
          onclick={() => {
            authError = null;
            manualKeyInput = '';
            goToScreen(groqStore.connected ? 'groq_catalog' : 'groq_key');
          }}
        >
          <span class="provider-logo" aria-hidden="true">
            <svg viewBox="0 0 24 24" fill="currentColor" fill-rule="evenodd" aria-hidden="true">
              <path
                d="M12.036 2c-3.853-.035-7 3-7.036 6.781-.035 3.782 3.055 6.872 6.908 6.907h2.42v-2.566h-2.292c-2.407.028-4.38-1.866-4.408-4.23-.029-2.362 1.901-4.298 4.308-4.326h.1c2.407 0 4.358 1.915 4.365 4.278v6.305c0 2.342-1.944 4.25-4.323 4.279a4.375 4.375 0 01-3.033-1.252l-1.851 1.818A7 7 0 0012.029 22h.092c3.803-.056 6.858-3.083 6.879-6.816v-6.5C18.907 4.963 15.817 2 12.036 2z"
              />
            </svg>
          </span>
          <span class="provider-meta">
            <span class="provider-name">Groq</span>
            <span class="provider-sub">
              {groqStore.connected ? 'Connected • Browse models' : 'Ultra-fast inference • API key'}
            </span>
          </span>
          <span class="provider-chevron" aria-hidden="true">
            <svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.6">
              <path d="M6 3.5 10.5 8 6 12.5" stroke-linecap="round" stroke-linejoin="round" />
            </svg>
          </span>
        </button>

        <button
          type="button"
          class="provider-card"
          onclick={() => {
            authError = null;
            manualKeyInput = '';
            goToScreen(geminiStore.connected ? 'gemini_catalog' : 'gemini_key');
          }}
        >
          <span class="provider-logo" aria-hidden="true">
            <svg viewBox="0 0 24 24" fill="currentColor" aria-hidden="true">
              <path d="M12 2C12 7.523 7.523 12 2 12c5.523 0 10 4.477 10 10 0-5.523 4.477-10 10-10-5.523 0-10-4.477-10-10Z" />
            </svg>
          </span>
          <span class="provider-meta">
            <span class="provider-name">Gemini</span>
            <span class="provider-sub">
              {geminiStore.connected ? 'Connected • Browse models' : 'AI Studio • API key'}
            </span>
          </span>
          <span class="provider-chevron" aria-hidden="true">
            <svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.6">
              <path d="M6 3.5 10.5 8 6 12.5" stroke-linecap="round" stroke-linejoin="round" />
            </svg>
          </span>
        </button>
      </div>
    {:else if screen === 'gemini_key'}

      <div class="subscreen">
        <div class="subscreen-top">
          <button type="button" class="back-btn" onclick={handleBack} aria-label="Back">
            <svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.7">
              <path d="M10 3.5 5.5 8 10 12.5" stroke-linecap="round" stroke-linejoin="round" />
            </svg>
          </button>
          <span class="subscreen-title">Connect Gemini</span>
        </div>

        <form class="manual-form" onsubmit={submitGeminiKey}>
          <div class="key-input-wrap">
            <input
              type={showKeyChars ? 'text' : 'password'}
              class="key-input"
              placeholder="AQ. or AIza..."
              bind:value={manualKeyInput}
              autocomplete="off"
              spellcheck="false"
            />
            <button
              type="button"
              class="eye-btn"
              onclick={() => (showKeyChars = !showKeyChars)}
              aria-label="Toggle visibility"
            >
              {showKeyChars ? 'Hide' : 'Show'}
            </button>
          </div>

          <button type="submit" class="primary-pill-btn" disabled={authBusy}>
            {authBusy ? 'Verifying...' : 'Connect'}
          </button>

          {#if authError}
            <p class="error-text">{authError}</p>
          {/if}

          <div class="privacy-note">
            Create an API key at
            <button
              type="button"
              class="instr-link"
              onclick={() => openUrl('https://aistudio.google.com/apikey')}
            >
              aistudio.google.com/apikey
            </button>.
            Smills stores your key strictly locally.
          </div>
        </form>
      </div>
    {:else if screen === 'gemini_catalog'}

      <div class="catalog-wrap">
        <div class="catalog-header">
          <button type="button" class="back-btn" onclick={handleBack} aria-label="Back to providers">
            <svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.7">
              <path d="M10 3.5 5.5 8 10 12.5" stroke-linecap="round" stroke-linejoin="round" />
            </svg>
          </button>
          <span class="catalog-brand">Gemini</span>
          <div class="catalog-actions">
            <button
              type="button"
              class="icon-mini-btn"
              onclick={() => geminiStore.loadModels(true)}
              title="Refresh models"
              aria-label="Refresh models"
            >
              <svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.6">
                <path
                  d="M13.5 8a5.5 5.5 0 1 1-1.35-3.6M13.5 2.8v2.7h-2.7"
                  stroke-linecap="round"
                  stroke-linejoin="round"
                />
              </svg>
            </button>
            <button
              type="button"
              class="disconnect-btn"
              onclick={disconnectGemini}
              title="Disconnect Gemini"
            >
              Disconnect
            </button>
          </div>
        </div>

        <div class="search-row">
          <div class="search-capsule">
            <svg
              class="search-icon"
              viewBox="0 0 16 16"
              fill="none"
              stroke="currentColor"
              stroke-width="1.6"
              aria-hidden="true"
            >
              <circle cx="7" cy="7" r="4.8" />
              <path d="m10.7 10.7 3.1 3.1" stroke-linecap="round" />
            </svg>

            <input
              type="text"
              class="search-input"
              placeholder="Search Gemini models..."
              bind:value={geminiStore.searchQuery}
            />
          </div>
        </div>

        <div class="models-list-wrapper">
          <div class="cloud-smoke cloud-smoke-top" class:visible={canScrollTop} aria-hidden="true"></div>

          <div
            class="models-list"
            class:fade-top={canScrollTop}
            class:fade-bot={canScrollBottom}
            bind:this={listEl}
            onscroll={checkScrollFades}
          >
            {#if geminiStore.modelsLoading && geminiStore.models.length === 0}
              <div class="state-empty">Loading Gemini catalog...</div>
            {:else if geminiStore.modelsError}
              <div class="state-empty error-text">{geminiStore.modelsError}</div>
            {:else if geminiFilteredModels.length === 0}
              <div class="state-empty">No models found</div>
            {:else}
              {#each geminiFilteredModels as model (model.id)}
                <button
                  type="button"
                  class="model-row"
                  class:selected={selectedCloudModelId === `gemini:${model.id}`}
                  onclick={() => onSelectModel({ id: `gemini:${model.id}` })}
                >
                  <span class="model-row-name">{model.display_name}</span>
                  <span class="ctx-tag">{model.context_label}</span>
                </button>
              {/each}
            {/if}
          </div>

          <div class="cloud-smoke cloud-smoke-bottom" class:visible={canScrollBottom} aria-hidden="true"></div>
        </div>
      </div>
    {:else if screen === 'groq_key'}

      <div class="subscreen">
        <div class="subscreen-top">
          <button type="button" class="back-btn" onclick={handleBack} aria-label="Back">
            <svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.7">
              <path d="M10 3.5 5.5 8 10 12.5" stroke-linecap="round" stroke-linejoin="round" />
            </svg>
          </button>
          <span class="subscreen-title">Connect Groq</span>
        </div>

        <form class="manual-form" onsubmit={submitGroqKey}>
          <div class="key-input-wrap">
            <input
              type={showKeyChars ? 'text' : 'password'}
              class="key-input"
              placeholder="gsk_..."
              bind:value={manualKeyInput}
              autocomplete="off"
              spellcheck="false"
            />
            <button
              type="button"
              class="eye-btn"
              onclick={() => (showKeyChars = !showKeyChars)}
              aria-label="Toggle visibility"
            >
              {showKeyChars ? 'Hide' : 'Show'}
            </button>
          </div>

          <button type="submit" class="primary-pill-btn" disabled={authBusy}>
            {authBusy ? 'Verifying...' : 'Connect'}
          </button>

          {#if authError}
            <p class="error-text">{authError}</p>
          {/if}

          <div class="privacy-note">
            Create an API key at
            <button
              type="button"
              class="instr-link"
              onclick={() => openUrl('https://console.groq.com/keys')}
            >
              console.groq.com/keys
            </button>.
            Smills stores your key strictly locally.
          </div>
        </form>
      </div>
    {:else if screen === 'groq_catalog'}

      <div class="catalog-wrap">
        <div class="catalog-header">
          <button type="button" class="back-btn" onclick={handleBack} aria-label="Back to providers">
            <svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.7">
              <path d="M10 3.5 5.5 8 10 12.5" stroke-linecap="round" stroke-linejoin="round" />
            </svg>
          </button>
          <span class="catalog-brand">Groq</span>
          <div class="catalog-actions">
            <button
              type="button"
              class="icon-mini-btn"
              onclick={() => groqStore.loadModels(true)}
              title="Refresh models"
              aria-label="Refresh models"
            >
              <svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.6">
                <path
                  d="M13.5 8a5.5 5.5 0 1 1-1.35-3.6M13.5 2.8v2.7h-2.7"
                  stroke-linecap="round"
                  stroke-linejoin="round"
                />
              </svg>
            </button>
            <button
              type="button"
              class="disconnect-btn"
              onclick={disconnectGroq}
              title="Disconnect Groq"
            >
              Disconnect
            </button>
          </div>
        </div>

        <div class="search-row">
          <div class="search-capsule">
            <svg
              class="search-icon"
              viewBox="0 0 16 16"
              fill="none"
              stroke="currentColor"
              stroke-width="1.6"
              aria-hidden="true"
            >
              <circle cx="7" cy="7" r="4.8" />
              <path d="m10.7 10.7 3.1 3.1" stroke-linecap="round" />
            </svg>

            <input
              type="text"
              class="search-input"
              placeholder="Search Groq models..."
              bind:value={groqStore.searchQuery}
            />
          </div>
        </div>

        <div class="models-list-wrapper">
          <div class="cloud-smoke cloud-smoke-top" class:visible={canScrollTop} aria-hidden="true"></div>

          <div
            class="models-list"
            class:fade-top={canScrollTop}
            class:fade-bot={canScrollBottom}
            bind:this={listEl}
            onscroll={checkScrollFades}
          >
            {#if groqStore.modelsLoading && groqStore.models.length === 0}
              <div class="state-empty">Loading Groq catalog...</div>
            {:else if groqStore.modelsError}
              <div class="state-empty error-text">{groqStore.modelsError}</div>
            {:else if groqFilteredModels.length === 0}
              <div class="state-empty">No models found</div>
            {:else}
              {#each groqFilteredModels as model (model.id)}
                <button
                  type="button"
                  class="model-row"
                  class:selected={selectedCloudModelId === `groq:${model.id}`}
                  onclick={() => onSelectModel({ id: `groq:${model.id}` })}
                >
                  <span class="model-row-name">{model.display_name}</span>
                  <span class="ctx-tag">{model.context_label}</span>
                </button>
              {/each}
            {/if}
          </div>

          <div class="cloud-smoke cloud-smoke-bottom" class:visible={canScrollBottom} aria-hidden="true"></div>
        </div>
      </div>
    {:else if screen === 'auth'}

      <div class="subscreen">
        <div class="subscreen-top">
          <button type="button" class="back-btn" onclick={handleBack} aria-label="Back">
            <svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.7">
              <path d="M10 3.5 5.5 8 10 12.5" stroke-linecap="round" stroke-linejoin="round" />
            </svg>
          </button>
          <span class="subscreen-title">OpenRouter</span>
        </div>

        <div class="auth-center">
          <div class="auth-logo">
            <svg viewBox="0 0 24 24" fill="currentColor" fill-rule="evenodd">
              <path
                d="M18.654 3.87a5.087 5.087 0 110 10.174L23.7 19.09c.64.641.187 1.737-.72 1.737H8.48a8.479 8.479 0 010-16.958h10.175zM8.479 7.26a5.087 5.087 0 100 10.176 5.087 5.087 0 000-10.175z"
              />
            </svg>
          </div>

          {#if oauthPending}
            <button type="button" class="primary-pill-btn" disabled>
              Waiting for OpenRouter...
            </button>
            <button type="button" class="text-link-btn" onclick={cancelOAuth}>
              Cancel
            </button>
          {:else}
            <button type="button" class="primary-pill-btn" onclick={startOAuth}>
              Connect with OpenRouter
            </button>
            <button
              type="button"
              class="text-link-btn"
              onclick={() => {
                authError = null;
                goToScreen('manual_key');
              }}
            >
              Or enter API key
            </button>
          {/if}

          {#if authError}
            <p class="error-text">{authError}</p>
          {/if}

          <div class="privacy-note">
            Cloud prompts go directly to OpenRouter and upstream model providers.
            Free (<code>:free</code>) providers may log prompts per their terms. Smills
            proxies nothing and stores your key strictly locally.
          </div>
        </div>
      </div>
    {:else if screen === 'manual_key'}

      <div class="subscreen">
        <div class="subscreen-top">
          <button type="button" class="back-btn" onclick={handleBack} aria-label="Back">
            <svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.7">
              <path d="M10 3.5 5.5 8 10 12.5" stroke-linecap="round" stroke-linejoin="round" />
            </svg>
          </button>
          <span class="subscreen-title">Enter API key</span>
        </div>

        <form class="manual-form" onsubmit={submitManualKey}>
          <div class="key-input-wrap">
            <input
              type={showKeyChars ? 'text' : 'password'}
              class="key-input"
              placeholder="sk-or-v1-..."
              bind:value={manualKeyInput}
              autocomplete="off"
              spellcheck="false"
            />
            <button
              type="button"
              class="eye-btn"
              onclick={() => (showKeyChars = !showKeyChars)}
              aria-label="Toggle visibility"
            >
              {showKeyChars ? 'Hide' : 'Show'}
            </button>
          </div>

          <button type="submit" class="primary-pill-btn" disabled={authBusy}>
            {authBusy ? 'Verifying...' : 'Connect'}
          </button>

          {#if authError}
            <p class="error-text">{authError}</p>
          {/if}

          <div
            class="instruction-anchor"
            role="group"
            onmouseenter={openInstruction}
            onmouseleave={scheduleCloseInstruction}
          >
            <button
              type="button"
              class="text-link-btn"
              onclick={() => {
                instructionPinned = !instructionPinned;
                if (instructionPinned) openInstruction();
              }}
            >
              Instruction
            </button>
          </div>
        </form>
      </div>
    {:else}

      <div class="catalog-wrap">
        <div class="catalog-header">
          <button type="button" class="back-btn" onclick={handleBack} aria-label="Back to providers">
            <svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.7">
              <path d="M10 3.5 5.5 8 10 12.5" stroke-linecap="round" stroke-linejoin="round" />
            </svg>
          </button>
          <span class="catalog-brand">OpenRouter</span>
          <div class="catalog-actions">
            <button
              type="button"
              class="icon-mini-btn"
              onclick={() => openrouterStore.loadModels(true)}
              title="Refresh models"
              aria-label="Refresh models"
            >
              <svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.6">
                <path
                  d="M13.5 8a5.5 5.5 0 1 1-1.35-3.6M13.5 2.8v2.7h-2.7"
                  stroke-linecap="round"
                  stroke-linejoin="round"
                />
              </svg>
            </button>
            <button
              type="button"
              class="disconnect-btn"
              onclick={disconnectAccount}
              title="Disconnect OpenRouter"
            >
              Disconnect
            </button>
          </div>
        </div>

        <div class="search-row">
          <div class="search-capsule">
            <svg
              class="search-icon"
              viewBox="0 0 16 16"
              fill="none"
              stroke="currentColor"
              stroke-width="1.6"
              aria-hidden="true"
            >
              <circle cx="7" cy="7" r="4.8" />
              <path d="m10.7 10.7 3.1 3.1" stroke-linecap="round" />
            </svg>

            <input
              type="text"
              class="search-input"
              placeholder="Search OpenRouter models..."
              bind:value={openrouterStore.searchQuery}
            />

            {#if openrouterStore.filterMode !== 'all'}
              <button
                type="button"
                class="active-filter-chip"
                onclick={() => applyFilterWithBlur('all', null)}
              >
                {openrouterStore.filterMode === 'free' ? 'Free' : openrouterStore.selectedAuthor} ×
              </button>
            {/if}

            <div class="filter-anchor">
              <button
                type="button"
                class="filter-circle-btn"
                class:active={openrouterStore.filterMode !== 'all' || filterMenuOpen}
                bind:this={filterBtnEl}
                onclick={() => {
                  updateFilterMenuBounds();
                  filterMenuOpen = !filterMenuOpen;
                }}
                aria-label="Filter models"
              >
                <svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.6">
                  <path d="M5.5 3.5v9M5.5 3.5 3.5 5.5M5.5 3.5l2 2M10.5 12.5v-9M10.5 12.5l-2-2M10.5 12.5l2-2" stroke-linecap="round" stroke-linejoin="round" />
                </svg>
              </button>
            </div>
          </div>
        </div>

        <div class="models-list-wrapper">
          <div class="cloud-smoke cloud-smoke-top" class:visible={canScrollTop} aria-hidden="true"></div>

          <div
            class="models-list"
            class:fade-top={canScrollTop}
            class:fade-bot={canScrollBottom}
            class:is-blurring={listBlurring}
            bind:this={listEl}
            onscroll={checkScrollFades}
          >
            {#if openrouterStore.modelsLoading && openrouterStore.models.length === 0}
              <div class="state-empty">Loading OpenRouter catalog...</div>
            {:else if openrouterStore.modelsError}
              <div class="state-empty error-text">{openrouterStore.modelsError}</div>
            {:else if filteredModels.length === 0}
              <div class="state-empty">No models found</div>
            {:else}
              {#each filteredModels as model (model.id)}
                <button
                  type="button"
                  class="model-row"
                  class:selected={selectedCloudModelId === model.id}
                  onmouseenter={(e) => onRowMouseEnter(model, e)}
                  onmouseleave={onHoverZoneLeave}
                  onclick={() => {
                    hoveredModel = null;
                    onSelectModel(model);
                  }}
                >
                  <span class="model-row-name">{model.display_name}</span>
                  {#if model.is_free}
                    <span class="free-tag">FREE</span>
                  {/if}
                </button>
              {/each}
            {/if}
          </div>

          <div class="cloud-smoke cloud-smoke-bottom" class:visible={canScrollBottom} aria-hidden="true"></div>
        </div>
      </div>
    {/if}
  </div>

  {#if showInstruction && screen === 'manual_key'}
    <div
      class="instruction-popover"
      data-openrouter-ui="true"
      use:portal
      transition:blurFade={{ duration: 240, blur: 7, scale: 0.96, x: -8 }}
      style="position: fixed; top: {instrPos.top}px; left: {instrPos.left}px; width: {instrPos.width}px; min-height: {instrPos.minHeight}px;"
      role="dialog"
      tabindex="-1"
      aria-label="OpenRouter API Key Instructions"
      onmouseenter={openInstruction}
      onmouseleave={scheduleCloseInstruction}
    >
      <div class="instr-step">
        <div class="instr-title">Step 1</div>
        <p class="instr-body">
          Go to
          <button
            type="button"
            class="instr-link"
            onclick={() => openUrl('https://openrouter.ai/settings/keys')}
          >
            openrouter.ai/settings/keys
          </button>
          in your OpenRouter account.
        </p>
      </div>

      <div class="instr-step">
        <div class="instr-title">Step 2</div>
        <p class="instr-body">
          Click <span class="instr-em">Create API Key</span>, name it (e.g.
          <span class="instr-em">Smills</span>), and fill in any optional limit.
        </p>
      </div>

      <div class="instr-step">
        <div class="instr-title">Step 3</div>
        <p class="instr-body">
          Copy your key (<span class="instr-em">sk-or-v1-••••••s237m</span>) and
          paste it into Smills.
        </p>
      </div>

      <div class="instr-footnote">
        * Sign in or create a free OpenRouter account if you don't have one yet.
      </div>
    </div>
  {/if}

  {#if filterMenuOpen && screen === 'catalog'}
    <div
      class="filter-menu-portal"
      data-openrouter-ui="true"
      use:portal
      bind:this={filterMenuEl}
      style="position: fixed; top: {filterBtnRect.bottom + 8}px; left: {filterBtnRect.right - 154}px; z-index: 99999;"
    >
      <PopoverTray class="filter-menu" direction="down" align="end" role="menu">
        <button
          type="button"
          class="filter-item"
          class:selected={openrouterStore.filterMode === 'all'}
          data-popover-item
          onclick={() => applyFilterWithBlur('all', null)}
        >
          <span>All</span>
        </button>

        <button
          type="button"
          class="filter-item"
          class:selected={openrouterStore.filterMode === 'free'}
          data-popover-item
          onclick={() => applyFilterWithBlur('free', null)}
        >
          <span>Free</span>
        </button>

        <div
          class="filter-providers-trigger"
          role="menuitem"
          tabindex="0"
          data-popover-item
          bind:this={providersTriggerEl}
          onmouseenter={openProvidersCascade}
          onmouseleave={scheduleCloseProvidersCascade}
        >
          <button
            type="button"
            class="filter-item"
            class:selected={openrouterStore.filterMode === 'provider'}
            onclick={() => (providersSubOpen = !providersSubOpen)}
          >
            <span>Providers</span>
            <svg class="mini-chevron" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.6">
              <path d="M6 3.5 10.5 8 6 12.5" stroke-linecap="round" stroke-linejoin="round" />
            </svg>
          </button>
        </div>
      </PopoverTray>
    </div>
  {/if}

  {#if filterMenuOpen && providersSubOpen && screen === 'catalog'}
    <div
      class="providers-cascade"
      data-openrouter-ui="true"
      use:portal
      role="region"
      tabindex="-1"
      aria-label="Providers list"
      transition:blurFade={{ duration: 210, blur: 6, scale: 0.96, x: -6 }}
      style="position: fixed; top: {providersCascadePos.top}px; left: {providersCascadePos.left}px;"
      onmouseenter={openProvidersCascade}
      onmouseleave={scheduleCloseProvidersCascade}
    >
      <input
        type="text"
        class="cascade-search"
        placeholder="Search providers..."
        bind:value={providerSearch}
      />
      <div class="cascade-list">
        {#each filteredAuthors as item}
          <button
            type="button"
            class="cascade-item"
            class:selected={openrouterStore.filterMode === 'provider' && openrouterStore.selectedAuthor === item.author}
            onclick={() => applyFilterWithBlur('provider', item.author)}
          >
            <span class="cascade-name">{item.author}</span>
            <span class="cascade-count">{item.count}</span>
          </button>
        {/each}
      </div>
    </div>
  {/if}

  {#if hoveredModel && screen === 'catalog'}
    {@const descInfo = truncateDesc(hoveredModel.description, 140)}
    <div
      class="model-hover-card"
      data-openrouter-ui="true"
      use:portal
      role="region"
      tabindex="-1"
      aria-label="Model details"
      transition:blurFade={{ duration: 210, blur: 6, scale: 0.97, x: -6 }}
      style="top: {cardAnchorTop}px; left: {cardAnchorLeft}px; width: {cardWidth}px;"
      onmouseenter={onHoverZoneEnter}
      onmouseleave={onHoverZoneLeave}
    >
      <div class="hover-card-title">{hoveredModel.display_name}</div>
      <p class="hover-card-desc">{descInfo.text}</p>

      <div class="hover-meta-grid">
        <div class="meta-row">
          <span class="meta-key">Context</span>
          <span class="meta-val">{hoveredModel.context_label}</span>
        </div>
        <div class="meta-row">
          <span class="meta-key">Pricing</span>
          <span class="meta-val" class:is-free-val={hoveredModel.is_free}>
            {hoveredModel.pricing_label}
          </span>
        </div>
        <div class="meta-row">
          <span class="meta-key">Thinking</span>
          <span class="meta-val">{hoveredModel.supports_thinking ? 'Yes' : 'No'}</span>
        </div>
        <div class="meta-row">
          <span class="meta-key">Modalities</span>
          <span class="meta-val">{hoveredModel.input_modalities.join(', ')}</span>
        </div>
        <div class="meta-row">
          <span class="meta-key">Tools</span>
          <span class="meta-val">{hoveredModel.supports_tools ? 'Yes' : 'No'}</span>
        </div>
      </div>
    </div>
  {/if}
</div>

<style>
  .cloud-root {
    position: relative;
    width: 100%;
    color: #ffffff;
    border: none;
    outline: none;
    box-shadow: none;
  }

  .cloud-root:focus,
  .cloud-root:focus-visible,
  .cloud-stage:focus,
  .cloud-stage:focus-visible,
  .providers-list:focus,
  .providers-list:focus-visible,
  .subscreen:focus,
  .subscreen:focus-visible,
  .catalog-wrap:focus,
  .catalog-wrap:focus-visible {
    border: none;
    outline: none;
    box-shadow: none;
  }

  .cloud-stage {
    border: none;
    outline: none;
    box-shadow: none;
    transition:
      opacity 0.2s cubic-bezier(0.16, 1, 0.3, 1),
      filter 0.2s cubic-bezier(0.16, 1, 0.3, 1),
      transform 0.2s cubic-bezier(0.16, 1, 0.3, 1);
    filter: none;
    opacity: 1;
    transform: none;
  }

  .cloud-stage.is-blurring {
    opacity: 0;
    filter: blur(8px);
    transform: scale(0.985);
    will-change: opacity, filter, transform;
  }

  .providers-list {
    padding: 2px 4px 4px;
    display: flex;
    flex-direction: column;
    gap: 4px;
    border: none;
    outline: none;
    box-shadow: none;
  }

  .provider-card {
    display: flex;
    align-items: center;
    gap: 9px;
    width: 100%;
    padding: 7px 10px;
    border-radius: 12px;
    border: none;
    background: #1d1d1d;
    color: #ffffff;
    cursor: pointer;
    text-align: left;
    transition: background 0.16s ease, transform 0.16s ease;
  }

  .provider-card:hover {
    background: #262626;
  }

  .provider-logo {
    width: 19px;
    height: 19px;
    display: grid;
    place-items: center;
    color: #ffffff;
    flex-shrink: 0;
  }

  .provider-logo svg,
  .auth-logo svg {
    width: 100%;
    height: 100%;
  }

  .provider-meta {
    flex: 1;
    display: flex;
    flex-direction: column;
    gap: 1px;
    min-width: 0;
  }

  .provider-name {
    font-size: 12.5px;
    font-weight: 600;
    color: #ffffff;
  }

  .provider-sub {
    font-size: 10.5px;
    color: #999999;
  }

  .provider-chevron {
    width: 15px;
    height: 15px;
    color: #737373;
  }

  .subscreen,
  .catalog-wrap {
    display: flex;
    flex-direction: column;
    gap: 10px;
    border: none;
    outline: none;
    box-shadow: none;
  }

  .subscreen-top,
  .catalog-header {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 2px 6px 0;
  }

  .back-btn {
    width: 26px;
    height: 26px;
    border-radius: 999px;
    border: none;
    background: #262626;
    color: #d4d4d4;
    display: grid;
    place-items: center;
    cursor: pointer;
    flex-shrink: 0;
    transition: background 0.15s ease, color 0.15s ease;
  }

  .back-btn:hover {
    background: #2d2d2d;
    color: #ffffff;
  }

  .back-btn svg {
    width: 14px;
    height: 14px;
  }

  .subscreen-title,
  .catalog-brand {
    font-size: 13px;
    font-weight: 600;
    color: #ffffff;
  }

  .catalog-actions {
    margin-left: auto;
    display: flex;
    align-items: center;
    gap: 6px;
  }

  .icon-mini-btn {
    width: 24px;
    height: 24px;
    border-radius: 999px;
    border: none;
    background: transparent;
    color: #999999;
    display: grid;
    place-items: center;
    cursor: pointer;
  }

  .icon-mini-btn:hover {
    color: #ffffff;
    background: #262626;
  }

  .icon-mini-btn svg {
    width: 13px;
    height: 13px;
  }

  .disconnect-btn {
    border: none;
    background: transparent;
    color: #999999;
    font-size: 11px;
    font-weight: 500;
    cursor: pointer;
    padding: 4px 7px;
    border-radius: 8px;
  }

  .disconnect-btn:hover {
    color: #ffffff;
    background: #262626;
  }

  .auth-center,
  .manual-form {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 10px;
    padding: 6px 10px 8px;
  }

  .auth-logo {
    width: 34px;
    height: 34px;
    color: #ffffff;
    margin-bottom: 2px;
  }

  .primary-pill-btn {
    width: 100%;
    padding: 10px 16px;
    border-radius: 999px;
    border: none;
    background: #ffffff;
    color: #111111;
    font-size: 13px;
    font-weight: 600;
    cursor: pointer;
    transition: opacity 0.15s ease, transform 0.15s ease;
  }

  .primary-pill-btn:hover:not(:disabled) {
    opacity: 0.92;
  }

  .primary-pill-btn:disabled {
    opacity: 0.6;
    cursor: default;
  }

  .text-link-btn {
    border: none;
    background: transparent;
    color: #999999;
    font-size: 12px;
    font-weight: 500;
    cursor: pointer;
    padding: 3px 8px;
    transition: color 0.15s ease;
  }

  .text-link-btn:hover {
    color: #ffffff;
  }

  .privacy-note {
    margin-top: 4px;
    padding: 9px 11px;
    border-radius: 12px;
    background: #181818;
    font-size: 11px;
    line-height: 1.45;
    color: #999999;
    text-align: center;
  }

  .privacy-note code {
    color: #ffffff;
    font-family: inherit;
  }

  .error-text {
    font-size: 11.5px;
    color: #e57373;
    text-align: center;
    margin: 0;
  }

  .key-input-wrap {
    width: 100%;
    display: flex;
    align-items: center;
    background: #1d1d1d;
    border-radius: 999px;
    padding: 2px 10px 2px 14px;
  }

  .key-input {
    flex: 1;
    min-width: 0;
    border: none;
    outline: none;
    background: transparent;
    color: #ffffff;
    font-size: 12.5px;
    padding: 8px 4px 8px 0;
  }

  .eye-btn {
    border: none;
    background: transparent;
    color: #737373;
    font-size: 11px;
    cursor: pointer;
    padding: 4px 6px;
  }

  .eye-btn:hover {
    color: #ffffff;
  }

  .instruction-anchor {
    position: relative;
    display: inline-flex;
    justify-content: center;
  }

  :global(.instruction-popover) {
    box-sizing: border-box;
    padding: 20px 22px;
    border-radius: 28px;
    background: #141414;
    box-shadow: 0 24px 60px rgba(0, 0, 0, 0.85);
    border: none;
    z-index: 99999;
    text-align: center;
    display: flex;
    flex-direction: column;
    justify-content: center;
    gap: 14px;
    color: #ffffff;
  }

  :global(.instruction-popover::before) {
    content: '';
    position: absolute;
    left: -24px;
    top: 0;
    bottom: 0;
    width: 24px;
  }

  :global(.instr-step) {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 4px;
  }

  :global(.instr-title) {
    font-size: 13px;
    font-weight: 700;
    color: #ffffff;
    text-align: center;
  }

  :global(.instr-body) {
    margin: 0;
    font-size: 12px;
    line-height: 1.45;
    color: #999999;
    text-align: center;
  }

  :global(.instr-link) {
    border: none;
    background: transparent;
    padding: 0;
    color: #ffffff;
    font-size: inherit;
    font-weight: 600;
    text-decoration: underline;
    text-underline-offset: 2px;
    cursor: pointer;
  }

  :global(.instr-em) {
    color: #ffffff;
    font-weight: 600;
  }

  :global(.instr-footnote) {
    padding-top: 10px;
    border-top: 1px solid rgba(255, 255, 255, 0.08);
    font-size: 11px;
    line-height: 1.4;
    color: #737373;
    text-align: center;
  }

  .search-row {
    padding: 0 6px;
  }

  .search-capsule {
    position: relative;
    display: flex;
    align-items: center;
    gap: 8px;
    width: 100%;
    padding: 5px 6px 5px 12px;
    border-radius: 999px;
    background: #1d1d1d;
  }

  .search-icon {
    width: 14px;
    height: 14px;
    color: #737373;
    flex-shrink: 0;
  }

  .search-input {
    flex: 1;
    min-width: 0;
    border: none;
    outline: none;
    background: transparent;
    color: #ffffff;
    font-size: 12.5px;
    padding: 4px 0;
  }

  .search-input::placeholder {
    color: #737373;
  }

  .active-filter-chip {
    border: none;
    background: #2b2b2b;
    color: #ffffff;
    font-size: 10.5px;
    font-weight: 600;
    padding: 3px 7px;
    border-radius: 999px;
    cursor: pointer;
    flex-shrink: 0;
  }

  .filter-anchor {
    position: relative;
    flex-shrink: 0;
  }

  .filter-circle-btn {
    width: 26px;
    height: 26px;
    border-radius: 999px;
    border: none;
    background: #262626;
    color: #d4d4d4;
    display: grid;
    place-items: center;
    cursor: pointer;
    transition: background 0.15s ease, color 0.15s ease;
  }

  .filter-circle-btn:hover,
  .filter-circle-btn.active {
    background: #ffffff;
    color: #111111;
  }

  .filter-circle-btn svg {
    width: 13px;
    height: 13px;
  }

  :global(.filter-menu) {
    box-sizing: border-box;
    width: 154px;
  }

  :global(.filter-providers-trigger) {
    position: relative;
  }

  :global(.filter-item) {
    width: 100%;
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 7px 10px;
    border-radius: 15px;
    border: none;
    background: transparent;
    color: #999999;
    font-size: 12.5px;
    font-weight: 500;
    cursor: pointer;
    text-align: left;
    transition: color 0.14s ease;
  }

  :global(.filter-item:hover) {
    color: #ffffff;
  }

  :global(.filter-item.selected) {
    background: rgba(255, 255, 255, 0.06);
    color: #ffffff;
  }

  :global(.mini-chevron) {
    width: 13px;
    height: 13px;
    color: #737373;
  }

  :global(.providers-cascade) {
    box-sizing: border-box;
    width: 216px;
    padding: 8px;
    border-radius: 18px;
    background: #141414;
    box-shadow: 0 24px 60px rgba(0, 0, 0, 0.88);
    border: none;
    z-index: 99999;
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  :global(.providers-cascade::before) {
    content: '';
    position: absolute;
    left: -16px;
    top: 0;
    bottom: 0;
    width: 16px;
  }

  :global(.cascade-search) {
    width: 100%;
    box-sizing: border-box;
    border: none;
    outline: none;
    border-radius: 999px;
    background: #1d1d1d;
    color: #ffffff;
    font-size: 12px;
    padding: 6px 10px;
  }

  :global(.cascade-list) {
    max-height: 220px;
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  :global(.cascade-item) {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 6px 8px;
    border-radius: 9px;
    border: none;
    background: transparent;
    color: #999999;
    font-size: 12px;
    cursor: pointer;
    transition: background 0.12s ease, color 0.12s ease;
  }

  :global(.cascade-item:hover),
  :global(.cascade-item.selected) {
    background: #262626;
    color: #ffffff;
  }

  :global(.cascade-count) {
    font-size: 10.5px;
    color: #737373;
  }

  .models-list-wrapper {
    position: relative;
    display: flex;
    flex-direction: column;
    max-height: 270px;
    overflow: hidden;
  }

  .cloud-smoke {
    position: absolute;
    left: 0;
    right: 0;
    height: 34px;
    pointer-events: none;
    z-index: 10;
    opacity: 0;
    transition: opacity 0.25s cubic-bezier(0.16, 1, 0.3, 1);
  }

  .cloud-smoke-top {
    top: 0;
    background: linear-gradient(
      to bottom,
      var(--smoke-col, rgba(20, 20, 20, 0.88)) 0%,
      transparent 100%
    );
  }

  .cloud-smoke-bottom {
    bottom: 0;
    background: linear-gradient(
      to top,
      var(--smoke-col, rgba(20, 20, 20, 0.88)) 0%,
      transparent 100%
    );
  }

  .cloud-smoke.visible {
    opacity: 1;
  }

  .cloud-root.glass .cloud-smoke {
    opacity: 0;
  }

  .models-list {
    overflow-y: auto;
    overflow-x: hidden;
    padding: 4px 6px 8px;
    display: flex;
    flex-direction: column;
    gap: 2px;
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
      opacity 0.19s cubic-bezier(0.16, 1, 0.3, 1),
      filter 0.19s cubic-bezier(0.16, 1, 0.3, 1),
      --scroll-fade-top 240ms cubic-bezier(0.16, 1, 0.3, 1),
      --scroll-fade-bot 240ms cubic-bezier(0.16, 1, 0.3, 1);
    filter: none;
    opacity: 1;
  }

  .models-list.fade-top {
    --scroll-fade-top: 26px;
  }

  .models-list.fade-bot {
    --scroll-fade-bot: 32px;
  }

  .models-list.is-blurring {
    opacity: 0;
    filter: blur(7px);
  }

  .model-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    width: 100%;
    padding: 6px 9px;
    border-radius: 10px;
    border: none;
    background: transparent;
    color: #d4d4d4;
    font-size: 12px;
    font-weight: 500;
    text-align: left;
    cursor: pointer;
    transition: background 0.14s ease, color 0.14s ease;
  }

  .model-row:hover,
  .model-row.selected {
    background: #1f1f1f;
    color: #ffffff;
  }

  .model-row-name {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .free-tag {
    font-size: 10px;
    font-weight: 700;
    letter-spacing: 0.04em;
    color: #ffffff;
    background: #262626;
    padding: 2px 6px;
    border-radius: 999px;
    flex-shrink: 0;
  }

  .state-empty {
    padding: 22px 10px;
    text-align: center;
    font-size: 12px;
    color: #737373;
  }

  :global(.model-hover-card) {
    box-sizing: border-box;
    position: fixed;
    padding: 11px 13px;
    border-radius: 16px;
    background: #141414;
    box-shadow: 0 24px 60px rgba(0, 0, 0, 0.88);
    border: none;
    z-index: 99999;
    display: flex;
    flex-direction: column;
    gap: 7px;
    color: #ffffff;
  }

  :global(.model-hover-card::before) {
    content: '';
    position: absolute;
    left: -16px;
    top: 0;
    bottom: 0;
    width: 16px;
  }

  :global(.hover-card-title) {
    font-size: 14px;
    font-weight: 700;
    color: #ffffff;
    line-height: 1.3;
  }

  :global(.hover-card-desc) {
    margin: 0;
    font-size: 12px;
    line-height: 1.45;
    color: #999999;
  }

  :global(.hover-meta-grid) {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding-top: 8px;
    border-top: 1px solid rgba(255, 255, 255, 0.08);
  }

  :global(.meta-row) {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    font-size: 11.5px;
  }

  :global(.meta-key) {
    color: #737373;
  }

  :global(.meta-val) {
    color: #d4d4d4;
    font-weight: 500;
    text-align: right;
  }

  :global(.meta-val.is-free-val) {
    color: #ffffff;
    font-weight: 700;
    letter-spacing: 0.03em;
  }

  .ctx-tag {
    font-size: 10px;
    font-weight: 600;
    padding: 2px 6px;
    border-radius: 999px;
    background: rgba(255, 255, 255, 0.08);
    color: #a3a3a3;
    flex-shrink: 0;
  }
</style>
