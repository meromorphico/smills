<script lang="ts">
  import { onMount } from 'svelte';
  import {
    appConfig,
    setModelHubProvider,
    setModelScopeBaseUrl,
  } from '../../stores/config';
  import type { ModelHubProvider, ModelScopeBaseUrl } from '../../types';
  import Icon from '../Icon.svelte';
  import ProviderIcon from '../ProviderIcon.svelte';

  interface HubProviderOption {
    id: ModelHubProvider;
    label: string;
  }

  const HUB_PROVIDERS: HubProviderOption[] = [
    { id: 'huggingface', label: 'Hugging Face' },
    { id: 'modelscope', label: 'ModelScope' },
  ];

  const activeProvider = $derived<ModelHubProvider>(
    $appConfig.model_hub_provider ?? 'huggingface',
  );
  const activeBaseUrl = $derived<ModelScopeBaseUrl>(
    $appConfig.modelscope_base_url ?? 'https://www.modelscope.ai',
  );
  const activeMeta = $derived(
    HUB_PROVIDERS.find(p => p.id === activeProvider) ?? HUB_PROVIDERS[0],
  );

  let dropdownOpen = $state(false);
  let dropdownWrapEl = $state<HTMLElement | null>(null);

  onMount(() => {
    const handleOutsideClick = (e: MouseEvent) => {
      if (!dropdownOpen) return;
      const target = e.target as Node | null;
      if (dropdownWrapEl && target && !dropdownWrapEl.contains(target)) {
        dropdownOpen = false;
      }
    };

    const handleEscape = (e: KeyboardEvent) => {
      if (e.key === 'Escape' && dropdownOpen) {
        e.preventDefault();
        e.stopPropagation();
        dropdownOpen = false;
      }
    };

    window.addEventListener('click', handleOutsideClick);
    window.addEventListener('keydown', handleEscape, true);

    return () => {
      window.removeEventListener('click', handleOutsideClick);
      window.removeEventListener('keydown', handleEscape, true);
    };
  });

  function toggleDropdown(e: MouseEvent) {
    e.stopPropagation();
    dropdownOpen = !dropdownOpen;
  }

  function selectProvider(id: ModelHubProvider) {
    dropdownOpen = false;
    setModelHubProvider(id);
  }

  function selectMirror(url: ModelScopeBaseUrl) {
    setModelScopeBaseUrl(url);
  }
</script>

<section class="md-card-panel" class:is-elevated={dropdownOpen} style="animation-delay: 70ms">
  <div class="md-card-row">
    <div class="md-row-info">
      <span class="md-row-label">Model Downloader</span>
      <span class="md-row-sublabel">
        You can change your model download provider. If Hugging Face isn't working well for you, simply switch to ModelScope!
      </span>
    </div>

    <div
      class="md-dropdown-wrap"
      class:is-open={dropdownOpen}
      bind:this={dropdownWrapEl}
    >
      <button
        type="button"
        class="md-pill-btn"
        aria-expanded={dropdownOpen}
        aria-haspopup="listbox"
        aria-label="Model download provider"
        onclick={toggleDropdown}
      >
        <span class="md-pill-left">
          <ProviderIcon provider={activeProvider} size={15} />
          <span class="md-pill-label">{activeMeta.label}</span>
        </span>
        <svg
          class="md-pill-chevron"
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
        class="md-dropdown-panel"
        role="listbox"
        aria-label="Model download provider"
        aria-hidden={!dropdownOpen}
        inert={!dropdownOpen}
      >
        <div class="md-dropdown-list">
          {#each HUB_PROVIDERS as item (item.id)}
            <button
              type="button"
              role="option"
              aria-selected={activeProvider === item.id}
              class="md-option"
              class:selected={activeProvider === item.id}
              onclick={() => selectProvider(item.id)}
            >
              <span class="md-option-left">
                <ProviderIcon provider={item.id} size={15} />
                <span class="md-option-name">{item.label}</span>
              </span>
              {#if activeProvider === item.id}
                <span class="md-option-check" title="Selected">
                  <Icon name="check" size={13} strokeWidth={2.5} />
                </span>
              {/if}
            </button>
          {/each}
        </div>
      </div>
    </div>
  </div>

  <div
    class="md-collapse"
    class:open={activeProvider === 'modelscope'}
    inert={activeProvider !== 'modelscope'}
  >
    <div class="md-collapse-inner">
      <div class="md-mirror-row">
        <div class="md-row-info">
          <span class="md-mirror-label">ModelScope Endpoint</span>
          <span class="md-mirror-sub">Choose Global (.ai) or Mainland China CDN (.cn)</span>
        </div>
        <div class="md-mirror-seg" class:alt={activeBaseUrl === 'https://modelscope.cn'} role="group" aria-label="ModelScope endpoint">
          <span class="md-mirror-knob" aria-hidden="true"></span>
          <button
            type="button"
            class="md-mirror-opt"
            class:active={activeBaseUrl === 'https://www.modelscope.ai'}
            onclick={() => selectMirror('https://www.modelscope.ai')}
          >Global (.ai)</button>
          <button
            type="button"
            class="md-mirror-opt"
            class:active={activeBaseUrl === 'https://modelscope.cn'}
            onclick={() => selectMirror('https://modelscope.cn')}
          >China (.cn)</button>
        </div>
      </div>
    </div>
  </div>
</section>

<style>
  .md-card-panel {
    background: var(--glass-card-bg);
    backdrop-filter: blur(22px);
    -webkit-backdrop-filter: blur(22px);
    border: none !important;
    outline: none !important;
    border-radius: 20px !important;
    overflow: visible;
    position: relative;
    z-index: 2;
    width: 100%;
    box-sizing: border-box;
    box-shadow: none !important;
    transition: background 0.2s ease;
    animation: settings-card-in 0.5s var(--ease) both;
  }

  .md-card-panel.is-elevated {
    z-index: 220 !important;
  }

  .md-card-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 10px 16px;
    gap: 14px;
    position: relative;
    z-index: 2;
  }

  .md-row-info {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }

  .md-row-label {
    font-size: 13.5px;
    font-weight: 600;
    color: var(--glass-text);
    letter-spacing: -0.15px;
  }

  .md-row-sublabel {
    font-size: 11.5px;
    color: var(--glass-text-dim);
    line-height: 1.4;
  }

  .md-dropdown-wrap {
    position: relative;
    min-width: 164px;
    height: 36px;
    flex-shrink: 0;
    z-index: 230;
  }

  .md-pill-btn {
    position: relative;
    z-index: 2;
    min-width: 164px;
    height: 36px;
    padding: 0 14px 0 13px;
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
    --hf-hand-fill: #292929;
    transition: background-color 0.18s ease, transform 0.16s ease;
    box-shadow: none !important;
  }

  .md-pill-btn:hover {
    background: rgba(68, 68, 68, 0.62);
  }

  .md-pill-btn:active {
    transform: scale(0.975);
  }

  .md-pill-left {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
  }

  .md-pill-label {
    font-size: 13.5px;
    font-weight: 500;
    letter-spacing: -0.01em;
    color: #f4f4f5;
    white-space: nowrap;
  }

  .md-pill-chevron {
    margin-left: auto;
    flex-shrink: 0;
    color: #9e9ea6;
    transform: rotate(0deg);
    transition: transform 0.38s cubic-bezier(0.32, 1.32, 0.56, 1), color 0.18s ease;
  }

  .md-dropdown-wrap.is-open .md-pill-chevron {
    transform: rotate(180deg);
    color: #e4e4e7;
  }

  .md-dropdown-panel {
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
    --hf-hand-fill: #181818;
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

  .md-dropdown-wrap.is-open .md-dropdown-panel {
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

  .md-dropdown-list {
    display: flex;
    flex-direction: column;
    gap: 2px;
    width: 100%;
  }

  .md-option {
    width: 100%;
    height: 34px;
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

  .md-option:hover {
    background: rgba(255, 255, 255, 0.09);
    color: #ffffff;
  }

  .md-option:active {
    transform: scale(0.97);
  }

  .md-option.selected {
    background: rgba(255, 255, 255, 0.16);
    color: #ffffff;
    font-weight: 600;
  }

  .md-option-left {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
  }

  .md-option-check {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    color: #ffffff;
    flex-shrink: 0;
  }

  .md-collapse {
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

  .md-collapse.open {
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

  .md-collapse-inner {
    min-height: 0;
    overflow: hidden;
  }

  .md-mirror-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    padding: 8px 16px 12px;
    border-top: 1px solid rgba(255, 255, 255, 0.06);
  }

  .md-mirror-label {
    font-size: 12.5px;
    font-weight: 600;
    color: var(--glass-text);
  }

  .md-mirror-sub {
    font-size: 11px;
    color: var(--glass-text-dim);
  }

  .md-mirror-seg {
    position: relative;
    display: inline-flex;
    padding: 3px;
    border-radius: 999px;
    background: rgba(255, 255, 255, 0.07);
    isolation: isolate;
    flex-shrink: 0;
  }

  .md-mirror-knob {
    position: absolute;
    top: 3px;
    bottom: 3px;
    left: 3px;
    width: calc(50% - 3px);
    border-radius: 999px;
    background: #fff;
    transition: transform 0.3s cubic-bezier(0.34, 1.3, 0.5, 1);
    z-index: 0;
  }

  .md-mirror-seg.alt .md-mirror-knob {
    transform: translateX(100%);
  }

  .md-mirror-opt {
    position: relative;
    z-index: 1;
    min-width: 78px;
    padding: 4px 10px;
    border: none;
    background: none;
    border-radius: 999px;
    font-family: var(--font-sans);
    font-size: 11px;
    font-weight: 700;
    text-align: center;
    color: var(--text-faint);
    cursor: pointer;
    transition: color 0.2s ease;
    white-space: nowrap;
  }

  .md-mirror-opt.active {
    color: #000;
  }

  :global(.light-theme) .md-pill-btn {
    background: rgba(235, 235, 235, 0.74);
    color: #181818;
    --hf-hand-fill: #ebebeb;
  }

  :global(.light-theme) .md-pill-btn:hover {
    background: rgba(248, 248, 248, 0.88);
  }

  :global(.light-theme) .md-pill-label {
    color: #181818;
  }

  :global(.light-theme) .md-pill-chevron {
    color: #666666;
  }

  :global(.light-theme) .md-dropdown-wrap.is-open .md-pill-chevron {
    color: #181818;
  }

  :global(.light-theme) .md-dropdown-panel {
    background: rgba(244, 244, 244, 0.96);
    box-shadow: 0 14px 36px rgba(0, 0, 0, 0.16);
    --hf-hand-fill: #f4f4f4;
  }

  :global(.light-theme) .md-option {
    color: rgba(18, 18, 18, 0.72);
  }

  :global(.light-theme) .md-option:hover {
    background: rgba(0, 0, 0, 0.06);
    color: #121212;
  }

  :global(.light-theme) .md-option.selected {
    background: rgba(0, 0, 0, 0.12);
    color: #121212;
  }

  :global(.light-theme) .md-option-check {
    color: #121212;
  }

  :global(.light-theme) .md-mirror-row {
    border-top-color: rgba(0, 0, 0, 0.06);
  }

  :global(.light-theme) .md-mirror-seg {
    background: rgba(0, 0, 0, 0.07);
  }

  :global(.light-theme) .md-mirror-knob {
    background: #121214;
  }

  :global(.light-theme) .md-mirror-opt.active {
    color: #ffffff;
  }
</style>
