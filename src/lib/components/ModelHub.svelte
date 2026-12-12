<script lang="ts">
  import { onMount, onDestroy } from 'svelte';
  import { currentView, appConfig } from '../stores/config';
  import { pendingHubDeepLink } from '../stores/deepLink';
  import { engine, models, modelsDir, stopModel, refreshLibrary } from '../stores/engine';
  import Icon from './Icon.svelte';
  import PixelTriDots from './PixelTriDots.svelte';
  import LoadModal from './LoadModal.svelte';
  import HfHubModal from './HfHubModal.svelte';
  import type { GgufModel } from '../types';

  let errorNotice = $state('');
  let busyFile = $state<string | null>(null);
  let selectedModelForLoad = $state<GgufModel | null>(null);

  let loadAnchor = $state<{ left: number; top: number; right: number; bottom: number }>({
    left: 0,
    top: 0,
    right: 0,
    bottom: 0,
  });
  let showHfModal = $state(false);

  $effect(() => {
    if ($pendingHubDeepLink) {
      showHfModal = true;
    }
  });

  let invokeFn: ((cmd: string, args?: Record<string, unknown>) => Promise<unknown>) | null = null;
  let pollInterval: ReturnType<typeof setInterval> | null = null;

  onMount(() => {
    import('@tauri-apps/api/core')
      .then(core => {
        invokeFn = core.invoke;
      })
      .catch(() => {
        invokeFn = null;
      });
    refreshLibrary();

    pollInterval = setInterval(() => {
      refreshLibrary();
    }, 3000);
  });

  onDestroy(() => {
    if (pollInterval) clearInterval(pollInterval);
  });

  function formatSize(mb: number): string {
    return mb >= 1024 ? `${(mb / 1024).toFixed(2)} GB` : `${mb} MB`;
  }

  async function importGguf() {
    errorNotice = '';
    try {
      const { open } = await import('@tauri-apps/plugin-dialog');
      const selected = await open({
        title: 'Import a GGUF model',
        filters: [{ name: 'GGUF model', extensions: ['gguf'] }],
        multiple: false,
      });
      if (!selected || Array.isArray(selected)) return;

      await invokeFn!('import_model', { sourcePath: selected });
      await refreshLibrary(true);
    } catch (e) {
      errorNotice = String(e).replace(/^Error:\s*/, '') || 'Import failed.';
    }
  }

  function openLoadModal(model: GgufModel, e: MouseEvent) {
    errorNotice = '';
    const r = (e.currentTarget as HTMLElement).getBoundingClientRect();
    loadAnchor = { left: r.left, top: r.top, right: r.right, bottom: r.bottom };
    selectedModelForLoad = model;
  }

  async function unloadModel() {
    errorNotice = '';
    busyFile = $engine.running_model;
    await stopModel();
    busyFile = null;
  }

  let mmprojDownloads = $state<Record<string, { id: number; pct: number }>>({});

  function isLikelyVisionModel(name: string): boolean {
    return /qwen3\.5|qwen3\.8|qwen2\.5-vl|qwen3-vl|gemma-3|gemma-4|internvl|llava|minicpm-v|pixtral/i.test(name);
  }

  async function downloadMmprojForModel(fileName: string) {
    if (!invokeFn || mmprojDownloads[fileName]) return;
    mmprojDownloads = { ...mmprojDownloads, [fileName]: { id: -1, pct: 0 } };
    errorNotice = null;
    try {
      const dlId = await invokeFn<number>('hf_download_mmproj_for_local', {
        fileName,
        file_name: fileName,
        source: $appConfig.model_hub_provider,
        baseUrl: $appConfig.modelscope_base_url,
      });
      mmprojDownloads = { ...mmprojDownloads, [fileName]: { id: dlId, pct: 0 } };
      const { listen } = await import('@tauri-apps/api/event');
      const unlisten = await listen<{ id: number; total: number; downloaded: number; status: string; error?: string | null }>('hf-download', (ev) => {
        const d = ev.payload;
        if (!d || d.id !== dlId) return;
        const pct = d.total > 0 ? Math.min(99, Math.round((d.downloaded / d.total) * 100)) : 0;
        if (d.status === 'running' || d.status === 'paused') {
          mmprojDownloads = { ...mmprojDownloads, [fileName]: { id: dlId, pct } };
        } else if (d.status === 'done') {
          unlisten();
          const next = { ...mmprojDownloads };
          delete next[fileName];
          mmprojDownloads = next;
          void refreshLibrary(true);
        } else if (d.status === 'error' || d.status === 'cancelled') {
          unlisten();
          const next = { ...mmprojDownloads };
          delete next[fileName];
          mmprojDownloads = next;
          if (d.error) errorNotice = d.error;
        }
      });
    } catch (e) {
      const next = { ...mmprojDownloads };
      delete next[fileName];
      mmprojDownloads = next;
      errorNotice = String(e).replace(/^Error:\s*/, '') || 'Failed to download vision projector (mmproj).';
    }
  }

  async function deleteModel(fileName: string) {
    errorNotice = '';
    if (!confirm(`Delete ${fileName} from disk?`)) return;
    if ($engine.running_model === fileName) await stopModel();
    try {
      await invokeFn!('delete_model', { fileName });
      await refreshLibrary(true);
    } catch (e) {
      errorNotice = String(e).replace(/^Error:\s*/, '') || 'Delete failed.';
    }
  }

  function onKeydown(e: KeyboardEvent) {
    if (e.key === 'Escape') currentView.set('chat');
  }
</script>

<svelte:window onkeydown={onKeydown} />

<div class="hub-view">
  <header class="settings-head">
    <span class="settings-gear"><Icon name="models" size={20} /></span>
    <h1 class="settings-title">Model Hub</h1>
    <div class="hub-head-actions">
      <button class="hub-new-btn" onclick={importGguf}>
        <Icon name="plus" size={14} />
        <span>Import GGUF</span>
      </button>
      <button class="hub-new-btn hub-new-btn-primary" onclick={() => (showHfModal = true)}>
        <Icon name="plus" size={14} />
        <span>New Model</span>
      </button>
    </div>
  </header>

  <div class="hub-panel" style="animation-delay: 80ms">
    {#if errorNotice}
      <div class="hub-error" role="alert">
        <Icon name="alert" size={14} />
        {errorNotice}
      </div>
    {/if}

    {#if $models.length > 0}
      <div class="hub-list">
        {#each $models as m, i (m.file_name)}
          <div class="hub-model-row" class:active={$engine.running_model === m.file_name} style="animation-delay: {Math.min(i, 12) * 45}ms">
            <span class="hub-avatar">
              <span class="hub-avatar-fallback" aria-hidden="true">{m.file_name.charAt(0).toUpperCase()}</span>
              {#if m.author_avatar}
                <img
                  class="hub-avatar-img"
                  src={m.author_avatar}
                  alt=""
                  loading="lazy"
                  onerror={e => (e.currentTarget as HTMLElement).style.setProperty('display', 'none')}
                />
              {/if}
            </span>
            <div class="hub-model-info">
              <div class="hub-model-name">{m.file_name.replace(/-\d{5}-of-\d{5}(?=\.gguf$)/i, '')}</div>
              <div class="hub-model-meta">
                <span>{formatSize(m.size_mb)}</span>
                {#if m.quant}
                  <span class="tag">{m.quant}</span>
                {/if}
                {#if m.parts_count && m.parts_count > 1}
                  <span class="tag">{m.parts_count} parts</span>
                {/if}
                <span>{m.modified}</span>
              {#if $engine.running_model === m.file_name}
                  <span class="running-indicator-tag">Running</span>
                {/if}
              </div>
            </div>

            <div class="hub-model-actions">
              {#if !m.has_mmproj && isLikelyVisionModel(m.file_name)}
                {@const dlState = mmprojDownloads[m.file_name]}
                <button
                  class="btn-mmproj-dl"
                  class:is-downloading={!!dlState}
                  onclick={() => downloadMmprojForModel(m.file_name)}
                  disabled={!!dlState}
                  title="Download Vision projector (mmproj)"
                >
                  {#if dlState}
                    <span class="mmproj-progress-fill" style="width: {dlState.pct}%"></span>
                    <span class="mmproj-btn-label">Downloading {dlState.pct}%</span>
                  {:else}
                    <span class="mmproj-btn-label">Download Vision (mmproj)</span>
                  {/if}
                </button>
              {/if}
              {#if $engine.running_model === m.file_name}
                <button
                  class="btn-pixel-stop"
                  onclick={unloadModel}
                  disabled={busyFile !== null}
                  aria-label="Stop engine"
                >
                  {#if busyFile === m.file_name}
                    <PixelTriDots size="sm" />
                  {:else}
                    <span>Stop</span>
                  {/if}
                </button>
              {:else}
                <button
                  class="btn-pixel-run"
                  class:is-hidden={selectedModelForLoad?.file_name === m.file_name}
                  onclick={(e) => openLoadModal(m, e)}
                  disabled={busyFile !== null}
                  aria-label="Run model"
                >
                  <span>{$engine.running && $engine.running_model && $engine.running_model !== m.file_name ? 'Switch' : 'Run'}</span>
                </button>
              {/if}

              <button
                class="icon-btn-trash"
                onclick={() => deleteModel(m.file_name)}
                aria-label="Delete model"
              >
                <Icon name="trash" size={17} />
              </button>
            </div>
          </div>
        {/each}
      </div>
    {:else if $modelsDir}
      <div class="hub-empty">
        No GGUF models detected in models folder. Import a file or drop one into the directory.
      </div>
    {:else}
      <div class="hub-empty">
        The model library is available in the desktop app.
      </div>
    {/if}
  </div>
</div>

{#if selectedModelForLoad}
  <LoadModal
    model={selectedModelForLoad}
    anchor={loadAnchor}
    onclose={() => (selectedModelForLoad = null)}
  />
{/if}

{#if showHfModal}
  <HfHubModal onclose={() => (showHfModal = false)} />
{/if}

<style>
  .hub-view {
    flex: 1;
    display: flex;
    flex-direction: column;
    min-height: 0;
    padding: 44px 22px 22px;
    overflow: hidden;
  }

  .hub-head,
  .hub-panel {
    animation: tab-blur-in 780ms cubic-bezier(0.16, 1, 0.3, 1) 100ms both;
  }

  :global(.view-layer.is-leaving) .settings-head,
  :global(.view-layer.is-leaving) .hub-panel,
  :global(.view-layer.is-leaving) .hub-list,
  :global(.view-layer.is-leaving) .hub-model-row,
  :global(.view-layer.is-leaving) .hub-empty,
  :global(.view-layer.is-leaving) .hub-error {
    animation: tab-blur-out 320ms cubic-bezier(0.4, 0, 0.2, 1) both !important;
    animation-delay: 0ms !important;
  }

  .hub-head-actions {
    margin-left: auto;
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .hub-new-btn {
    display: inline-flex;
    align-items: center;
    gap: 7px;
    padding: 8px 16px;
    border: none;
    border-radius: 999px;
    background: rgba(255, 255, 255, 0.08);
    color: var(--text);
    font-family: var(--font-sans);
    font-size: 12.5px;
    font-weight: 700;
    cursor: pointer;
    transition: all var(--t-fast);
  }

  .hub-new-btn:hover {
    background: rgba(255, 255, 255, 0.14);
  }

  .hub-new-btn-primary {
    background: #fff;
    color: #000;
  }

  .hub-new-btn-primary:hover {
    background: #fff;
    box-shadow: 0 0 22px rgba(255, 255, 255, 0.25);
    transform: translateY(-1px);
  }

  .hub-panel {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
    border-radius: 30px;
    background: rgba(19, 19, 19, 0.58);
    backdrop-filter: blur(24px);
    -webkit-backdrop-filter: blur(24px);
    border: none;
    padding: 16px;
    overflow: hidden;
    animation: settings-card-in 0.55s var(--ease) both;
  }

  .hub-error {
    margin: 0 4px 10px;
  }

  .hub-list {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: 2px;
  }

  .hub-model-row {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 9px 12px;
    border-radius: 16px;
    background: rgba(255, 255, 255, 0.05);
    backdrop-filter: blur(12px);
    -webkit-backdrop-filter: blur(12px);
    border: none;
    transition: background var(--t-fast);
    animation: settings-card-in 0.5s var(--ease) both;
  }

  .hub-model-row:hover {
    background: rgba(255, 255, 255, 0.08);
  }

  .hub-model-row.active {
    background: rgba(255, 255, 255, 0.11);
  }

  .hub-avatar {
    position: relative;
    overflow: hidden;
    width: 34px;
    height: 34px;
    min-width: 34px;
    display: flex;
    align-items: center;
    justify-content: center;
    border-radius: 10px;
    background: rgba(255, 255, 255, 0.08);
    color: #fff;
    font-family: var(--font-sans);
    font-size: 14px;
    font-weight: 700;
  }

  .hub-avatar-img {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    object-fit: cover;
    border-radius: 10px;
  }

  .hub-model-info {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 1px;
  }

  .hub-model-name {
    font-size: 13px;
    font-weight: 700;
    color: var(--text);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .hub-model-meta {
    display: flex;
    align-items: center;
    gap: 7px;
    font-size: 11px;
    color: var(--text-faint);
    font-family: var(--font-sans);
    font-weight: 500;
    flex-wrap: wrap;
  }

  .hub-model-actions {
    display: flex;
    align-items: center;
    gap: 6px;
    flex-shrink: 0;
  }

  .btn-pixel-run {
    height: 28px;
    min-width: 54px;
    padding: 0 14px;
    background: #ffffff;
    color: #000000;
    border: none;
    border-radius: 999px;
    font-family: var(--font-sans);
    font-size: 12px;
    font-weight: 700;
    letter-spacing: -0.01em;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    cursor: pointer;
    transition: all var(--t-fast), opacity 160ms ease, transform 200ms cubic-bezier(0.22, 1, 0.36, 1), filter 160ms ease;
    box-shadow: 0 2px 8px rgba(255, 255, 255, 0.12);
  }

  .btn-pixel-run.is-hidden {
    opacity: 0;
    filter: blur(4px);
    transform: scale(0.92);
    pointer-events: none;
  }

  .btn-pixel-run:hover:not(:disabled) {
    transform: translateY(-1px);
    box-shadow: 0 4px 16px rgba(255, 255, 255, 0.3);
  }

  .btn-pixel-run:active:not(:disabled) {
    transform: translateY(0);
    box-shadow: 0 1px 4px rgba(255, 255, 255, 0.2);
  }

  .btn-pixel-run:disabled {
    opacity: 0.35;
    cursor: not-allowed;
  }

  .btn-pixel-stop {
    height: 28px;
    min-width: 54px;
    padding: 0 14px;
    background: rgba(255, 255, 255, 0.9);
    color: #000000;
    border: none;
    border-radius: 999px;
    font-family: var(--font-sans);
    font-size: 12px;
    font-weight: 700;
    letter-spacing: -0.01em;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    cursor: pointer;
    transition: all var(--t-fast);
  }

  .btn-pixel-stop:hover:not(:disabled) {
    background: #ffffff;
    box-shadow: 0 0 14px rgba(255, 255, 255, 0.35);
  }

  .icon-btn-trash {
    width: 30px;
    height: 30px;
    min-width: 30px;
    display: flex;
    align-items: center;
    justify-content: center;
    border: none;
    background: none;
    color: var(--text-faint);
    cursor: pointer;
    border-radius: 10px;
    transition: color 0.2s ease, background 0.2s ease, transform 0.15s ease, box-shadow 0.2s ease;
  }

  .icon-btn-trash:hover {
    color: #ff4d4f;
    background: rgba(255, 77, 79, 0.12);
    transform: scale(1.06);
    box-shadow: 0 0 12px rgba(255, 77, 79, 0.2);
  }

  .icon-btn-trash:active {
    transform: scale(0.96);
  }

  .running-indicator-tag {
    display: inline-flex;
    align-items: center;
    padding: 1px 8px;
    border-radius: 999px;
    background: rgba(255, 255, 255, 0.1);
    color: rgba(255, 255, 255, 0.92);
    font-family: var(--font-sans);
    font-size: 10.5px;
    font-weight: 600;
  }
  .btn-mmproj-dl {
    position: relative;
    overflow: hidden;
    height: 28px;
    padding: 0 10px;
    border-radius: 9999px;
    border: none;
    background: rgba(255, 255, 255, 0.09);
    color: #e4e4e7;
    font-size: 11.5px;
    font-weight: 500;
    cursor: pointer;
    transition: background 0.14s ease, color 0.14s ease;
    white-space: nowrap;
  }

  .btn-mmproj-dl.is-downloading {
    min-width: 118px;
    cursor: default;
  }

  .mmproj-progress-fill {
    position: absolute;
    left: 0;
    top: 0;
    bottom: 0;
    background: rgba(255, 255, 255, 0.16);
    transition: width 0.2s ease;
    pointer-events: none;
  }

  .mmproj-btn-label {
    position: relative;
    z-index: 1;
  }

  .btn-mmproj-dl:hover:not(:disabled) {
    background: rgba(255, 255, 255, 0.16);
    color: #ffffff;
  }

  .btn-mmproj-dl:disabled {
    opacity: 0.5;
    cursor: not-allowed;
  }

</style>
