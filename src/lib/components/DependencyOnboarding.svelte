<script lang="ts">
  import { onMount } from 'svelte';
  import { fade, scale } from 'svelte/transition';
  import { cubicOut } from 'svelte/easing';
  import Icon from './Icon.svelte';
  import {
    dependencyReport,
    isChecking,
    isInstalling,
    onboardingOpen,
    checkDependencies,
    installEngine,
    dismissOnboarding,
    openOnboarding,
  } from '../stores/dependencies';
  import { downloadsOpen } from '../stores/downloads';
  import { sttStore } from '../stores/sttStore.svelte';

  let installLlama = $state(true);
  let installWhisper = $state(false);
  let installError = $state<string | null>(null);
  let isRunningInstall = $state(false);

  onMount(() => {
    if (!$dependencyReport && !$isChecking) {
      checkDependencies();
    }
  });

  const needsLlama = $derived(
    !!$dependencyReport && (!$dependencyReport.installed || $dependencyReport.needs_update)
  );
  const needsWhisper = $derived(!sttStore.hasAnyInstalled);
  const isBusy = $derived($isInstalling || isRunningInstall || !!sttStore.downloads['whisper-small']);
  const selectedCount = $derived(
    (needsLlama && installLlama ? 1 : 0) + (needsWhisper && installWhisper ? 1 : 0)
  );

  async function handlePrimaryAction() {
    if (selectedCount === 0) {
      dismissOnboarding();
      return;
    }
    installError = null;
    isRunningInstall = true;
    try {
      const tasks: Promise<boolean>[] = [];
      if (needsLlama && installLlama) {
        tasks.push(installEngine($dependencyReport?.recommended_backend));
      }
      if (needsWhisper && installWhisper) {
        tasks.push(
          sttStore.downloadModel('whisper-small').then(() => true).catch(() => false)
        );
      }
      const results = await Promise.all(tasks);
      if (results.some(ok => !ok)) {
        installError = 'Download could not complete. Check your connection or retry.';
      } else {
        dismissOnboarding();
      }
    } finally {
      isRunningInstall = false;
    }
  }

  function handleStart() {
    dismissOnboarding();
  }

  function handleMinimize() {
    onboardingOpen.set(false);
  }
</script>

{#if $onboardingOpen}
  <div class="onboard-floating-wrapper" transition:fade={{ duration: 180 }}>
    <div
      class="onboard-panel"
      in:scale={{ start: 0.92, duration: 320, easing: cubicOut }}
      out:scale={{ start: 0.95, duration: 160, easing: cubicOut }}
    >
      <div class="onboard-header">
        <div class="onboard-header-left">
          <div class="onboard-icon-box">
            <Icon name="dependencies" size={18} />
          </div>
          <div class="onboard-title-group">
            <div class="onboard-title-row">
              <h2 class="onboard-title">Setup Dependencies</h2>
            </div>
            <p class="onboard-subtitle">Select components to download for local AI.</p>
          </div>
        </div>

        <button
          type="button"
          class="onboard-close-btn"
          onclick={handleMinimize}
          aria-label="Close panel"
          title="Minimize setup panel"
        >
          <Icon name="close" size={15} />
        </button>
      </div>

      <div class="onboard-body">
        {#if $isChecking && !$dependencyReport}
          <div class="scanning-box">
            <div class="orbit-spinner"></div>
            <div class="scanning-text">
              <span class="scanning-title">Scanning hardware</span>
              <span class="scanning-desc">Detecting GPU, VRAM and runtime compatibility...</span>
            </div>
          </div>
        {:else if $dependencyReport}
          <div class="dep-cards-column">
            {#if needsLlama}
              <label class="dep-card selectable" class:selected={installLlama}>
                <input
                  type="checkbox"
                  class="dep-checkbox"
                  bind:checked={installLlama}
                  disabled={isBusy}
                />
                <div class="dep-icon-wrap">
                  <Icon name="terminal" size={16} />
                </div>
                <div class="dep-card-content">
                  <div class="dep-card-head">
                    <span class="dep-card-title">llama.cpp Engine</span>
                    <span class="dep-status-pill missing">
                      {$dependencyReport.installed ? 'Update' : 'Required'}
                    </span>
                  </div>
                  <div class="dep-card-sub">
                    Local GGUF inference engine · {$dependencyReport.recommended_backend.toUpperCase()} (~120 MB)
                  </div>
                </div>
              </label>
            {/if}

            {#if needsWhisper}
              {@const whisperDl = sttStore.downloads['whisper-small']}
              <label class="dep-card selectable" class:selected={installWhisper}>
                <input
                  type="checkbox"
                  class="dep-checkbox"
                  bind:checked={installWhisper}
                  disabled={isBusy}
                />
                <div class="dep-icon-wrap">
                  <Icon name="mic" size={16} />
                </div>
                <div class="dep-card-content">
                  <div class="dep-card-head">
                    <span class="dep-card-title">Whisper Voice Dictation</span>
                    <span class="dep-status-pill active">Optional</span>
                  </div>
                  <div class="dep-card-sub">
                    {#if whisperDl}
                      Downloading Whisper Small · {Math.round(whisperDl.pct)}%
                    {:else}
                      Optional offline speech-to-text model (Whisper Small · 552 MB).
                    {/if}
                  </div>
                </div>
              </label>
            {/if}

            {#if !needsLlama && !needsWhisper}
              <div class="dep-card ready">
                <div class="dep-icon-wrap">
                  <Icon name="check" size={16} />
                </div>
                <div class="dep-card-content">
                  <div class="dep-card-head">
                    <span class="dep-card-title">All components ready</span>
                    <span class="dep-status-pill active">Ready</span>
                  </div>
                  <div class="dep-card-sub">
                    Local inference and voice models are installed.
                  </div>
                </div>
              </div>
            {/if}
          </div>

          {#if installError}
            <div class="dep-error-box" transition:fade>
              <Icon name="alert" size={15} />
              <span>{installError}</span>
            </div>
          {/if}
        {/if}
      </div>

      <div class="onboard-footer">
        {#if isBusy}
          <div class="onboard-installing-bar">
            <div class="mini-spinner"></div>
            <span>Downloading components... Track in Downloads</span>
            <button type="button" class="onboard-view-dl-btn" onclick={() => downloadsOpen.set(true)}>
              Downloads
            </button>
          </div>
        {:else}
          <div class="onboard-actions-row">
            <button type="button" class="onboard-btn-secondary" onclick={handleStart}>
              Skip for now
            </button>
            <button type="button" class="onboard-btn-primary" onclick={handlePrimaryAction}>
              {#if selectedCount > 0}
                Install ({selectedCount})
              {:else}
                Continue
              {/if}
            </button>
          </div>
        {/if}
      </div>
    </div>
  </div>
{/if}

<style>
  .onboard-floating-wrapper {
    position: fixed;
    inset: 0;
    pointer-events: none;
    z-index: 10000;
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 18px;
  }

  .onboard-panel {
    pointer-events: auto;
    position: relative;
    width: 100%;
    max-width: 420px;
    background: var(--glass-card-bg, rgba(32, 32, 32, 0.86));
    backdrop-filter: blur(28px);
    -webkit-backdrop-filter: blur(28px);
    border: none !important;
    border-radius: 22px;
    box-shadow: 0 24px 64px rgba(0, 0, 0, 0.65);
    overflow: hidden;
    display: flex;
    flex-direction: column;
  }

  .onboard-header {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 12px;
    padding: 16px 18px 10px;
  }

  .onboard-header-left {
    display: flex;
    align-items: center;
    gap: 11px;
  }

  .onboard-icon-box {
    width: 36px;
    height: 36px;
    border-radius: 11px;
    background: var(--glass-card-sub-bg, rgba(255, 255, 255, 0.08));
    border: none !important;
    display: flex;
    align-items: center;
    justify-content: center;
    color: var(--glass-text, #ffffff);
    flex-shrink: 0;
  }

  .onboard-title-group {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .onboard-title-row {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
  }

  .onboard-title {
    margin: 0;
    font-size: 15.5px;
    font-weight: 700;
    color: var(--glass-text, #ffffff);
    letter-spacing: -0.01em;
  }

  .onboard-subtitle {
    margin: 0;
    font-size: 11.5px;
    color: var(--glass-text-dim, rgba(255, 255, 255, 0.72));
  }

  .onboard-close-btn {
    width: 28px;
    height: 28px;
    border-radius: 50%;
    background: var(--glass-card-sub-bg, rgba(255, 255, 255, 0.08));
    border: none !important;
    color: var(--glass-text, #ffffff);
    cursor: pointer;
    display: flex;
    align-items: center;
    justify-content: center;
    transition: all 0.15s ease;
    flex-shrink: 0;
  }

  .onboard-close-btn:hover {
    background: #242424;
    color: #ffffff;
  }

  .onboard-body {
    padding: 4px 18px 14px;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .scanning-box {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    padding: 24px 12px;
    gap: 12px;
    text-align: center;
  }

  .orbit-spinner {
    width: 28px;
    height: 28px;
    border-radius: 50%;
    border: 2px solid #222222;
    border-top-color: #ffffff;
    animation: spin 0.8s linear infinite;
  }

  @keyframes spin {
    100% { transform: rotate(360deg); }
  }

  .scanning-text {
    display: flex;
    flex-direction: column;
    gap: 3px;
  }

  .scanning-title {
    font-size: 13px;
    font-weight: 600;
    color: var(--glass-text, #ffffff);
  }

  .scanning-desc {
    font-size: 11.5px;
    color: var(--glass-text-dim, rgba(255, 255, 255, 0.72));
  }

  .dep-cards-column {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .dep-card {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 10px 12px;
    border-radius: 14px;
    background: var(--glass-card-sub-bg, rgba(255, 255, 255, 0.06));
    border: 1px solid var(--glass-divider, rgba(255, 255, 255, 0.07)) !important;
    transition: background 0.15s ease;
  }

  .dep-card:hover {
    background: var(--glass-card-hover, rgba(255, 255, 255, 0.1));
  }

  .dep-card.ready {
    background: var(--glass-card-sub-bg, rgba(255, 255, 255, 0.06));
    border: 1px solid var(--glass-divider, rgba(255, 255, 255, 0.07)) !important;
  }

  .dep-icon-wrap {
    width: 32px;
    height: 32px;
    border-radius: 9px;
    background: var(--glass-card-sub-bg, rgba(255, 255, 255, 0.08));
    border: none !important;
    display: flex;
    align-items: center;
    justify-content: center;
    color: var(--glass-text, #ffffff);
    flex-shrink: 0;
  }

  .dep-card-content {
    flex: 1;
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }

  .dep-card-head {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 6px;
  }

  .dep-card-title {
    font-size: 12.5px;
    font-weight: 600;
    color: var(--glass-text, #ffffff);
  }

  .dep-status-pill {
    font-size: 9.5px;
    font-weight: 600;
    padding: 2px 6px;
    border-radius: 6px;
    text-transform: uppercase;
    letter-spacing: 0.03em;
    flex-shrink: 0;
    white-space: nowrap;
  }

  .dep-status-pill.active,
  .dep-status-pill.warning,
  .dep-status-pill.missing {
    background: var(--glass-card-sub-bg, rgba(255, 255, 255, 0.1));
    color: var(--glass-text, #ffffff);
  }

  .dep-card-sub {
    font-size: 11px;
    color: var(--glass-text-dim, rgba(255, 255, 255, 0.72));
    line-height: 1.3;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .dep-card-action {
    flex-shrink: 0;
    display: flex;
    align-items: center;
  }

  .dep-check-badge {
    width: 24px;
    height: 24px;
    border-radius: 50%;
    background: var(--glass-card-sub-bg, rgba(255, 255, 255, 0.08));
    color: var(--glass-text, #ffffff);
    display: flex;
    align-items: center;
    justify-content: center;
  }

  .dep-btn-install {
    border: none !important;
    border-radius: 999px;
    padding: 5px 12px;
    font-size: 11px;
    font-weight: 600;
    background: #ffffff;
    color: #000000;
    cursor: pointer;
    transition: all 0.15s ease;
    white-space: nowrap;
  }

  .dep-btn-install:hover {
    opacity: 0.9;
  }

  .mini-spinner {
    width: 18px;
    height: 18px;
    border-radius: 50%;
    border: 2px solid #282828;
    border-top-color: #ffffff;
    animation: spin 0.8s linear infinite;
  }

  .dep-error-box {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 10px 14px;
    border-radius: 12px;
    background: #1c1414;
    color: #e06060;
    font-size: 12px;
  }

  .onboard-footer {
    padding: 12px 18px 16px;
    background: transparent;
    border-top: 1px solid var(--glass-divider, rgba(255, 255, 255, 0.07));
  }

  .onboard-btn-start {
    width: 100%;
    height: 40px;
    border: none !important;
    border-radius: 999px;
    background: #ffffff;
    color: #000000;
    font-size: 13.5px;
    font-weight: 800;
    letter-spacing: 0.04em;
    cursor: pointer;
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 8px;
    transition: transform 0.15s ease;
  }

  .onboard-btn-start:hover {
    transform: scale(1.02);
  }

  .onboard-installing-bar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    color: #888888;
    font-size: 12.5px;
  }

  .onboard-view-dl-btn {
    border: none !important;
    border-radius: 999px;
    background: #242424;
    color: #ffffff;
    padding: 6px 12px;
    font-size: 11.5px;
    font-weight: 600;
    cursor: pointer;
    transition: background 0.15s ease;
  }

  .onboard-view-dl-btn:hover {
    background: #303030;
  }

  .onboard-actions-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
  }

  .onboard-btn-secondary {
    border: none !important;
    background: transparent;
    color: #777777;
    font-size: 12.5px;
    cursor: pointer;
    padding: 8px 12px;
    border-radius: 8px;
    transition: color 0.15s ease;
  }

  .onboard-btn-secondary:hover {
    color: #ffffff;
  }

  .onboard-btn-primary {
    border: none !important;
    border-radius: 999px;
    background: #ffffff;
    color: #000000;
    font-size: 12.5px;
    font-weight: 600;
    padding: 8px 20px;
    cursor: pointer;
    transition: all 0.15s ease;
  }

  .onboard-btn-primary:hover {
    opacity: 0.9;
  }

  :global(.light-theme) .onboard-btn-start,
  :global(.light-theme) .onboard-btn-primary,
  :global(.light-theme) .dep-btn-install {
    background: #121214;
    color: #ffffff;
  }

  .confirm-card-overlay {
    position: absolute;
    inset: 0;
    background: rgba(8, 8, 8, 0.95);
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 24px;
    z-index: 100;
  }

  .confirm-card {
    background: #141414;
    border: none !important;
    border-radius: 20px;
    padding: 22px;
    max-width: 420px;
    width: 100%;
    display: flex;
    flex-direction: column;
    gap: 12px;
    box-shadow: 0 16px 40px rgba(0, 0, 0, 0.9);
  }

  .confirm-head {
    display: flex;
    align-items: center;
    gap: 10px;
    color: #ffffff;
  }

  .confirm-head h3 {
    margin: 0;
    font-size: 16px;
    font-weight: 700;
  }

  .confirm-text {
    margin: 0;
    font-size: 12.5px;
    color: #a0a0a0;
    line-height: 1.45;
  }

  .confirm-text code {
    background: #202020;
    color: #ffffff;
    padding: 2px 6px;
    border-radius: 4px;
    font-family: var(--font-mono);
  }

  .confirm-sub {
    margin: 0;
    font-size: 11.5px;
    color: #666666;
  }

  .confirm-buttons {
    display: flex;
    justify-content: flex-end;
    gap: 10px;
    margin-top: 6px;
  }

  .confirm-btn {
    border: none !important;
    border-radius: 999px;
    padding: 7px 16px;
    font-size: 12px;
    font-weight: 600;
    cursor: pointer;
    transition: all 0.15s ease;
  }

  .confirm-btn.cancel {
    background: #222222;
    color: #888888;
  }

  .confirm-btn.cancel:hover {
    background: #303030;
    color: #ffffff;
  }

  .confirm-btn.ok {
    background: #ffffff;
    color: #000000;
  }

  .confirm-btn.ok:hover {
    transform: scale(1.03);
  }

  .onboard-floating-widget {
    position: fixed;
    bottom: 24px;
    right: 24px;
    z-index: 999;
  }

  .floating-pill {
    border: none !important;
    border-radius: 999px;
    background: #141414;
    color: #ffffff;
    padding: 9px 16px;
    font-size: 12px;
    font-weight: 600;
    display: inline-flex;
    align-items: center;
    gap: 8px;
    cursor: pointer;
    box-shadow: 0 8px 24px rgba(0, 0, 0, 0.8);
    transition: all 0.2s cubic-bezier(0.2, 0.8, 0.2, 1);
  }

  .floating-pill:hover {
    background: #202020;
    transform: translateY(-2px);
    box-shadow: 0 12px 28px rgba(0, 0, 0, 0.9);
  }
</style>
