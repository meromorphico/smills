<script lang="ts">
  import { fly, fade } from 'svelte/transition';
  import { cubicOut } from 'svelte/easing';
  import { STT_MODELS, type SttModelDef } from '../stores/sttModels';
  import { sttStore } from '../stores/sttStore.svelte';
  import SmillsRating from './SmillsRating.svelte';
  import Icon from './Icon.svelte';

  let {
    open = false,
    onClose,
    fixedPos = null,
  }: {
    open: boolean;
    onClose: () => void;
    fixedPos?: { top: number; right: number } | null;
  } = $props();

  const CIRC = 2 * Math.PI * 9;

  $effect(() => {
    if (open) {
      void sttStore.refreshInstalled();
    }
  });

  function handleDownload(m: SttModelDef) {
    void sttStore.downloadModel(m).catch(() => {});
  }
</script>

{#if open}

  <div
    class="stt-popover"
    data-stt-popover="true"
    style={fixedPos ? `position: fixed; top: ${fixedPos.top}px; right: ${fixedPos.right}px; bottom: auto; z-index: 200;` : undefined}
    in:fly={{ y: 8, duration: 220, easing: cubicOut }}
    out:fade={{ duration: 150 }}
    onclick={e => e.stopPropagation()}
    role="dialog"
    tabindex="-1"
    aria-label="Speech models"
  >
    <div class="stt-pop-head">
      <div class="stt-pop-titles">
        <div class="stt-pop-title">Download Speech Model</div>
        <div class="stt-pop-sub">Offline local voice recognition</div>
      </div>
      <button
        type="button"
        class="stt-close-btn"
        onclick={onClose}
        aria-label="Close"
        title="Close"
      >
        <Icon name="close" size={14} strokeWidth={2.2} />
      </button>
    </div>

    <div class="stt-card-list">
      {#each STT_MODELS as m (m.id)}
        {@const dl = sttStore.downloads[m.id]}
        {@const isDownloading = !!dl}
        {@const isInstalled = !!sttStore.installedModels[m.id]}
        {@const isActive = isInstalled && sttStore.activeModel?.id === m.id}

        <div
          class="stt-card"
          class:downloading={isDownloading}
          class:active={isActive}
        >
          <div class="stt-card-top">
            <span class="stt-card-name">{m.name}</span>
            {#if m.tag}
              <span class="stt-card-tag" class:recommended={m.tag === 'Recommended'}>
                {m.tag}
              </span>
            {/if}
          </div>

          <p class="stt-card-desc">{m.description}</p>

          <div class="stt-card-divider"></div>

          <div class="stt-meta-grid">
            <div class="stt-meta-row">
              <span class="stt-meta-key">File size</span>
              <span class="stt-meta-val mono">{m.sizeLabel}</span>
            </div>
            <div class="stt-meta-row">
              <span class="stt-meta-key">Quality</span>
              <span class="stt-meta-val"><SmillsRating value={m.quality} size={13} /></span>
            </div>
            <div class="stt-meta-row">
              <span class="stt-meta-key">Speed</span>
              <span class="stt-meta-val"><SmillsRating value={m.speed} size={13} /></span>
            </div>
            <div class="stt-meta-row">
              <span class="stt-meta-key">Languages</span>
              <span class="stt-meta-val">{m.languages}</span>
            </div>
            <div class="stt-meta-row">
              <span class="stt-meta-key">Compute</span>
              <span class="stt-meta-val">{m.compute}</span>
            </div>
          </div>

          <div class="stt-card-footer">
            {#if isDownloading}
              <div class="stt-dl-status" in:fade={{ duration: 180 }}>
                <button
                  type="button"
                  class="stt-dl-cancel"
                  onclick={() => sttStore.cancelDownload(m.id)}
                  title="Cancel download"
                  aria-label="Cancel download"
                >
                  <Icon name="close" size={12} />
                </button>
                <span class="stt-dl-pct">
                  {dl.loaded > 0 && dl.percent < 1 ? Math.max(1, Math.round(dl.percent)) : Math.round(dl.percent)}%
                </span>
                <svg class="stt-dl-ring" width="24" height="24" viewBox="0 0 24 24">
                  <circle cx="12" cy="12" r="9" class="stt-ring-track" />
                  <circle
                    cx="12"
                    cy="12"
                    r="9"
                    class="stt-ring-progress"
                    style="stroke-dasharray: {CIRC}; stroke-dashoffset: {CIRC * (1 - (dl.loaded > 0 && dl.percent < 1 ? 1 : dl.percent) / 100)}; transform: rotate(-90deg); transform-origin: 12px 12px;"
                  />
                </svg>
              </div>
            {:else if isInstalled}
              <div class="stt-installed-actions">
                <button
                  type="button"
                  class="stt-trash-btn"
                  onclick={() => void sttStore.deleteModel(m.id)}
                  title="Delete model from local cache"
                  aria-label="Delete {m.name}"
                >
                  <Icon name="trash" size={13} />
                </button>
                {#if isActive}
                  <span class="stt-active-pill">
                    <Icon name="check" size={12} strokeWidth={2.5} />
                    <span>Active</span>
                  </span>
                {:else}
                  <button
                    type="button"
                    class="stt-use-btn"
                    onclick={() => sttStore.selectModel(m.id)}
                  >
                    Use
                  </button>
                {/if}
              </div>
            {:else}
              <button
                type="button"
                class="stt-download-btn"
                onclick={() => handleDownload(m)}
              >
                <Icon name="download" size={13} strokeWidth={2.1} />
                <span>Download</span>
              </button>
            {/if}
          </div>
        </div>
      {/each}
    </div>

    {#if sttStore.error}
      <div class="stt-pop-error" transition:fade={{ duration: 150 }}>
        {sttStore.error}
      </div>
    {/if}
  </div>
{/if}

<style>
  .stt-popover {
    position: absolute;
    bottom: calc(100% + 8px);
    right: 0;
    width: 316px;
    max-width: calc(100vw - 24px);
    max-height: min(440px, calc(100vh - 165px));
    padding: 10px;
    border-radius: 24px;
    background: #111111;
    border: none;
    box-shadow: 0 24px 60px rgba(0, 0, 0, 0.92);
    z-index: 80;
    overflow-y: auto;
    overflow-x: hidden;
    color: #f2f2f2;
    user-select: none;
  }

  :global(.light-theme) .stt-popover {
    background: rgba(246, 246, 246, 0.96);
    backdrop-filter: blur(20px);
    -webkit-backdrop-filter: blur(20px);
    box-shadow: 0 24px 60px rgba(0, 0, 0, 0.16);
    color: #121212;
  }

  .stt-popover::-webkit-scrollbar {
    width: 3px;
  }
  .stt-popover::-webkit-scrollbar-track {
    background: transparent;
  }
  .stt-popover::-webkit-scrollbar-thumb {
    background: rgba(255, 255, 255, 0.14);
    border-radius: 3px;
  }
  :global(.light-theme) .stt-popover::-webkit-scrollbar-thumb {
    background: rgba(0, 0, 0, 0.14);
  }

  .stt-pop-head {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 10px;
    padding: 2px 4px 10px;
  }

  .stt-pop-titles {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .stt-pop-title {
    font-size: 13.5px;
    font-weight: 700;
    color: #ffffff;
    letter-spacing: -0.2px;
  }

  :global(.light-theme) .stt-pop-title {
    color: #111111;
  }

  .stt-pop-sub {
    font-size: 11px;
    color: #888888;
    line-height: 1.3;
  }

  :global(.light-theme) .stt-pop-sub {
    color: #666666;
  }

  .stt-close-btn {
    width: 24px;
    height: 24px;
    border-radius: 50%;
    border: none;
    background: rgba(255, 255, 255, 0.06);
    color: #a0a0a0;
    display: flex;
    align-items: center;
    justify-content: center;
    cursor: pointer;
    flex-shrink: 0;
    transition: background 150ms ease, color 150ms ease;
  }

  .stt-close-btn:hover {
    background: rgba(255, 255, 255, 0.13);
    color: #ffffff;
  }

  :global(.light-theme) .stt-close-btn {
    background: rgba(0, 0, 0, 0.06);
    color: #555555;
  }

  :global(.light-theme) .stt-close-btn:hover {
    background: rgba(0, 0, 0, 0.12);
    color: #111111;
  }

  .stt-card-list {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .stt-card {
    border-radius: 18px;
    padding: 11px 13px;
    background: rgba(255, 255, 255, 0.045);
    border: none;
    display: flex;
    flex-direction: column;
    gap: 7px;
    transition: background 320ms ease, opacity 320ms ease;
  }

  .stt-card:hover:not(.downloading) {
    background: rgba(255, 255, 255, 0.07);
  }

  .stt-card.active:not(.downloading) {
    background: rgba(255, 255, 255, 0.075);
  }

  .stt-card.downloading {
    background: rgba(255, 255, 255, 0.025);
    opacity: 0.72;
  }

  :global(.light-theme) .stt-card {
    background: rgba(0, 0, 0, 0.045);
  }

  :global(.light-theme) .stt-card:hover:not(.downloading),
  :global(.light-theme) .stt-card.active:not(.downloading) {
    background: rgba(0, 0, 0, 0.075);
  }

  :global(.light-theme) .stt-card.downloading {
    background: rgba(0, 0, 0, 0.025);
    opacity: 0.72;
  }

  .stt-card-top {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
  }

  .stt-card-name {
    font-size: 13.5px;
    font-weight: 700;
    color: #ffffff;
    letter-spacing: -0.15px;
  }

  :global(.light-theme) .stt-card-name {
    color: #111111;
  }

  .stt-card-tag {
    padding: 2px 8px;
    border-radius: 999px;
    background: rgba(255, 255, 255, 0.09);
    color: #d4d4d4;
    font-size: 10px;
    font-weight: 600;
    letter-spacing: 0.02em;
    flex-shrink: 0;
  }

  .stt-card-tag.recommended {
    background: rgba(255, 255, 255, 0.16);
    color: #ffffff;
  }

  :global(.light-theme) .stt-card-tag {
    background: rgba(0, 0, 0, 0.08);
    color: #444444;
  }

  :global(.light-theme) .stt-card-tag.recommended {
    background: rgba(0, 0, 0, 0.14);
    color: #111111;
  }

  .stt-card-desc {
    margin: 0;
    font-size: 11.5px;
    line-height: 1.42;
    color: #999999;
    display: -webkit-box;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    -webkit-box-orient: vertical;
    overflow: hidden;
  }

  :global(.light-theme) .stt-card-desc {
    color: #666666;
  }

  .stt-card-divider {
    height: 1px;
    background: rgba(255, 255, 255, 0.08);
  }

  :global(.light-theme) .stt-card-divider {
    background: rgba(0, 0, 0, 0.08);
  }

  .stt-meta-grid {
    display: flex;
    flex-direction: column;
    gap: 5px;
  }

  .stt-meta-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    font-size: 11.5px;
  }

  .stt-meta-key {
    color: #777777;
  }

  :global(.light-theme) .stt-meta-key {
    color: #6e6e6e;
  }

  .stt-meta-val {
    color: #e4e4e4;
    font-weight: 500;
    display: inline-flex;
    align-items: center;
    justify-content: flex-end;
    text-align: right;
  }

  .stt-meta-val.mono {
    font-family: var(--font-mono);
    font-variant-numeric: tabular-nums;
  }

  :global(.light-theme) .stt-meta-val {
    color: #181818;
  }

  .stt-card-footer {
    display: flex;
    align-items: center;
    justify-content: flex-end;
    padding-top: 2px;
    min-height: 28px;
  }

  .stt-download-btn,
  .stt-use-btn {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 5px 12px;
    border-radius: 999px;
    border: none;
    background: #ffffff;
    color: #000000;
    font-size: 11.5px;
    font-weight: 700;
    cursor: pointer;
    transition: transform 150ms cubic-bezier(0.2, 0.8, 0.2, 1), opacity 150ms ease;
  }

  .stt-download-btn:hover,
  .stt-use-btn:hover {
    transform: translateY(-1px);
  }

  .stt-download-btn:active,
  .stt-use-btn:active {
    transform: scale(0.96);
  }

  :global(.light-theme) .stt-download-btn,
  :global(.light-theme) .stt-use-btn {
    background: #121212;
    color: #ffffff;
  }

  .stt-use-btn {
    background: rgba(255, 255, 255, 0.14);
    color: #ffffff;
  }

  :global(.light-theme) .stt-use-btn {
    background: rgba(0, 0, 0, 0.1);
    color: #121212;
  }

  .stt-installed-actions {
    display: inline-flex;
    align-items: center;
    gap: 6px;
  }

  .stt-active-pill {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    padding: 4px 10px;
    border-radius: 999px;
    background: rgba(255, 255, 255, 0.12);
    color: #ffffff;
    font-size: 11.5px;
    font-weight: 600;
  }

  :global(.light-theme) .stt-active-pill {
    background: rgba(0, 0, 0, 0.1);
    color: #121212;
  }

  .stt-trash-btn,
  .stt-dl-cancel {
    width: 24px;
    height: 24px;
    border-radius: 50%;
    border: none;
    background: transparent;
    color: #888888;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    cursor: pointer;
    transition: background 140ms ease, color 140ms ease;
  }

  .stt-trash-btn:hover,
  .stt-dl-cancel:hover {
    background: rgba(255, 85, 102, 0.16);
    color: #ff5566;
  }

  .stt-dl-status {
    display: inline-flex;
    align-items: center;
    gap: 7px;
  }

  .stt-dl-pct {
    font-family: var(--font-mono);
    font-variant-numeric: tabular-nums;
    font-size: 11.5px;
    font-weight: 600;
    color: #ffffff;
    min-width: 30px;
    text-align: right;
  }

  :global(.light-theme) .stt-dl-pct {
    color: #121212;
  }

  .stt-dl-ring {
    display: block;
    flex-shrink: 0;
  }

  .stt-ring-track {
    fill: none;
    stroke: rgba(255, 255, 255, 0.18);
    stroke-width: 2.3;
  }

  .stt-ring-progress {
    fill: none;
    stroke: #ffffff;
    stroke-width: 2.3;
    stroke-linecap: round;
    transition: stroke-dashoffset 240ms var(--ease);
  }

  :global(.light-theme) .stt-ring-track {
    stroke: rgba(0, 0, 0, 0.16);
  }

  :global(.light-theme) .stt-ring-progress {
    stroke: #121212;
  }

  .stt-pop-error {
    margin-top: 8px;
    padding: 7px 10px;
    border-radius: 12px;
    background: rgba(255, 85, 102, 0.12);
    color: #ff6b7a;
    font-size: 11px;
    line-height: 1.35;
  }
</style>
