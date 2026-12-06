<script lang="ts">
  import { onMount } from 'svelte';
  import { webSearchConfig, loadWebSearchConfig } from '../../stores/config';
  import type {
    WebSearchProvider,
    WebSearchPublicConfig,
    WebSearchTestResult,
  } from '../../types';
  import Icon from '../Icon.svelte';

  interface ProviderMeta {
    id: WebSearchProvider;
    label: string;
    desc: string;
    badge: string;
    docsUrl?: string;
  }

  const PROVIDERS: ProviderMeta[] = [
    {
      id: 'duckduckgo',
      label: 'DuckDuckGo',
      desc: 'Direct private search from your device — no API key needed',
      badge: 'Free',
    },
    {
      id: 'searxng',
      label: 'SearXNG',
      desc: 'Connect your own or public SearXNG instance (JSON API)',
      badge: 'Custom URL',
    },
    {
      id: 'tavily',
      label: 'Tavily',
      desc: 'AI-native search engine · 1,000 free searches/mo, no card',
      badge: 'Key',
      docsUrl: 'https://app.tavily.com',
    },
    {
      id: 'exa',
      label: 'Exa',
      desc: 'Neural semantic search · $10/mo free credits, no card',
      badge: 'Key',
      docsUrl: 'https://dashboard.exa.ai',
    },
    {
      id: 'serper',
      label: 'Serper',
      desc: 'Live Google Search results · 2,500 free queries, no card',
      badge: 'Key',
      docsUrl: 'https://serper.dev',
    },
    {
      id: 'jina',
      label: 'Jina',
      desc: 'Fast web search & clean reader · 10M free tokens, no card',
      badge: 'Key',
      docsUrl: 'https://jina.ai/api-dashboard',
    },
  ];

  let cfg = $derived($webSearchConfig);
  let activeMeta = $derived(PROVIDERS.find(p => p.id === cfg.provider) ?? PROVIDERS[0]);
  let activeKeyHint = $derived(cfg.key_hints?.[cfg.provider] ?? null);

  let providerDropdownOpen = $state(false);
  let dropdownWrapEl = $state<HTMLElement | null>(null);

  let switchStretching = $state(false);
  let switchStretchTimer: ReturnType<typeof setTimeout> | null = null;

  let overflowReady = $state($webSearchConfig.enabled);
  let overflowTimer: ReturnType<typeof setTimeout> | null = null;

  let keyDraft = $state('');
  let showKey = $state(false);

  let searxUrlDraft = $state($webSearchConfig.searxng_url || '');
  let searxTokenDraft = $state('');
  let showToken = $state(false);

  let saving = $state(false);
  let savedFlash = $state(false);
  let savedTimer: ReturnType<typeof setTimeout> | null = null;
  let saveError = $state<string | null>(null);

  let testing = $state(false);
  let testResult = $state<WebSearchTestResult | null>(null);

  $effect(() => {

    if (!saving && cfg.provider === 'searxng' && cfg.searxng_url && !searxUrlDraft) {
      searxUrlDraft = cfg.searxng_url;
    }
  });

  onMount(() => {
    void loadWebSearchConfig().then(() => {
      searxUrlDraft = $webSearchConfig.searxng_url || '';
      overflowReady = $webSearchConfig.enabled;
    });

    const handleOutsideClick = (e: MouseEvent) => {
      if (!providerDropdownOpen) return;
      const target = e.target as Node | null;
      if (dropdownWrapEl && target && !dropdownWrapEl.contains(target)) {
        providerDropdownOpen = false;
      }
    };

    const handleEscape = (e: KeyboardEvent) => {
      if (e.key === 'Escape' && providerDropdownOpen) {
        e.preventDefault();
        e.stopPropagation();
        providerDropdownOpen = false;
      }
    };

    window.addEventListener('click', handleOutsideClick);
    window.addEventListener('keydown', handleEscape, true);

    return () => {
      window.removeEventListener('click', handleOutsideClick);
      window.removeEventListener('keydown', handleEscape, true);
      if (switchStretchTimer) clearTimeout(switchStretchTimer);
      if (overflowTimer) clearTimeout(overflowTimer);
      if (savedTimer) clearTimeout(savedTimer);
    };
  });

  function triggerSavedFlash() {
    savedFlash = true;
    if (savedTimer) clearTimeout(savedTimer);
    savedTimer = setTimeout(() => {
      savedFlash = false;
      savedTimer = null;
    }, 1600);
  }

  async function savePatch(patch: Record<string, unknown>): Promise<WebSearchPublicConfig | null> {
    const { invoke } = await import('@tauri-apps/api/core');
    const updated = await invoke<WebSearchPublicConfig>('web_search_save_config', { patch });
    webSearchConfig.set(updated);
    return updated;
  }

  async function toggleEnabled() {
    const next = !cfg.enabled;
    if (switchStretchTimer) clearTimeout(switchStretchTimer);
    switchStretching = true;
    switchStretchTimer = setTimeout(() => {
      switchStretching = false;
      switchStretchTimer = null;
    }, 360);

    if (overflowTimer) {
      clearTimeout(overflowTimer);
      overflowTimer = null;
    }
    if (!next) {
      providerDropdownOpen = false;
      overflowReady = false;
    } else {
      overflowReady = false;
      overflowTimer = setTimeout(() => {
        if ($webSearchConfig.enabled) overflowReady = true;
        overflowTimer = null;
      }, 420);
    }

    saveError = null;
    testResult = null;
    webSearchConfig.update(c => ({ ...c, enabled: next }));

    try {
      await savePatch({ enabled: next });
    } catch (e: any) {
      saveError = typeof e === 'string' ? e : e?.message || 'Failed to save Web Search state';
      await loadWebSearchConfig();
    }
  }

  function toggleProviderDropdown(e: MouseEvent) {
    e.stopPropagation();
    providerDropdownOpen = !providerDropdownOpen;
  }

  async function selectProvider(id: WebSearchProvider) {
    providerDropdownOpen = false;
    keyDraft = '';
    searxTokenDraft = '';
    showKey = false;
    showToken = false;
    saveError = null;
    testResult = null;
    savedFlash = false;

    if (id === 'searxng') {
      searxUrlDraft = cfg.searxng_url || '';
    }

    if (cfg.provider === id) return;
    webSearchConfig.update(c => ({ ...c, provider: id }));
    try {
      await savePatch({ provider: id });
    } catch (e: any) {
      saveError = typeof e === 'string' ? e : e?.message || 'Failed to switch provider';
      await loadWebSearchConfig();
    }
  }

  const canSaveApiKey = $derived(keyDraft.trim().length > 0 && !saving);
  const canSaveSearx = $derived(
    !saving &&
      (searxUrlDraft.trim().length > 0 || searxTokenDraft.trim().length > 0) &&
      (searxUrlDraft.trim() !== (cfg.searxng_url || '') || searxTokenDraft.trim().length > 0)
  );

  async function handleSaveCredentials() {
    if (saving) return;
    saveError = null;
    testResult = null;

    if (cfg.provider === 'searxng') {
      const urlClean = searxUrlDraft.trim();
      const tokenClean = searxTokenDraft.trim();
      if (!urlClean && !tokenClean) return;

      saving = true;
      try {
        const patch: Record<string, unknown> = { provider: 'searxng' };
        if (urlClean || cfg.searxng_url) {
          patch.searxng_url = urlClean;
        }
        if (tokenClean) {
          patch.searxng_token = tokenClean;
        }
        const updated = await savePatch(patch);
        if (updated) {
          searxUrlDraft = updated.searxng_url;
        }
        searxTokenDraft = '';
        triggerSavedFlash();
      } catch (e: any) {
        saveError = typeof e === 'string' ? e : e?.message || 'Failed to save SearXNG settings';
      } finally {
        saving = false;
      }
      return;
    }

    const val = keyDraft.trim();
    if (!val) return;
    saving = true;
    try {
      await savePatch({
        provider: cfg.provider,
        api_key_provider: cfg.provider,
        api_key_value: val,
      });
      keyDraft = '';
      showKey = false;
      triggerSavedFlash();
    } catch (e: any) {
      saveError = typeof e === 'string' ? e : e?.message || 'Failed to save API key';
    } finally {
      saving = false;
    }
  }

  async function handleClearKey(target: string) {
    saveError = null;
    testResult = null;
    try {
      const { invoke } = await import('@tauri-apps/api/core');
      const updated = await invoke<WebSearchPublicConfig>('web_search_clear_key', {
        provider: target,
      });
      webSearchConfig.set(updated);
      if (target === 'searxng' || target === 'searxng_url') {
        searxUrlDraft = updated.searxng_url || '';
      }
      if (target === 'searxng_token') {
        searxTokenDraft = '';
      }
    } catch (e: any) {
      saveError = typeof e === 'string' ? e : e?.message || 'Failed to clear credential';
    }
  }

  async function handleTest() {
    if (testing) return;
    saveError = null;
    testResult = null;
    testing = true;
    try {
      const { invoke } = await import('@tauri-apps/api/core');
      testResult = await invoke<WebSearchTestResult>('web_search_test', {
        query: 'latest AI news 2026',
      });
    } catch (e: any) {
      testResult = {
        ok: false,
        provider: cfg.provider,
        count: 0,
        latency_ms: 0,
        error: typeof e === 'string' ? e : e?.message || 'Connection test failed',
      };
    } finally {
      testing = false;
    }
  }

  async function openExternal(url: string) {
    try {
      const { openUrl } = await import('@tauri-apps/plugin-opener');
      await openUrl(url);
    } catch {
      window.open(url, '_blank');
    }
  }
</script>

<section class="ws-card-panel" class:is-elevated={providerDropdownOpen}>

  <div class="ws-card-row ws-top-row">
    <div class="ws-row-info">
      <span class="ws-row-label">Web Search</span>
      <span class="ws-row-sublabel">
        {cfg.enabled
          ? 'Allow AI models to search the web in real time'
          : 'Off — models answer offline without internet access'}
      </span>
    </div>

    <button
      type="button"
      class="liquid-switch"
      class:on={cfg.enabled}
      class:stretching={switchStretching}
      role="switch"
      aria-checked={cfg.enabled}
      aria-label="Toggle Web Search"
      onclick={toggleEnabled}
    >
      <span class="liquid-switch-fill" aria-hidden="true"></span>
      <span class="liquid-switch-thumb" aria-hidden="true"></span>
    </button>
  </div>

  <div
    class="ws-collapse"
    class:open={cfg.enabled}
    class:allow-overflow={cfg.enabled && overflowReady}
    class:is-elevated={providerDropdownOpen}
    inert={!cfg.enabled}
  >
    <div class="ws-collapse-inner">
      <div class="ws-card-row ws-sub-row">
        <div class="ws-row-info">
          <span class="ws-row-label">Search Provider</span>
          <span class="ws-row-sublabel">{activeMeta.desc}</span>
        </div>

        <div
          class="ws-dropdown-wrap"
          class:is-open={providerDropdownOpen}
          bind:this={dropdownWrapEl}
        >
          <button
            type="button"
            class="ws-pill-btn"
            aria-expanded={providerDropdownOpen}
            aria-haspopup="listbox"
            onclick={toggleProviderDropdown}
          >
            <span class="ws-pill-label">{activeMeta.label}</span>
            <svg
              class="ws-pill-chevron"
              width="14"
              height="14"
              viewBox="0 0 24 24"
              fill="none"
              stroke="currentColor"
              stroke-width="2.1"
              stroke-linecap="round"
              stroke-linejoin="round"
            >
              <polyline points="6 9 12 15 18 9"></polyline>
            </svg>
          </button>

          <div
            class="ws-dropdown-panel"
            role="listbox"
            aria-label="Search provider"
            aria-hidden={!providerDropdownOpen}
            inert={!providerDropdownOpen}
          >
            <div class="ws-dropdown-list">
              {#each PROVIDERS as item}
                {@const hasSavedKey =
                  item.id === 'searxng'
                    ? Boolean(cfg.searxng_url)
                    : Boolean(cfg.key_hints?.[item.id])}
                <button
                  type="button"
                  role="option"
                  aria-selected={cfg.provider === item.id}
                  class="ws-option"
                  class:selected={cfg.provider === item.id}
                  onclick={() => selectProvider(item.id)}
                >
                  <span class="ws-option-name">{item.label}</span>
                  {#if item.id === 'duckduckgo'}
                    <span class="ws-option-badge">Free</span>
                  {:else if item.id === 'searxng'}
                    {#if hasSavedKey}
                      <span class="ws-option-check" title="Configured">
                        <Icon name="check" size={13} strokeWidth={2.5} />
                      </span>
                    {:else}
                      <span class="ws-option-badge">Custom URL</span>
                    {/if}
                  {:else if hasSavedKey}
                    <span class="ws-option-check" title="Key saved">
                      <Icon name="check" size={13} strokeWidth={2.5} />
                    </span>
                  {:else}
                    <span class="ws-option-badge">Key</span>
                  {/if}
                </button>
              {/each}
            </div>
          </div>
        </div>
      </div>
    </div>
  </div>

  <div
    class="ws-collapse"
    class:open={cfg.enabled && cfg.provider !== 'duckduckgo'}
    inert={!cfg.enabled || cfg.provider === 'duckduckgo'}
  >
    <div class="ws-collapse-inner">
      {#if cfg.provider === 'searxng'}
        <div class="ws-creds-panel">
          <div class="ws-creds-head">
            <span class="ws-creds-title">SearXNG Instance</span>
            <div class="ws-creds-status">
              {#if cfg.searxng_url}
                <span class="ws-status-pill">
                  <span class="ws-check-live"><Icon name="check" size={12} strokeWidth={2.5} /></span>
                  <span>Active</span>
                </span>
                <button
                  type="button"
                  class="ws-icon-clear"
                  title="Clear SearXNG URL"
                  aria-label="Clear SearXNG URL"
                  onclick={() => handleClearKey('searxng_url')}
                >
                  <Icon name="trash" size={13} />
                </button>
              {:else}
                <span class="ws-status-muted">Enter instance URL</span>
              {/if}
            </div>
          </div>

          <div class="ws-input-row">
            <div class="ws-input-shell">
              <input
                type="url"
                class="ws-pill-input"
                placeholder="https://searx.example.com"
                bind:value={searxUrlDraft}
                spellcheck="false"
                onkeydown={e => {
                  if (e.key === 'Enter' && canSaveSearx) handleSaveCredentials();
                }}
              />
            </div>

            <button
              type="button"
              class="ws-save-btn"
              class:is-saved={savedFlash}
              disabled={!canSaveSearx && !savedFlash}
              onclick={handleSaveCredentials}
            >
              {#if saving}
                Saving...
              {:else if savedFlash}
                Saved ✓
              {:else}
                Save
              {/if}
            </button>

            <button
              type="button"
              class="ws-test-btn"
              disabled={testing || (!cfg.searxng_url && !searxUrlDraft.trim())}
              onclick={handleTest}
            >
              {testing ? 'Testing...' : 'Test'}
            </button>
          </div>

          <div class="ws-token-row">
            <div class="ws-input-shell ws-input-compact">
              <input
                type={showToken ? 'text' : 'password'}
                class="ws-pill-input ws-pill-input-sm"
                placeholder="Optional Bearer token for private instances"
                bind:value={searxTokenDraft}
                spellcheck="false"
                onkeydown={e => {
                  if (e.key === 'Enter' && canSaveSearx) handleSaveCredentials();
                }}
              />
              <button
                type="button"
                class="ws-eye-btn"
                onclick={() => (showToken = !showToken)}
                aria-label={showToken ? 'Hide token' : 'Show token'}
                title={showToken ? 'Hide token' : 'Show token'}
              >
                <Icon name="eye" size={14} />
              </button>
            </div>

            {#if cfg.searxng_has_token}
              <div class="ws-token-saved-chip">
                <span class="ws-check-live"><Icon name="check" size={12} strokeWidth={2.5} /></span>
                <span>Token saved</span>
                {#if cfg.searxng_token_hint}
                  <span class="ws-token-hint">{cfg.searxng_token_hint}</span>
                {/if}
                <button
                  type="button"
                  class="ws-icon-clear"
                  title="Remove token"
                  aria-label="Remove token"
                  onclick={() => handleClearKey('searxng_token')}
                >
                  <Icon name="close" size={12} />
                </button>
              </div>
            {/if}
          </div>

          {#if saveError}
            <div class="ws-feedback ws-feedback-err">{saveError}</div>
          {:else if testResult}
            <div class="ws-feedback" class:ws-feedback-err={!testResult.ok}>
              {#if testResult.ok}
                <span class="ws-check-live"><Icon name="check" size={12} strokeWidth={2.5} /></span>
                <span>Connected · {testResult.count} results ({testResult.latency_ms}ms)</span>
              {:else}
                <span>{testResult.error || 'Test failed'} ({testResult.latency_ms}ms)</span>
              {/if}
            </div>
          {/if}
        </div>
      {:else if cfg.provider !== 'duckduckgo'}
        <div class="ws-creds-panel">
          <div class="ws-creds-head">
            <span class="ws-creds-title">{activeMeta.label} API Key</span>
            <div class="ws-creds-status">
              {#if activeKeyHint}
                <span class="ws-status-pill">
                  <span class="ws-check-live"><Icon name="check" size={12} strokeWidth={2.5} /></span>
                  <span class="ws-hint-mono">{activeKeyHint}</span>
                </span>
                <button
                  type="button"
                  class="ws-icon-clear"
                  title="Remove {activeMeta.label} API key"
                  aria-label="Remove {activeMeta.label} API key"
                  onclick={() => handleClearKey(cfg.provider)}
                >
                  <Icon name="trash" size={13} />
                </button>
              {:else if activeMeta.docsUrl}
                <button
                  type="button"
                  class="ws-docs-link"
                  onclick={() => activeMeta.docsUrl && openExternal(activeMeta.docsUrl)}
                >
                  <span>Get free key</span>
                  <span aria-hidden="true">↗</span>
                </button>
              {/if}
            </div>
          </div>

          <div class="ws-input-row">
            <div class="ws-input-shell">
              <input
                type={showKey ? 'text' : 'password'}
                class="ws-pill-input"
                placeholder="Paste your {activeMeta.label} API key..."
                bind:value={keyDraft}
                spellcheck="false"
                onkeydown={e => {
                  if (e.key === 'Enter' && canSaveApiKey) handleSaveCredentials();
                }}
              />
              <button
                type="button"
                class="ws-eye-btn"
                onclick={() => (showKey = !showKey)}
                aria-label={showKey ? 'Hide key' : 'Show key'}
                title={showKey ? 'Hide key' : 'Show key'}
              >
                <Icon name="eye" size={14} />
              </button>
            </div>

            <button
              type="button"
              class="ws-save-btn"
              class:is-saved={savedFlash}
              disabled={!canSaveApiKey && !savedFlash}
              onclick={handleSaveCredentials}
            >
              {#if saving}
                Saving...
              {:else if savedFlash}
                Saved ✓
              {:else}
                Save
              {/if}
            </button>

            <button
              type="button"
              class="ws-test-btn"
              disabled={testing || (!activeKeyHint && !keyDraft.trim())}
              onclick={handleTest}
            >
              {testing ? 'Testing...' : 'Test'}
            </button>
          </div>

          {#if saveError}
            <div class="ws-feedback ws-feedback-err">{saveError}</div>
          {:else if testResult}
            <div class="ws-feedback" class:ws-feedback-err={!testResult.ok}>
              {#if testResult.ok}
                <span class="ws-check-live"><Icon name="check" size={12} strokeWidth={2.5} /></span>
                <span>Connected · {testResult.count} results ({testResult.latency_ms}ms)</span>
              {:else}
                <span>{testResult.error || 'Test failed'} ({testResult.latency_ms}ms)</span>
              {/if}
            </div>
          {/if}
        </div>
      {/if}
    </div>
  </div>
</section>

<style>
  .ws-card-panel {
    background: var(--glass-card-bg);
    backdrop-filter: blur(22px);
    -webkit-backdrop-filter: blur(22px);
    border: none !important;
    outline: none !important;
    border-radius: 20px !important;
    overflow: visible;
    position: relative;
    z-index: 1;
    width: 100%;
    box-sizing: border-box;
    box-shadow: none !important;
    transition: background 0.2s ease;
    animation: settings-card-in 0.5s var(--ease) both;
  }

  .ws-card-panel.is-elevated {
    z-index: 200 !important;
  }

  .ws-card-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 10px 16px;
    gap: 10px;
  }

  .ws-top-row {
    position: relative;
    z-index: 2;
  }

  .ws-sub-row {
    padding-top: 4px;
    padding-bottom: 14px;
  }

  .ws-row-info {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }

  .ws-row-label {
    font-size: 13.5px;
    font-weight: 600;
    color: var(--glass-text);
    letter-spacing: -0.15px;
  }

  .ws-row-sublabel {
    font-size: 11.5px;
    color: var(--glass-text-dim);
  }

  .ws-collapse {
    position: relative;
    z-index: 1;
    display: grid;
    grid-template-rows: 0fr;
    opacity: 0;
    transform: translateY(-6px) scale(0.99);
    filter: blur(4px);
    pointer-events: none;
    transition:
      grid-template-rows 0.42s cubic-bezier(0.22, 1, 0.36, 1),
      opacity 0.28s cubic-bezier(0.22, 1, 0.36, 1),
      transform 0.38s cubic-bezier(0.22, 1, 0.36, 1),
      filter 0.3s cubic-bezier(0.22, 1, 0.36, 1);
  }

  .ws-collapse.is-elevated {
    z-index: 210 !important;
  }

  .ws-collapse.open {
    grid-template-rows: 1fr;
    opacity: 1;
    transform: translateY(0) scale(1);
    filter: blur(0px);
    pointer-events: auto;
    transition:
      grid-template-rows 0.46s cubic-bezier(0.22, 1, 0.36, 1),
      opacity 0.32s cubic-bezier(0.22, 1, 0.36, 1) 0.04s,
      transform 0.44s cubic-bezier(0.22, 1, 0.36, 1),
      filter 0.34s cubic-bezier(0.22, 1, 0.36, 1) 0.04s;
  }

  .ws-collapse-inner {
    min-height: 0;
    overflow: hidden;
  }

  .ws-collapse.allow-overflow,
  .ws-collapse.allow-overflow .ws-collapse-inner {
    overflow: visible;
  }

  .liquid-switch {
    position: relative;
    width: 60px;
    height: 32px;
    padding: 3px;
    border-radius: 999px !important;
    border: none !important;
    outline: none !important;
    background: var(--bg-input, #242424);
    cursor: pointer;
    overflow: hidden;
    flex-shrink: 0;
    box-shadow: inset 0 1px 2px rgba(0, 0, 0, 0.28);
    transition:
      background 0.3s ease,
      transform 0.25s cubic-bezier(0.22, 1, 0.36, 1);
  }

  .liquid-switch:hover {
    background: var(--bg-hover, #2d2d2d);
  }

  .liquid-switch:active {
    transform: scale(0.96);
  }

  .liquid-switch-fill {
    position: absolute;
    inset: 0;
    border-radius: 999px !important;
    background: linear-gradient(
      135deg,
      rgba(255, 255, 255, 0.32) 0%,
      rgba(220, 220, 220, 0.24) 52%,
      rgba(255, 255, 255, 0.38) 100%
    );
    box-shadow: inset 0 1px 1px rgba(255, 255, 255, 0.42);
    opacity: 0;
    transform: translateX(-44px);
    transition:
      transform 0.48s cubic-bezier(0.22, 1, 0.36, 1),
      opacity 0.24s ease;
    pointer-events: none;
  }

  .liquid-switch.on .liquid-switch-fill {
    opacity: 1;
    transform: translateX(0);
    transition:
      transform 0.48s cubic-bezier(0.22, 1, 0.36, 1),
      opacity 0.16s ease;
  }

  :global(.light-theme) .liquid-switch-fill {
    background: linear-gradient(
      135deg,
      rgba(32, 32, 32, 0.88) 0%,
      rgba(54, 54, 54, 0.82) 100%
    );
    box-shadow: inset 0 1px 1px rgba(255, 255, 255, 0.22);
  }

  .liquid-switch-thumb {
    position: relative;
    z-index: 2;
    display: block;
    width: 26px;
    height: 26px;
    border-radius: 999px !important;
    background: #ffffff;
    box-shadow: 0 2px 8px rgba(0, 0, 0, 0.32), 0 0 1px rgba(0, 0, 0, 0.2);
    transform: translate3d(0, 0, 0) scaleX(1);
    transform-origin: center center;
    transition: transform 0.48s cubic-bezier(0.32, 1.28, 0.52, 1);
    pointer-events: none;
  }

  .liquid-switch.on .liquid-switch-thumb {
    transform: translate3d(28px, 0, 0) scaleX(1);
  }

  .liquid-switch.stretching .liquid-switch-thumb {
    transform: translate3d(0, 0, 0) scaleX(1.16) scaleY(0.94);
  }

  .liquid-switch.on.stretching .liquid-switch-thumb {
    transform: translate3d(28px, 0, 0) scaleX(1.16) scaleY(0.94);
  }

  .ws-dropdown-wrap {
    position: relative;
    min-width: 158px;
    height: 36px;
    flex-shrink: 0;
    z-index: 230;
  }

  .ws-pill-btn {
    position: relative;
    z-index: 2;
    min-width: 158px;
    height: 36px;
    padding: 0 14px 0 16px;
    border-radius: 999px;
    border: none !important;
    outline: none !important;
    background: rgba(52, 52, 52, 0.48);
    backdrop-filter: blur(16px);
    -webkit-backdrop-filter: blur(16px);
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    cursor: pointer;
    color: #f4f4f5;
    transition: background-color 0.18s ease, transform 0.16s ease;
    box-shadow: none !important;
  }

  .ws-pill-btn:hover {
    background: rgba(68, 68, 68, 0.62);
  }

  .ws-pill-btn:active {
    transform: scale(0.975);
  }

  .ws-pill-label {
    font-size: 13.5px;
    font-weight: 500;
    letter-spacing: -0.01em;
    color: #f4f4f5;
    white-space: nowrap;
  }

  .ws-pill-chevron {
    margin-left: auto;
    flex-shrink: 0;
    color: #9e9ea6;
    transform: rotate(0deg);
    transition: transform 0.38s cubic-bezier(0.32, 1.32, 0.56, 1), color 0.18s ease;
  }

  .ws-dropdown-wrap.is-open .ws-pill-chevron {
    transform: rotate(180deg);
    color: #e4e4e7;
  }

  .ws-dropdown-panel {
    position: absolute;
    top: calc(36px + 8px);
    right: 0;
    width: 212px;
    padding: 8px;
    box-sizing: border-box;
    border-radius: 24px;
    z-index: 300;
    background: rgba(24, 24, 24, 0.94);
    backdrop-filter: blur(28px);
    -webkit-backdrop-filter: blur(28px);
    box-shadow: 0 18px 48px rgba(0, 0, 0, 0.65);
    pointer-events: none;
    visibility: hidden;
    transform-origin: top right;
    transform: translate3d(-4px, -24px, 0) scale(0.8, 0.35);
    opacity: 0;
    filter: blur(6px);
    transition:
      transform 0.26s cubic-bezier(0.4, 0, 0.2, 1),
      opacity 0.15s ease-in,
      filter 0.18s ease-in,
      visibility 0s linear 0.26s;
  }

  .ws-dropdown-wrap.is-open .ws-dropdown-panel {
    pointer-events: auto;
    visibility: visible;
    transform: translate3d(0, 0, 0) scale(1);
    opacity: 1;
    filter: blur(0px);
    transition:
      transform 0.42s cubic-bezier(0.32, 1.32, 0.56, 1),
      opacity 0.18s ease-out 0.04s,
      filter 0.22s ease-out 0.04s,
      visibility 0s linear 0s;
  }

  .ws-dropdown-list {
    display: flex;
    flex-direction: column;
    gap: 2px;
    width: 100%;
  }

  .ws-option {
    width: 100%;
    height: 32px;
    padding: 0 12px;
    border: none !important;
    outline: none !important;
    border-radius: 999px;
    background: transparent;
    color: rgba(255, 255, 255, 0.72);
    font-size: 13px;
    font-weight: 500;
    letter-spacing: -0.01em;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    cursor: pointer;
    transition: background-color 0.16s ease, color 0.16s ease, transform 0.14s ease;
  }

  .ws-option:hover {
    background: rgba(255, 255, 255, 0.09);
    color: #ffffff;
  }

  .ws-option:active {
    transform: scale(0.97);
  }

  .ws-option.selected {
    background: rgba(255, 255, 255, 0.16);
    color: #ffffff;
    font-weight: 600;
  }

  .ws-option-badge {
    font-size: 10px;
    font-weight: 600;
    padding: 2px 7px;
    border-radius: 999px;
    background: rgba(255, 255, 255, 0.08);
    color: rgba(255, 255, 255, 0.6);
  }

  .ws-option-check {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    color: #ffffff;
    flex-shrink: 0;
  }

  :global(.light-theme) .ws-pill-btn {
    background: rgba(235, 235, 235, 0.74);
    color: #181818;
  }

  :global(.light-theme) .ws-pill-btn:hover {
    background: rgba(248, 248, 248, 0.88);
  }

  :global(.light-theme) .ws-pill-label {
    color: #181818;
  }

  :global(.light-theme) .ws-pill-chevron {
    color: #666666;
  }

  :global(.light-theme) .ws-dropdown-wrap.is-open .ws-pill-chevron {
    color: #181818;
  }

  :global(.light-theme) .ws-dropdown-panel {
    background: rgba(244, 244, 244, 0.96);
    box-shadow: 0 14px 36px rgba(0, 0, 0, 0.16);
  }

  :global(.light-theme) .ws-option {
    color: rgba(18, 18, 18, 0.72);
  }

  :global(.light-theme) .ws-option:hover {
    background: rgba(0, 0, 0, 0.06);
    color: #121212;
  }

  :global(.light-theme) .ws-option.selected {
    background: rgba(0, 0, 0, 0.12);
    color: #121212;
  }

  :global(.light-theme) .ws-option-badge {
    background: rgba(0, 0, 0, 0.07);
    color: rgba(18, 18, 18, 0.62);
  }

  :global(.light-theme) .ws-option-check {
    color: #121212;
  }

  .ws-creds-panel {
    padding: 4px 20px 18px;
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .ws-creds-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    padding-top: 8px;
    border-top: 1px solid rgba(255, 255, 255, 0.06);
  }

  :global(.light-theme) .ws-creds-head {
    border-top-color: rgba(0, 0, 0, 0.06);
  }

  .ws-creds-title {
    font-size: 12.5px;
    font-weight: 600;
    color: var(--glass-text);
  }

  .ws-creds-status {
    display: flex;
    align-items: center;
    gap: 6px;
  }

  .ws-status-pill {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 3px 10px;
    border-radius: 999px;
    background: var(--glass-card-sub-bg);
    color: var(--glass-text);
    font-size: 11px;
    font-weight: 600;
  }

  .ws-hint-mono {
    font-family: var(--font-mono);
    font-size: 10.5px;
  }

  .ws-check-live {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    color: #ffffff;
    flex-shrink: 0;
  }

  :global(.light-theme) .ws-check-live {
    color: #121212;
  }

  .ws-status-muted {
    font-size: 11px;
    color: var(--glass-text-dim);
  }

  .ws-docs-link {
    border: none;
    background: none;
    color: var(--glass-text-dim);
    font-size: 11.5px;
    font-weight: 600;
    cursor: pointer;
    display: inline-flex;
    align-items: center;
    gap: 4px;
    padding: 2px 6px;
    border-radius: 999px;
    transition: color 0.15s ease, background-color 0.15s ease;
  }

  .ws-docs-link:hover {
    color: var(--glass-text);
    background: var(--glass-card-sub-bg);
  }

  .ws-icon-clear {
    border: none;
    background: transparent;
    color: var(--glass-text-dim);
    width: 24px;
    height: 24px;
    border-radius: 50%;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    cursor: pointer;
    transition: color 0.15s ease, background-color 0.15s ease;
  }

  .ws-icon-clear:hover {
    color: var(--glass-text);
    background: var(--glass-card-sub-bg);
  }

  .ws-input-row {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .ws-input-shell {
    position: relative;
    flex: 1;
    min-width: 0;
    height: 38px;
    display: flex;
    align-items: center;
    background: var(--glass-card-sub-bg);
    border-radius: 999px;
    padding: 0 14px;
    box-sizing: border-box;
    transition: background-color 0.16s ease;
  }

  .ws-input-shell:focus-within {
    background: rgba(255, 255, 255, 0.12);
  }

  :global(.light-theme) .ws-input-shell:focus-within {
    background: rgba(0, 0, 0, 0.08);
  }

  .ws-input-compact {
    height: 34px;
  }

  .ws-pill-input {
    width: 100%;
    border: none;
    outline: none;
    background: transparent;
    color: var(--glass-text);
    font-family: var(--font-mono);
    font-size: 12px;
    padding-right: 26px;
  }

  .ws-pill-input-sm {
    font-size: 11.5px;
  }

  .ws-pill-input::placeholder {
    color: var(--glass-text-dim);
    font-family: var(--font-sans);
  }

  .ws-eye-btn {
    position: absolute;
    right: 10px;
    border: none;
    background: transparent;
    color: var(--glass-text-dim);
    width: 24px;
    height: 24px;
    border-radius: 50%;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    cursor: pointer;
    transition: color 0.15s ease;
  }

  .ws-eye-btn:hover {
    color: var(--glass-text);
  }

  .ws-save-btn {
    height: 38px;
    padding: 0 20px;
    border: none;
    border-radius: 999px;
    background: #ffffff;
    color: #000000;
    font-family: var(--font-sans);
    font-size: 12.5px;
    font-weight: 700;
    cursor: pointer;
    flex-shrink: 0;
    transition:
      transform 0.18s cubic-bezier(0.22, 1, 0.36, 1),
      box-shadow 0.2s ease,
      background-color 0.18s ease,
      color 0.18s ease,
      opacity 0.18s ease;
  }

  .ws-save-btn:hover:not(:disabled) {
    transform: translateY(-1px);
    box-shadow: 0 4px 16px rgba(255, 255, 255, 0.26);
  }

  .ws-save-btn:active:not(:disabled) {
    transform: scale(0.97);
  }

  .ws-save-btn:disabled {
    background: rgba(255, 255, 255, 0.14);
    color: rgba(255, 255, 255, 0.42);
    cursor: default;
    box-shadow: none;
  }

  :global(.light-theme) .ws-save-btn {
    background: #121214;
    color: #ffffff;
  }

  :global(.light-theme) .ws-save-btn:hover:not(:disabled) {
    box-shadow: 0 4px 16px rgba(0, 0, 0, 0.2);
  }

  :global(.light-theme) .ws-save-btn:disabled {
    background: rgba(0, 0, 0, 0.08);
    color: rgba(0, 0, 0, 0.36);
  }

  .ws-test-btn {
    height: 38px;
    padding: 0 15px;
    border: none;
    border-radius: 999px;
    background: var(--glass-card-sub-bg);
    color: var(--glass-text);
    font-family: var(--font-sans);
    font-size: 12px;
    font-weight: 600;
    cursor: pointer;
    flex-shrink: 0;
    transition: background-color 0.16s ease, transform 0.16s ease, opacity 0.16s ease;
  }

  .ws-test-btn:hover:not(:disabled) {
    background: rgba(255, 255, 255, 0.16);
    transform: translateY(-1px);
  }

  :global(.light-theme) .ws-test-btn:hover:not(:disabled) {
    background: rgba(0, 0, 0, 0.12);
  }

  .ws-test-btn:disabled {
    opacity: 0.45;
    cursor: default;
  }

  .ws-token-row {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
  }

  .ws-token-saved-chip {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 4px 10px;
    border-radius: 999px;
    background: var(--glass-card-sub-bg);
    color: var(--glass-text);
    font-size: 11px;
    font-weight: 600;
  }

  .ws-token-hint {
    font-family: var(--font-mono);
    font-size: 10.5px;
    color: var(--glass-text-dim);
  }

  .ws-feedback {
    display: flex;
    align-items: center;
    gap: 7px;
    font-size: 11.5px;
    color: var(--glass-text-dim);
    padding-left: 4px;
  }

  .ws-feedback-err {
    color: var(--danger, #ff6b6b);
  }
</style>
