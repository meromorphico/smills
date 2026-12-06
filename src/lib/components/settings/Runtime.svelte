<script lang="ts">
  import { onMount } from 'svelte';
  import { slide } from 'svelte/transition';
  import { cubicOut } from 'svelte/easing';
  import {
    runtimeApi,
    formatBytes,
    type RuntimeOverview,
    type UpdateChannel,
    type RuntimeProgressEvent,
  } from '../../services/runtime';
  import {
    appUpdater,
    CURRENT_APP_VERSION,
    checkForAppUpdate,
    startAppUpdateDownload,
    setAutoCheckAppUpdates,
    showAppUpdateNotch,
    formatDisplayVersion,
  } from '../../stores/appUpdater';
  import { dependencyReport, checkDependencies, installEngine } from '../../stores/dependencies';
  import { sttStore } from '../../stores/sttStore.svelte';
  import { STT_MODELS } from '../../stores/sttModels';
  import Icon from '../Icon.svelte';
  import SttModelPopover from '../SttModelPopover.svelte';

  let overview = $state<RuntimeOverview | null>(null);
  let loading = $state(true);
  let refreshing = $state(false);
  let manageOpen = $state(false);
  let progress = $state<RuntimeProgressEvent | null>(null);
  let busyKey = $state<string | null>(null);
  let error = $state<string | null>(null);
  let whisperPopoverOpen = $state(false);
  let whisperBtnEl = $state<HTMLButtonElement | null>(null);
  let whisperPopoverPos = $state<{ top: number; right: number } | null>(null);

  function toggleWhisperPopover() {
    if (whisperPopoverOpen) {
      whisperPopoverOpen = false;
      return;
    }
    if (whisperBtnEl) {
      const rect = whisperBtnEl.getBoundingClientRect();
      whisperPopoverPos = {
        top: Math.round(rect.bottom + 8),
        right: Math.max(12, Math.round(window.innerWidth - rect.right)),
      };
    }
    whisperPopoverOpen = true;
  }

  const activeRuntime = $derived(overview?.installed.find(r => r.is_active));
  const isNightly = $derived(overview?.state.channel === 'nightly');
  const autoUpdateOn = $derived(overview?.state.auto_update ?? true);

  const channelReleases = $derived.by(() => {
    const ov = overview;
    if (!ov) return [];
    const byChannel = ov.catalog.filter(c => c.channel === ov.state.channel);
    return byChannel.length > 0 ? byChannel : ov.catalog;
  });

  const latestRelease = $derived(channelReleases[0]);
  const compatibleBackends = $derived(
    latestRelease ? latestRelease.backends.filter(b => b.compatible) : []
  );

  const hasLlamaUpdate = $derived(Boolean($dependencyReport?.needs_update));
  const appUpdate = $derived($appUpdater.appUpdate);

  const selectedWhisper = $derived(
    sttStore.activeModel ?? STT_MODELS[0]
  );
  const whisperCachedCount = $derived(
    Object.values(sttStore.installedModels).filter(Boolean).length
  );
  const whisperReady = $derived(
    Boolean(sttStore.installedModels[selectedWhisper.id])
  );

  async function loadOverview(force = false) {
    try {
      if (force) refreshing = true;
      else loading = true;
      error = null;
      overview = await runtimeApi.getOverview(force);
    } catch (e) {
      error = String(e || 'Failed to load runtime overview');
    } finally {
      loading = false;
      refreshing = false;
    }
  }

  async function handleCheckApp() {
    await checkForAppUpdate({ manual: true });
  }

  async function handleCheckAll() {
    refreshing = true;
    try {
      await Promise.all([
        loadOverview(true),
        checkDependencies(false),
        checkForAppUpdate({ manual: false }),
      ]);
    } finally {
      refreshing = false;
    }
  }

  async function handleUpdateEngine() {
    await installEngine($dependencyReport?.recommended_backend);
    await loadOverview(true);
  }

  async function handleChannelChange(channel: UpdateChannel) {
    if (!overview || overview.state.channel === channel) return;
    busyKey = 'channel';
    try {
      await runtimeApi.updateSettings({ channel, autoUpdate: autoUpdateOn });
      await loadOverview(true);
    } finally {
      busyKey = null;
    }
  }

  async function handleAutoUpdateToggle() {
    if (!overview) return;
    busyKey = 'autoupdate';
    try {
      await runtimeApi.updateSettings({ channel: overview.state.channel, autoUpdate: !autoUpdateOn });
      await loadOverview(false);
    } finally {
      busyKey = null;
    }
  }

  async function handleInstallBackend(backendId: string) {
    if (!latestRelease) return;
    busyKey = backendId;
    error = null;
    let unlisten: (() => void) | null = null;
    try {
      unlisten = await runtimeApi.onProgress((ev) => {
        progress = ev;
      });
      await runtimeApi.installRuntime({ releaseId: latestRelease.release_id, backendId, activate: true });
      await Promise.all([loadOverview(false), checkDependencies(true)]);
    } catch (e) {
      error = String(e || 'Installation failed');
    } finally {
      unlisten?.();
      busyKey = null;
      progress = null;
    }
  }

  async function handleSelectInstalled(runtimeId: string) {
    busyKey = runtimeId;
    try {
      await runtimeApi.selectRuntime(runtimeId);
      await Promise.all([loadOverview(false), checkDependencies(true)]);
    } finally {
      busyKey = null;
    }
  }

  async function handleRemoveInstalled(runtimeId: string) {
    busyKey = runtimeId;
    try {
      await runtimeApi.removeRuntime(runtimeId);
      await Promise.all([loadOverview(false), checkDependencies(true)]);
    } finally {
      busyKey = null;
    }
  }

  onMount(() => {
    void loadOverview(false);
    void checkDependencies(true);
  });
</script>

<svelte:window
  onkeydown={(e) => {
    if (e.key === 'Escape' && whisperPopoverOpen) whisperPopoverOpen = false;
  }}
  onclick={(e) => {
    if (!whisperPopoverOpen) return;
    const target = e.target as HTMLElement | null;
    if (target?.closest('[data-stt-popover]') || target?.closest('[data-whisper-trigger]')) return;
    whisperPopoverOpen = false;
  }}
/>

<div class="dep-hw-wrap">
  <div class="dep-hw-grid">
    <div class="dep-hw-card">
      <div class="dep-hw-head">
        <div class="dep-hw-title-group">
          <span class="dep-hw-icon"><Icon name="dependencies" size={14} /></span>
          <span class="dep-hw-title">Smills</span>
          <span class="dep-hw-chip">{formatDisplayVersion(CURRENT_APP_VERSION)}</span>
        </div>
        <div class="dep-hw-actions">
          {#if appUpdate}
            <button
              type="button"
              class="dep-hw-pill primary"
              disabled={$appUpdater.appPhase === 'downloading' || $appUpdater.appPhase === 'installing'}
              onclick={() => void startAppUpdateDownload()}
            >
              {$appUpdater.appPhase === 'downloading' ? `${$appUpdater.appProgressPct}%` : 'Update'}
            </button>
          {:else}
            <button
              type="button"
              class="dep-hw-pill ghost"
              disabled={$appUpdater.checkingApp}
              onclick={handleCheckApp}
            >
              {$appUpdater.checkingApp ? 'Checking...' : 'Check'}
            </button>
          {/if}
        </div>
      </div>

      <div class="dep-hw-subcard">
        <div class="dep-hw-kv">
          <div class="dep-hw-inline-status">
            <span class="dep-hw-val">
              {#if appUpdate}
                {formatDisplayVersion(appUpdate.version)} ready
              {:else}
                Up to date
              {/if}
            </span>
            {#if appUpdate}
              <button
                type="button"
                class="dep-hw-link"
                onclick={() => showAppUpdateNotch({ expandNotes: true })}
              >
                What's new
              </button>
            {/if}
          </div>
          <div class="dep-hw-foot-right">
            <span class="dep-hw-foot-label">Auto</span>
            <button
              type="button"
              class="dep-hw-switch"
              class:on={$appUpdater.autoCheckEnabled}
              role="switch"
              aria-checked={$appUpdater.autoCheckEnabled}
              aria-label="Auto-check app updates"
              onclick={() => setAutoCheckAppUpdates(!$appUpdater.autoCheckEnabled)}
            >
              <span class="dep-hw-switch-thumb"></span>
            </button>
          </div>
        </div>
      </div>
    </div>

    <div class="dep-hw-card">
      <div class="dep-hw-head">
        <div class="dep-hw-title-group">
          <span class="dep-hw-icon"><Icon name="mic" size={14} /></span>
          <span class="dep-hw-title">Whisper</span>
          <span class="dep-hw-chip">{whisperCachedCount} cached</span>
        </div>
        <button
          type="button"
          class="dep-hw-pill ghost"
          data-whisper-trigger="true"
          bind:this={whisperBtnEl}
          onclick={toggleWhisperPopover}
        >
          Models
        </button>
      </div>

      <div class="dep-hw-subcard">
        <div class="dep-hw-kv">
          <span class="dep-hw-val">{selectedWhisper.name}</span>
          <span class="dep-hw-dim">{whisperReady ? 'Ready' : 'Not downloaded'}</span>
        </div>
        <div class="dep-hw-kv">
          <span class="dep-hw-dim">{selectedWhisper.compute}</span>
          <span class="dep-hw-dim">{selectedWhisper.sizeLabel}</span>
        </div>
      </div>
    </div>

    <div class="dep-hw-card span-2">
      <div class="dep-hw-head">
        <div class="dep-hw-title-group">
          <span class="dep-hw-icon"><Icon name="cpu" size={16} /></span>
          <span class="dep-hw-title">llama.cpp</span>
        </div>

        <div class="dep-hw-head-right">
          <div class="dep-hw-seg">
            <button
              type="button"
              class:active={!isNightly}
              disabled={busyKey === 'channel'}
              onclick={() => handleChannelChange('stable')}
            >
              Stable
            </button>
            <button
              type="button"
              class:active={isNightly}
              disabled={busyKey === 'channel'}
              onclick={() => handleChannelChange('nightly')}
            >
              Nightly
            </button>
          </div>

          {#if !activeRuntime}
            <button type="button" class="dep-hw-pill primary" onclick={handleUpdateEngine}>
              Install
            </button>
          {:else if hasLlamaUpdate}
            <button type="button" class="dep-hw-pill primary" onclick={handleUpdateEngine}>
              Update
            </button>
          {/if}
        </div>
      </div>

      <p class="dep-hw-sub">Local inference engine for text &amp; vision models</p>

      <div class="dep-hw-stats-3">
        <div class="dep-hw-subcard compact">
          <span class="dep-hw-label">INSTALLED</span>
          <span class="dep-hw-val">
            {#if loading}
              Loading...
            {:else if activeRuntime}
              {activeRuntime.build_number}
            {:else}
              Not installed
            {/if}
          </span>
        </div>

        <div class="dep-hw-subcard compact">
          <span class="dep-hw-label">LATEST</span>
          <span class="dep-hw-val">
            {#if latestRelease}
              {latestRelease.build_number}
            {:else}
              Up to date
            {/if}
          </span>
        </div>
      </div>

      {#if progress}
        <div class="dep-hw-subcard">
          <div class="dep-hw-prog-meta">
            <span>{progress.stage.replace('_', ' ')}</span>
            <span>{Math.round(progress.percent)}% · {formatBytes(progress.downloaded)} / {formatBytes(progress.total)}</span>
          </div>
          <div class="dep-hw-bar-track">
            <div class="dep-hw-bar-fill" style="width: {Math.min(100, progress.percent)}%"></div>
          </div>
        </div>
      {/if}

      <div class="dep-hw-foot-row">
        <div class="dep-hw-actions">
          <button type="button" class="dep-hw-pill ghost" onclick={() => runtimeApi.openFolder()}>
            <Icon name="folder" size={12} />
            <span>Open Folder</span>
          </button>
          <button type="button" class="dep-hw-pill ghost" onclick={() => (manageOpen = !manageOpen)}>
            <span>Manage</span>
          </button>
        </div>

        <button type="button" class="dep-hw-pill ghost" disabled={refreshing} onclick={handleCheckAll}>
          {refreshing ? 'Checking...' : 'Check Updates'}
        </button>
      </div>

      {#if manageOpen}
        <div class="dep-hw-subcard" transition:slide={{ duration: 200, easing: cubicOut }}>
          <div class="dep-hw-foot-row">
            <span class="dep-hw-foot-label">Auto-update runtime</span>
            <button
              type="button"
              class="dep-hw-switch"
              class:on={autoUpdateOn}
              role="switch"
              aria-checked={autoUpdateOn}
              aria-label="Auto-update runtime"
              disabled={busyKey === 'autoupdate'}
              onclick={handleAutoUpdateToggle}
            >
              <span class="dep-hw-switch-thumb"></span>
            </button>
          </div>

          {#if compatibleBackends.length > 0}
            <div class="dep-hw-manage-block">
              <span class="dep-hw-label">INSTALL / SWITCH BACKEND ({latestRelease?.build_number})</span>
              <div class="dep-hw-chips">
                {#each compatibleBackends as backend}
                  {@const isCurrent = activeRuntime?.backend_id === backend.backend_id && activeRuntime?.build_number === latestRelease?.build_number}
                  <button
                    type="button"
                    class="dep-hw-pill ghost"
                    class:active-chip={isCurrent}
                    disabled={busyKey !== null || isCurrent}
                    onclick={() => handleInstallBackend(backend.backend_id)}
                  >
                    <span>{backend.display_name}</span>
                    {#if backend.total_download_size > 0}
                      <span class="dep-hw-dim">{formatBytes(backend.total_download_size)}</span>
                    {/if}
                  </button>
                {/each}
              </div>
            </div>
          {/if}

          {#if error}
            <p class="dep-hw-sub">{error}</p>
          {/if}
        </div>
      {/if}
    </div>
  </div>

  <SttModelPopover
    open={whisperPopoverOpen}
    onClose={() => (whisperPopoverOpen = false)}
    fixedPos={whisperPopoverPos}
  />
</div>

<style>
  .dep-hw-wrap {
    max-width: 650px;
    width: 100%;
    padding-bottom: 12px;
  }

  .dep-hw-grid {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 10px;
  }

  .dep-hw-card {
    background: var(--glass-card-bg, rgba(255, 255, 255, 0.04));
    border-radius: 20px;
    padding: 13px 15px;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .dep-hw-card.span-2 {
    grid-column: span 2;
  }

  :global(:root[data-theme='light']) .dep-hw-card {
    background: rgba(0, 0, 0, 0.035);
  }

  .dep-hw-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
  }

  .dep-hw-title-group {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .dep-hw-icon {
    width: 28px;
    height: 28px;
    border-radius: 8px;
    background: rgba(255, 255, 255, 0.06);
    display: inline-flex;
    align-items: center;
    justify-content: center;
  }

  :global(:root[data-theme='light']) .dep-hw-icon {
    background: rgba(0, 0, 0, 0.06);
  }

  .dep-hw-title {
    font-size: 13.5px;
    font-weight: 600;
    color: var(--glass-text, #f5f5f5);
  }

  .dep-hw-head-right {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .dep-hw-chip {
    font-family: var(--font-mono, monospace);
    font-size: 10.5px;
    padding: 2px 8px;
    border-radius: 999px;
    background: rgba(255, 255, 255, 0.07);
    color: var(--glass-text, #f5f5f5);
    opacity: 0.85;
  }

  :global(:root[data-theme='light']) .dep-hw-chip {
    background: rgba(0, 0, 0, 0.07);
  }

  .dep-hw-sub {
    margin: 0;
    font-size: 11.5px;
    opacity: 0.58;
  }

  .dep-hw-subcard {
    background: rgba(255, 255, 255, 0.04);
    border-radius: 12px;
    padding: 7px 10px;
    display: flex;
    flex-direction: column;
    gap: 5px;
  }

  .dep-hw-inline-status {
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
  }

  .dep-hw-link {
    background: none;
    border: none;
    padding: 0;
    font-size: 11px;
    font-weight: 500;
    color: var(--text-secondary, rgba(255, 255, 255, 0.7));
    text-decoration: underline;
    cursor: pointer;
  }

  :global(:root[data-theme='light']) .dep-hw-subcard {
    background: rgba(0, 0, 0, 0.04);
  }

  .dep-hw-subcard.compact {
    padding: 7px 10px;
    gap: 3px;
  }

  .dep-hw-kv {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
  }

  .dep-hw-kcol {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }

  .dep-hw-label {
    font-size: 9.5px;
    font-weight: 600;
    letter-spacing: 0.06em;
    opacity: 0.5;
  }

  .dep-hw-val {
    font-family: var(--font-mono, monospace);
    font-size: 11.5px;
    font-weight: 500;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .dep-hw-stats-3 {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 8px;
  }

  .dep-hw-actions {
    display: flex;
    align-items: center;
    gap: 6px;
  }

  .dep-hw-pill {
    border: none;
    border-radius: 999px;
    padding: 5px 11px;
    font-size: 11.5px;
    font-weight: 500;
    cursor: pointer;
    display: inline-flex;
    align-items: center;
    gap: 5px;
  }

  .dep-hw-pill.tiny {
    padding: 3px 8px;
    font-size: 10.5px;
  }

  .dep-hw-pill:disabled {
    opacity: 0.45;
    cursor: default;
  }

  .dep-hw-pill.ghost {
    background: rgba(255, 255, 255, 0.07);
    color: var(--glass-text, #f5f5f5);
  }

  :global(:root[data-theme='light']) .dep-hw-pill.ghost {
    background: rgba(0, 0, 0, 0.06);
  }

  .dep-hw-pill.ghost.active-chip {
    background: rgba(255, 255, 255, 0.16);
    font-weight: 600;
  }

  .dep-hw-pill.primary {
    background: #ffffff;
    color: #0b0b0b;
    font-weight: 600;
  }

  :global(:root[data-theme='light']) .dep-hw-pill.primary {
    background: #111111;
    color: #ffffff;
  }

  .dep-hw-foot-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
  }

  .dep-hw-foot-label {
    font-size: 11.5px;
    opacity: 0.72;
  }

  .dep-hw-foot-right {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .dep-hw-switch {
    width: 34px;
    height: 18px;
    border-radius: 999px;
    border: none;
    background: rgba(255, 255, 255, 0.16);
    padding: 2px;
    cursor: pointer;
    display: inline-flex;
    align-items: center;
    transition: background 0.18s ease;
  }

  .dep-hw-switch.on {
    background: #ffffff;
  }

  :global(:root[data-theme='light']) .dep-hw-switch {
    background: rgba(0, 0, 0, 0.18);
  }

  :global(:root[data-theme='light']) .dep-hw-switch.on {
    background: #111111;
  }

  .dep-hw-switch-thumb {
    width: 14px;
    height: 14px;
    border-radius: 50%;
    background: #0b0b0b;
    transition: transform 0.18s ease;
  }

  .dep-hw-switch:not(.on) .dep-hw-switch-thumb {
    background: #ffffff;
  }

  .dep-hw-switch.on .dep-hw-switch-thumb {
    transform: translateX(16px);
  }

  :global(:root[data-theme='light']) .dep-hw-switch.on .dep-hw-switch-thumb {
    background: #ffffff;
  }

  .dep-hw-seg {
    display: inline-flex;
    background: rgba(255, 255, 255, 0.06);
    border-radius: 999px;
    padding: 2px;
    gap: 2px;
  }

  :global(:root[data-theme='light']) .dep-hw-seg {
    background: rgba(0, 0, 0, 0.06);
  }

  .dep-hw-seg button {
    border: none;
    background: transparent;
    color: inherit;
    font-size: 10.5px;
    padding: 3px 9px;
    border-radius: 999px;
    cursor: pointer;
    opacity: 0.65;
  }

  .dep-hw-seg button.active {
    background: rgba(255, 255, 255, 0.16);
    opacity: 1;
    font-weight: 600;
  }

  :global(:root[data-theme='light']) .dep-hw-seg button.active {
    background: rgba(0, 0, 0, 0.12);
  }

  .dep-hw-prog-meta {
    display: flex;
    justify-content: space-between;
    font-size: 11px;
    opacity: 0.78;
  }

  .dep-hw-bar-track {
    height: 5px;
    border-radius: 999px;
    background: rgba(255, 255, 255, 0.1);
    overflow: hidden;
  }

  :global(:root[data-theme='light']) .dep-hw-bar-track {
    background: rgba(0, 0, 0, 0.1);
  }

  .dep-hw-bar-fill {
    height: 100%;
    background: #ffffff;
    border-radius: 999px;
    transition: width 0.2s ease;
  }

  :global(:root[data-theme='light']) .dep-hw-bar-fill {
    background: #111111;
  }

  .dep-hw-manage-block {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .dep-hw-chips {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }

  .dep-hw-dim {
    opacity: 0.55;
    font-size: 10.5px;
  }

  .dep-hw-installed {
    display: flex;
    flex-direction: column;
    gap: 5px;
  }

  .dep-hw-installed-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
  }
</style>
