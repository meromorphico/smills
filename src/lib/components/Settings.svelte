<script lang="ts">
  import { onDestroy } from 'svelte';
  import { fade, fly } from 'svelte/transition';
  import { cubicOut } from 'svelte/easing';
  import { appConfig, persistConfig, currentView, windowPaused } from '../stores/config';
  import { hardwareInfo, fetchHardwareInfo } from '../stores/hardware';
  import { getMultiGpuPrefs, setMultiGpuPrefs } from '../stores/engine';
  import { engine, startModel, stopModel } from '../stores/engine';
  import Icon from './Icon.svelte';
  import Appearance from './settings/Appearance.svelte';
  import Runtime from './settings/Runtime.svelte';
  import WebSearchSettings from './settings/WebSearchSettings.svelte';
  import ModelDownloaderSettings from './settings/ModelDownloaderSettings.svelte';
  import LogsPanel from './settings/LogsPanel.svelte';

  type SettingsTab = 'general' | 'appearance' | 'dependencies' | 'hardware' | 'logs';

  let tab = $state<SettingsTab>('general');

  let navAnimState = $state<Record<SettingsTab, boolean>>({
    general: false,
    appearance: false,
    dependencies: false,
    hardware: false,
    logs: false,
  });

  const navAnimTimers: Partial<Record<SettingsTab, ReturnType<typeof setTimeout>>> = {};

  function triggerNavAnim(id: SettingsTab) {
    if (navAnimState[id]) return;
    navAnimState[id] = true;
    if (navAnimTimers[id]) clearTimeout(navAnimTimers[id]);
    navAnimTimers[id] = setTimeout(() => {
      navAnimState[id] = false;
      delete navAnimTimers[id];
    }, 1120);
  }

  onDestroy(() => {
    (Object.keys(navAnimTimers) as SettingsTab[]).forEach(k => {
      const t = navAnimTimers[k];
      if (t) clearTimeout(t);
    });
  });

  function toggleAutoGenerateTitles() {
    const next = {
      ...$appConfig,
      auto_generate_titles: $appConfig.auto_generate_titles === false,
    };
    appConfig.set(next);
    persistConfig(next);
  }

  let gpuEnabled = $state(
    (() => {
      try {
        return localStorage.getItem('smills_gpu_enabled') !== '0';
      } catch {
        return true;
      }
    })(),
  );

  let multiGpuPrefs = $state(getMultiGpuPrefs());

  function isGpuSelected(idx: number, isIntegrated: boolean): boolean {
    if (multiGpuPrefs.selectedIndices !== null) {
      return multiGpuPrefs.selectedIndices.includes(idx);
    }
    const gpus = $hardwareInfo?.gpus ?? [];
    const hasDiscrete = gpus.some(g => !g.is_integrated);
    return hasDiscrete ? !isIntegrated : true;
  }

  function toggleGpuIndex(idx: number) {
    const gpus = $hardwareInfo?.gpus ?? [];
    const current = gpus
      .filter(g => isGpuSelected(g.index, g.is_integrated))
      .map(g => g.index);
    const next = current.includes(idx)
      ? current.filter(i => i !== idx)
      : [...current, idx].sort((a, b) => a - b);
    if (next.length === 0) return;
    multiGpuPrefs = { ...multiGpuPrefs, selectedIndices: next };
    setMultiGpuPrefs(multiGpuPrefs);
  }

  function setSplitMode(mode: 'layer' | 'row') {
    multiGpuPrefs = { ...multiGpuPrefs, splitMode: mode };
    setMultiGpuPrefs(multiGpuPrefs);
  }

  async function toggleGpu(val: boolean) {
    gpuEnabled = val;
    try {
      localStorage.setItem('smills_gpu_enabled', val ? '1' : '0');
    } catch {}

    if ($engine.running && $engine.running_model) {
      const runningModel = $engine.running_model;
      await stopModel();
      await startModel(runningModel, {
        ctx: 8192,
        batch: 256,
        gpu_layers: val ? 99 : 0,
      });
    }
  }

  function fmtFreq(mhz: number): string {
    return mhz > 0 ? `${(mhz / 1000).toFixed(2)} GHz` : '—';
  }

  const ramPercent = $derived(
    $hardwareInfo && $hardwareInfo.total_ram_mb > 0
      ? Math.min(100, ($hardwareInfo.used_ram_mb / $hardwareInfo.total_ram_mb) * 100)
      : 0,
  );

  const ramExactGb = $derived(
    $hardwareInfo ? ($hardwareInfo.total_ram_mb / 1024).toFixed(2) : '15.93',
  );
  const usedRamGb = $derived(
    $hardwareInfo ? ($hardwareInfo.used_ram_mb / 1024).toFixed(2) : '0.00',
  );
  const freeRamGb = $derived(
    $hardwareInfo ? ($hardwareInfo.available_ram_mb / 1024).toFixed(2) : '0.00',
  );
  const vramExactGb = $derived(
    $hardwareInfo ? ($hardwareInfo.gpu_vram_mb / 1024).toFixed(2) : '6.00',
  );
  const combinedGb = $derived(
    $hardwareInfo
      ? (($hardwareInfo.total_ram_mb + $hardwareInfo.gpu_vram_mb) / 1024).toFixed(2)
      : '21.93',
  );

  const diskTotalGb = $derived(
    $hardwareInfo?.disk_total_gb ? $hardwareInfo.disk_total_gb.toFixed(1) : '0.0',
  );
  const diskUsedGb = $derived(
    $hardwareInfo?.disk_used_gb ? $hardwareInfo.disk_used_gb.toFixed(1) : '0.0',
  );
  const diskFreeGb = $derived(
    $hardwareInfo?.disk_free_gb ? $hardwareInfo.disk_free_gb.toFixed(1) : '0.0',
  );
  const diskPercent = $derived(
    $hardwareInfo?.disk_total_gb && $hardwareInfo.disk_total_gb > 0
      ? Math.min(100, Math.round((($hardwareInfo.disk_used_gb ?? 0) / $hardwareInfo.disk_total_gb) * 100))
      : 0,
  );
  const diskMount = $derived($hardwareInfo?.disk_mount || '');

  const cpuArch = $derived($hardwareInfo?.cpu_arch || 'x86_64');
  const cpuFeatures = $derived(
    $hardwareInfo?.cpu_features && $hardwareInfo.cpu_features.length > 0
      ? $hardwareInfo.cpu_features
      : ['AVX', 'AVX2', 'FMA', 'SSE4.1'],
  );

  const hasUsableGpu = $derived(
    $hardwareInfo
      ? ($hardwareInfo.has_usable_gpu ?? !($hardwareInfo.gpu_vram_mb === 0 && !$hardwareInfo.compute_cap))
      : false,
  );

  const gpuBackend = $derived(
    !hasUsableGpu
      ? 'Software / CPU Only'
      : $hardwareInfo?.gpu_backend ||
          ($hardwareInfo?.gpu_name?.toLowerCase().includes('nvidia')
            ? 'CUDA'
            : 'Direct3D / Vulkan'),
  );

  $effect(() => {
    if (tab !== 'hardware' || $windowPaused) return;
    const timer = setInterval(() => {
      fetchHardwareInfo();
    }, 5000);
    return () => clearInterval(timer);
  });

  function onKeydown(e: KeyboardEvent) {
    if (e.key === 'Escape') currentView.set('chat');
  }
</script>

<svelte:window onkeydown={onKeydown} />

<div class="settings-view">
  <div class="settings-inner">
    <header class="settings-head">
      <span class="settings-gear"><Icon name="settings" size={21} /></span>
      <h1 class="settings-title">Settings</h1>
    </header>

    <div class="settings-layout">
      <nav class="settings-nav">
        <button
          class="settings-nav-item nav-item-general"
          class:active={tab === 'general'}
          class:is-animating={navAnimState.general}
          onmouseenter={() => triggerNavAnim('general')}
          onclick={() => (tab = 'general')}
        >
          <Icon name="sliders" size={16} />
          <span>General</span>
        </button>
        <button
          class="settings-nav-item nav-item-appearance"
          class:active={tab === 'appearance'}
          class:is-animating={navAnimState.appearance}
          onmouseenter={() => triggerNavAnim('appearance')}
          onclick={() => (tab = 'appearance')}
        >
          <Icon name="palette" size={16} />
          <span>Appearance</span>
        </button>
        <button
          class="settings-nav-item nav-item-dependencies"
          class:active={tab === 'dependencies'}
          class:is-animating={navAnimState.dependencies}
          onmouseenter={() => triggerNavAnim('dependencies')}
          onclick={() => (tab = 'dependencies')}
        >
          <Icon name="dependencies" size={16} />
          <span>Dependencies</span>
        </button>
        <button
          class="settings-nav-item nav-item-hardware"
          class:active={tab === 'hardware'}
          class:is-animating={navAnimState.hardware}
          onmouseenter={() => triggerNavAnim('hardware')}
          onclick={() => (tab = 'hardware')}
        >
          <Icon name="cpu" size={16} />
          <span>Hardware</span>
        </button>
        <button
          class="settings-nav-item nav-item-logs"
          class:active={tab === 'logs'}
          class:is-animating={navAnimState.logs}
          onmouseenter={() => triggerNavAnim('logs')}
          onclick={() => (tab = 'logs')}
        >
          <Icon name="terminal" size={16} />
          <span>Logs</span>
        </button>
      </nav>

      <div class="settings-stage">
        {#key tab}
          <div
            class="settings-body"
            in:fly={{ y: 14, duration: 340, delay: 110, easing: cubicOut }}
            out:fade={{ duration: 100 }}
          >
            {#if tab === 'general'}
              <div class="general-container">
                <div class="settings-row" style="animation-delay: 40ms">
                  <div>
                    <div class="settings-row-label">Auto-generate chat titles</div>
                    <div class="settings-row-desc">Generate a short title after your first message. Turn off to skip extra model calls.</div>
                  </div>
                  <button
                    class="toggle"
                    class:active={$appConfig.auto_generate_titles !== false}
                    onclick={toggleAutoGenerateTitles}
                    aria-label="Toggle auto-generate chat titles"
                  ></button>
                </div>

                <ModelDownloaderSettings />

                <WebSearchSettings />
              </div>
            {:else if tab === 'appearance'}
              <Appearance />
            {:else if tab === 'dependencies'}
              <Runtime />
            {:else if tab === 'hardware'}
              {#if $hardwareInfo}
                <div class="hw-grid-v2">
                  <div class="hw-card-v2" style="animation-delay: 60ms">
                    <div class="hw-head-v2">
                      <div class="hw-title-group">
                        <span class="hw-icon-wrap"><Icon name="cpu" size={18} /></span>
                        <span class="hw-card-title">CPU</span>
                        <div class="hw-tip-wrap">
                          <button type="button" class="hw-tip-badge" aria-label="CPU Info">?</button>
                          <div class="hw-tooltip">
                            Information about your Central Processing Unit (CPU), cores, clock speed, and supported instruction set architecture.
                          </div>
                        </div>
                      </div>
                      <div class="hw-pills-row">
                        <span class="hw-meta-pill">{$hardwareInfo.cpu_cores} cores</span>
                        <span class="hw-meta-pill">{fmtFreq($hardwareInfo.cpu_frequency_mhz)}</span>
                      </div>
                    </div>

                    <div class="hw-main-spec">
                      <div class="hw-spec-name">{$hardwareInfo.cpu_name}</div>
                      <div class="hw-spec-sub">Central Processing Unit</div>
                    </div>

                    <div class="hw-nested-panel">
                      <div class="hw-nested-head">
                        <div class="hw-nested-label-group">
                          <span class="hw-nested-label">Architecture</span>
                          <span class="hw-arch-badge">{cpuArch}</span>
                        </div>
                        <span class="hw-nested-meta">Instruction Sets</span>
                      </div>
                      <div class="hw-sub-chips-grid">
                        {#each cpuFeatures as feat}
                          <div class="hw-sub-chip">
                            <span class="hw-sub-chip-name">{feat}</span>
                          </div>
                        {/each}
                      </div>
                    </div>
                  </div>

                  <div class="hw-card-v2" style="animation-delay: 110ms">
                    <div class="hw-head-v2">
                      <div class="hw-title-group">
                        <span class="hw-icon-wrap"><Icon name="ram" size={18} /></span>
                        <span class="hw-card-title">Memory</span>
                        <div class="hw-tip-wrap">
                          <button type="button" class="hw-tip-badge" aria-label="Memory Info">?</button>
                          <div class="hw-tooltip">
                            Total system memory overview, including system RAM and dedicated video memory (VRAM) available for running AI models.
                          </div>
                        </div>
                      </div>
                      <span class="hw-meta-pill combined">Total {combinedGb} GB</span>
                    </div>

                    <div class="hw-memory-panels">
                      <div class="hw-mem-subcard">
                        <div class="hw-mem-subcard-head">
                          <div class="hw-mem-type">
                            <span class="hw-mem-tag">RAM:</span>
                            <span class="hw-mem-exact">{ramExactGb} GB</span>
                          </div>
                          <span class="hw-mem-detail">{usedRamGb} GB used / {freeRamGb} GB free</span>
                        </div>
                        <div class="hw-bar-track">
                          <div class="hw-bar-fill" style="width: {ramPercent}%"></div>
                        </div>
                      </div>

                      <div class="hw-mem-subcard vram">
                        <div class="hw-mem-subcard-head">
                          <div class="hw-mem-type">
                            <span class="hw-mem-tag vram">VRAM:</span>
                            <span class="hw-mem-exact">{vramExactGb} GB</span>
                          </div>
                          <span class="hw-mem-detail">Dedicated Video Memory</span>
                        </div>
                        <div class="hw-bar-track vram">
                          <div class="hw-bar-fill vram" style="width: 100%"></div>
                        </div>
                      </div>
                    </div>
                  </div>

                  <div class="hw-card-v2 hw-disk-card" style="animation-delay: 140ms">
                    <div class="hw-head-v2">
                      <div class="hw-title-group">
                        <span class="hw-icon-wrap"><Icon name="disk" size={15} /></span>
                        <span class="hw-card-title">Disk</span>
                        <div class="hw-tip-wrap">
                          <button type="button" class="hw-tip-badge" aria-label="Disk Info">?</button>
                          <div class="hw-tooltip">
                            Primary storage drive capacity, used space, and available free space for local models and cache.
                          </div>
                        </div>
                      </div>
                      <span class="hw-meta-pill">
                        {#if $hardwareInfo?.disk_total_gb}
                          {diskPercent}% used{diskMount ? ` · ${diskMount}` : ''}
                        {:else}
                          Storage
                        {/if}
                      </span>
                    </div>

                    <div class="hw-mem-subcard">
                      <div class="hw-mem-subcard-head">
                        <div class="hw-mem-type">
                          {#if $hardwareInfo?.disk_total_gb}
                            <span class="hw-mem-exact">{diskUsedGb} GB</span>
                            <span class="hw-mem-detail">/ {diskTotalGb} GB</span>
                          {:else}
                            <span class="hw-mem-exact">—</span>
                          {/if}
                        </div>
                        <span class="hw-mem-detail">
                          {$hardwareInfo?.disk_total_gb ? `${diskFreeGb} GB free` : 'Rebuild backend'}
                        </span>
                      </div>
                      <div class="hw-bar-track">
                        <div class="hw-bar-fill" style="width: {diskPercent}%"></div>
                      </div>
                    </div>
                  </div>

                  <div class="hw-card-v2 hw-gpu-card" class:is-disabled={!gpuEnabled} style="animation-delay: 180ms">
                    <div class="hw-head-v2">
                      <div class="hw-title-group">
                        <span class="hw-icon-wrap gpu"><Icon name="gpu" size={18} /></span>
                        <span class="hw-card-title">GPUs</span>
                        <div class="hw-tip-wrap">
                          <button type="button" class="hw-tip-badge" aria-label="GPU Info">?</button>
                          <div class="hw-tooltip">
                            Your Graphics Processing Unit (GPU), hardware acceleration backend, compute capabilities, and dedicated video memory.
                          </div>
                        </div>
                      </div>

                      <div class="pill-segmented-toggle" role="group" aria-label="GPU Acceleration">
                        <div class="pill-slider" class:on={gpuEnabled} class:off={!gpuEnabled}></div>
                        <button
                          type="button"
                          class="pill-seg-btn"
                          class:active={gpuEnabled}
                          onclick={() => toggleGpu(true)}
                          aria-pressed={gpuEnabled}
                        >
                          ON
                        </button>
                        <button
                          type="button"
                          class="pill-seg-btn"
                          class:active={!gpuEnabled}
                          onclick={() => toggleGpu(false)}
                          aria-pressed={!gpuEnabled}
                        >
                          OFF
                        </button>
                      </div>
                    </div>

                    <div class="hw-main-spec">
                      <div class="hw-spec-name">{$hardwareInfo.gpu_name}</div>
                      <div class="hw-spec-sub">
                        {!hasUsableGpu
                          ? 'Software / CPU Only · No dedicated VRAM detected'
                          : gpuEnabled
                            ? 'Hardware Acceleration Active · Direct VRAM Offloading'
                            : 'Hardware Acceleration Disabled · Bypassed to CPU Offload'}
                      </div>
                    </div>

                    {#if ($hardwareInfo.gpus?.filter(g => g.vram_mb > 0).length ?? 0) > 1}
                      {@const allGpus = $hardwareInfo.gpus ?? []}
                      {@const activeVramGb = (allGpus.filter(g => isGpuSelected(g.index, g.is_integrated)).reduce((s, g) => s + g.vram_mb, 0) / 1024).toFixed(1)}
                      <div class="hw-gpu-subpanels" style="margin-bottom: 10px;">
                        <div class="hw-gpu-subcard" style="grid-column: 1 / -1;">
                          <div style="display:flex;align-items:center;justify-content:space-between;margin-bottom:8px;">
                            <span class="hw-gpu-sub-label">Multi-GPU ({activeVramGb} GB Active)</span>
                            <div class="pill-segmented-toggle" role="group" aria-label="Split Mode" style="height:24px;">
                              <button type="button" class="pill-seg-btn" class:active={multiGpuPrefs.splitMode === 'layer'} onclick={() => setSplitMode('layer')} style="font-size:11px;padding:0 8px;">Layer</button>
                              <button type="button" class="pill-seg-btn" class:active={multiGpuPrefs.splitMode === 'row'} onclick={() => setSplitMode('row')} style="font-size:11px;padding:0 8px;">Row</button>
                            </div>
                          </div>
                          <div style="display:flex;flex-direction:column;gap:6px;">
                            {#each allGpus as gpu (gpu.index)}
                              {@const checked = isGpuSelected(gpu.index, gpu.is_integrated)}
                              <div style="display:flex;align-items:center;justify-content:space-between;font-size:12px;opacity:{checked ? 1 : 0.5};">
                                <span style="display:flex;align-items:center;gap:6px;">
                                  <span>#{gpu.index} {gpu.name}</span>
                                  {#if gpu.is_integrated}
                                    <span style="font-size:10px;opacity:0.65;">(iGPU)</span>
                                  {/if}
                                </span>
                                <span style="display:flex;align-items:center;gap:8px;">
                                  <span style="opacity:0.7;">{(gpu.vram_mb / 1024).toFixed(1)} GB · {gpu.backend}</span>
                                  <button type="button" class="pill-seg-btn" class:active={checked} onclick={() => toggleGpuIndex(gpu.index)} style="font-size:10px;padding:2px 8px;border-radius:999px;border:1px solid rgba(255,255,255,0.12);">
                                    {checked ? 'ON' : 'OFF'}
                                  </button>
                                </span>
                              </div>
                            {/each}
                          </div>
                        </div>
                      </div>
                    {/if}

                    <div class="hw-gpu-subpanels">
                      <div class="hw-gpu-subcard">
                        <span class="hw-gpu-sub-label">Compute Backend</span>
                        <div class="hw-gpu-sub-value">
                          <span>{gpuBackend}</span>
                        </div>
                      </div>

                      <div class="hw-gpu-subcard">
                        <span class="hw-gpu-sub-label">Dedicated VRAM</span>
                        <div class="hw-gpu-sub-value">{vramExactGb} GB</div>
                      </div>

                      <div class="hw-gpu-subcard">
                        <span class="hw-gpu-sub-label">Compute Status</span>
                        <div class="hw-gpu-sub-value status">
                          {!hasUsableGpu
                            ? 'CPU Only (No GPU Offload)'
                            : gpuEnabled
                              ? 'Active (CUDA / DirectML)'
                              : 'Off (CPU Engine)'}
                        </div>
                      </div>
                    </div>
                  </div>
                </div>
              {:else}
                <div class="hw-card hw-empty" style="animation-delay: 60ms">
                  <div class="hw-icon"><Icon name="alert" size={20} /></div>
                  <div class="hw-id">
                    <span class="hw-name">No hardware data</span>
                    <span class="hw-sub">Hardware is read by the desktop backend during startup. Launch the app to see it here.</span>
                  </div>
                </div>
              {/if}
            {:else if tab === 'logs'}
              <LogsPanel />
            {/if}
          </div>
        {/key}
      </div>
    </div>
  </div>
</div>

<style>
  .general-container {
    display: flex;
    flex-direction: column;
    gap: 7px;
    width: 100%;
    max-width: 600px;
  }

  .settings-nav-item :global(svg) {
    overflow: visible;
  }

  .nav-item-general.is-animating :global(.slider-knob-1),
  .nav-item-general.is-animating :global(.slider-knob-3) {
    animation: sliderKnobBottomToTop 1.08s linear both;
  }

  .nav-item-general.is-animating :global(.slider-track-1),
  .nav-item-general.is-animating :global(.slider-track-3) {
    animation: sliderTrackBottomToTop 1.08s linear both;
  }

  .nav-item-general.is-animating :global(.slider-knob-2) {
    animation: sliderKnobTopToBottom 1.08s linear both;
  }

  .nav-item-general.is-animating :global(.slider-track-2) {
    animation: sliderTrackTopToBottom 1.08s linear both;
  }

  @keyframes sliderKnobBottomToTop {
    0% {
      transform: translateY(0);
      animation-timing-function: cubic-bezier(0.76, 0, 0.24, 1);
    }
    45% {
      transform: translateY(-8px);
    }
    55% {
      transform: translateY(-8px);
      animation-timing-function: cubic-bezier(0.76, 0, 0.24, 1);
    }
    100% {
      transform: translateY(0);
    }
  }

  @keyframes sliderTrackBottomToTop {
    0% {
      stroke-dashoffset: 9.3;
      animation-timing-function: cubic-bezier(0.76, 0, 0.24, 1);
    }
    45% {
      stroke-dashoffset: 17.3;
    }
    55% {
      stroke-dashoffset: 17.3;
      animation-timing-function: cubic-bezier(0.76, 0, 0.24, 1);
    }
    100% {
      stroke-dashoffset: 9.3;
    }
  }

  @keyframes sliderKnobTopToBottom {
    0% {
      transform: translateY(0);
      animation-timing-function: cubic-bezier(0.76, 0, 0.24, 1);
    }
    45% {
      transform: translateY(8px);
    }
    55% {
      transform: translateY(8px);
      animation-timing-function: cubic-bezier(0.76, 0, 0.24, 1);
    }
    100% {
      transform: translateY(0);
    }
  }

  @keyframes sliderTrackTopToBottom {
    0% {
      stroke-dashoffset: 17.3;
      animation-timing-function: cubic-bezier(0.76, 0, 0.24, 1);
    }
    45% {
      stroke-dashoffset: 9.3;
    }
    55% {
      stroke-dashoffset: 9.3;
      animation-timing-function: cubic-bezier(0.76, 0, 0.24, 1);
    }
    100% {
      stroke-dashoffset: 17.3;
    }
  }

  .nav-item-appearance.is-animating :global(.palette-group) {
    transform-origin: 12px 12px;
    animation: paletteTilt 1.04s cubic-bezier(0.22, 1, 0.36, 1) both;
  }

  .nav-item-appearance.is-animating :global(.palette-dot-1) {
    transform-origin: 13.5px 6.5px;
    animation: paletteDotPop 0.72s cubic-bezier(0.32, 1.28, 0.56, 1) 0.04s both;
  }

  .nav-item-appearance.is-animating :global(.palette-dot-2) {
    transform-origin: 17.5px 10.5px;
    animation: paletteDotPop 0.72s cubic-bezier(0.32, 1.28, 0.56, 1) 0.12s both;
  }

  .nav-item-appearance.is-animating :global(.palette-dot-3) {
    transform-origin: 6.5px 12.5px;
    animation: paletteDotPop 0.72s cubic-bezier(0.32, 1.28, 0.56, 1) 0.2s both;
  }

  .nav-item-appearance.is-animating :global(.palette-dot-4) {
    transform-origin: 8.5px 7.5px;
    animation: paletteDotPop 0.72s cubic-bezier(0.32, 1.28, 0.56, 1) 0.28s both;
  }

  @keyframes paletteTilt {
    0% {
      transform: rotate(0deg) scale(1);
      animation-timing-function: cubic-bezier(0.76, 0, 0.24, 1);
    }
    34% {
      transform: rotate(-18deg) scale(1.08);
      animation-timing-function: cubic-bezier(0.76, 0, 0.24, 1);
    }
    66% {
      transform: rotate(10deg) scale(1.04);
      animation-timing-function: cubic-bezier(0.32, 1.28, 0.56, 1);
    }
    84% {
      transform: rotate(-4deg) scale(1);
    }
    100% {
      transform: rotate(0deg) scale(1);
    }
  }

  @keyframes paletteDotPop {
    0% {
      transform: scale(1);
    }
    35% {
      transform: scale(2.1);
    }
    68% {
      transform: scale(0.75);
    }
    100% {
      transform: scale(1);
    }
  }

  .nav-item-dependencies.is-animating :global(.cube-body) {
    transform-origin: 12px 19px;
    animation: cubeBodyCushion 1.02s cubic-bezier(0.22, 1, 0.36, 1) both;
  }

  .nav-item-dependencies.is-animating :global(.cube-lid) {
    transform-origin: 12px 7px;
    animation: cubeLidPop 1.02s cubic-bezier(0.22, 1, 0.36, 1) both;
  }

  .nav-item-dependencies :global(.cube-core) {
    opacity: 0;
    transform-origin: 12px 10.5px;
    transform: scale(0.2);
  }

  .nav-item-dependencies.is-animating :global(.cube-core) {
    animation: cubeCoreRise 1.02s cubic-bezier(0.22, 1, 0.36, 1) both;
  }

  @keyframes cubeBodyCushion {
    0% {
      transform: translateY(0) scaleX(1) scaleY(1);
    }
    14% {
      transform: translateY(0.8px) scaleX(1.06) scaleY(0.92);
    }
    38% {
      transform: translateY(-0.6px) scaleX(0.97) scaleY(1.03);
    }
    68% {
      transform: translateY(0.9px) scaleX(1.05) scaleY(0.94);
    }
    84% {
      transform: translateY(-0.2px) scaleX(0.99) scaleY(1.01);
    }
    100% {
      transform: translateY(0) scaleX(1) scaleY(1);
    }
  }

  @keyframes cubeLidPop {
    0% {
      transform: translateY(0) rotate(0deg) scale(1);
    }
    14% {
      transform: translateY(0.8px) rotate(0deg) scaleX(1.05) scaleY(0.94);
    }
    40% {
      transform: translateY(-4.6px) rotate(-8deg) scale(1.04);
    }
    68% {
      transform: translateY(0.8px) rotate(3deg) scaleX(1.04) scaleY(0.95);
    }
    82% {
      transform: translateY(-1px) rotate(-1.5deg) scale(1);
    }
    100% {
      transform: translateY(0) rotate(0deg) scale(1);
    }
  }

  @keyframes cubeCoreRise {
    0%, 14% {
      opacity: 0;
      transform: translateY(2px) scale(0.2);
    }
    40% {
      opacity: 1;
      transform: translateY(-2.2px) scale(1.15);
    }
    62% {
      opacity: 0.9;
      transform: translateY(0.4px) scale(0.85);
    }
    74%, 100% {
      opacity: 0;
      transform: translateY(2px) scale(0.2);
    }
  }

  .nav-item-hardware.is-animating :global(.cpu-chip) {
    transform-origin: 12px 12px;
    animation: cpuChipPulse 0.96s cubic-bezier(0.22, 1, 0.36, 1) both;
  }

  .nav-item-hardware.is-animating :global(.cpu-core) {
    transform-origin: 12px 12px;
    animation: cpuCoreSpin 0.96s cubic-bezier(0.76, 0, 0.24, 1) both;
  }

  .nav-item-hardware.is-animating :global(.cpu-pins-top) {
    animation: cpuPinUp 0.96s cubic-bezier(0.22, 1, 0.36, 1) both;
  }

  .nav-item-hardware.is-animating :global(.cpu-pins-bottom) {
    animation: cpuPinDown 0.96s cubic-bezier(0.22, 1, 0.36, 1) both;
  }

  .nav-item-hardware.is-animating :global(.cpu-pins-left) {
    animation: cpuPinLeft 0.96s cubic-bezier(0.22, 1, 0.36, 1) both;
  }

  .nav-item-hardware.is-animating :global(.cpu-pins-right) {
    animation: cpuPinRight 0.96s cubic-bezier(0.22, 1, 0.36, 1) both;
  }

  @keyframes cpuChipPulse {
    0% {
      transform: scale(1);
    }
    16% {
      transform: scale(0.92);
    }
    46% {
      transform: scale(1.06);
    }
    74% {
      transform: scale(0.985);
    }
    100% {
      transform: scale(1);
    }
  }

  @keyframes cpuCoreSpin {
    0% {
      transform: rotate(0deg) scale(1);
    }
    18% {
      transform: rotate(-10deg) scale(0.84);
    }
    54% {
      transform: rotate(98deg) scale(1.22);
    }
    78% {
      transform: rotate(88deg) scale(0.96);
    }
    100% {
      transform: rotate(90deg) scale(1);
    }
  }

  @keyframes cpuPinUp {
    0%, 14% { transform: translateY(0); }
    44% { transform: translateY(-2px); }
    72% { transform: translateY(0.4px); }
    100% { transform: translateY(0); }
  }

  @keyframes cpuPinDown {
    0%, 14% { transform: translateY(0); }
    44% { transform: translateY(2px); }
    72% { transform: translateY(-0.4px); }
    100% { transform: translateY(0); }
  }

  @keyframes cpuPinLeft {
    0%, 14% { transform: translateX(0); }
    44% { transform: translateX(-2px); }
    72% { transform: translateX(0.4px); }
    100% { transform: translateX(0); }
  }

  @keyframes cpuPinRight {
    0%, 14% { transform: translateX(0); }
    44% { transform: translateX(2px); }
    72% { transform: translateX(-0.4px); }
    100% { transform: translateX(0); }
  }

  .hw-grid-v2 {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 8px;
    width: 100%;
    max-width: 720px;
  }

  .hw-card-v2 {
    background: var(--glass-card-bg);
    border: none;
    backdrop-filter: blur(22px);
    -webkit-backdrop-filter: blur(22px);
    border-radius: 17px;
    padding: 11px 13px;
    display: flex;
    flex-direction: column;
    gap: 7px;
    transition: background 220ms ease;
    animation: settings-card-in 0.5s var(--ease) both;
  }

  .hw-card-v2:hover {
    background: var(--glass-card-hover);
  }

  .hw-head-v2 {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
  }

  .hw-title-group {
    display: flex;
    align-items: center;
    gap: 7px;
  }

  .hw-icon-wrap {
    width: 26px;
    height: 26px;
    border-radius: 9px;
    background: var(--glass-card-sub-bg);
    display: flex;
    align-items: center;
    justify-content: center;
    color: var(--glass-text);
    flex-shrink: 0;
  }

  .hw-icon-wrap.gpu {
    background: var(--glass-card-sub-bg);
  }

  .hw-card-title {
    font-size: 13.5px;
    font-weight: 800;
    letter-spacing: -0.25px;
    color: var(--glass-text);
  }

  .hw-tip-wrap {
    position: relative;
    display: inline-flex;
    align-items: center;
  }

  .hw-tip-badge {
    width: 17px;
    height: 17px;
    border-radius: 50%;
    border: none;
    background: var(--glass-card-sub-bg);
    color: var(--glass-text-dim);
    font-family: var(--font-sans);
    font-size: 10px;
    font-weight: 700;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    cursor: help;
    transition: all var(--t-fast);
    padding: 0;
  }

  .hw-tip-badge:hover {
    color: #ffffff;
    background: rgba(255, 255, 255, 0.18);
  }

  .hw-tooltip {
    position: absolute;
    bottom: calc(100% + 8px);
    left: 50%;
    transform: translateX(-50%) translateY(4px);
    background: #0d0d0d !important;
    border: none !important;
    border-radius: 18px !important;
    padding: 10px 14px;
    font-size: 11px;
    line-height: 1.45;
    color: #e8e8e8;
    white-space: normal;
    width: max-content;
    max-width: 270px;
    box-shadow: 0 16px 40px rgba(0, 0, 0, 0.95), 0 0 1px rgba(255, 255, 255, 0.08) !important;
    pointer-events: none;
    opacity: 0;
    transition: opacity 180ms ease, transform 180ms ease;
    z-index: 100;
  }

  .hw-tip-wrap:hover .hw-tooltip {
    opacity: 1;
    transform: translateX(-50%) translateY(0);
  }

  .hw-pills-row {
    display: flex;
    align-items: center;
    gap: 6px;
    flex-wrap: wrap;
  }

  .hw-meta-pill {
    padding: 4px 10px;
    border-radius: 999px;
    background: var(--glass-card-sub-bg);
    color: var(--glass-text-dim);
    font-family: var(--font-mono);
    font-size: 11px;
    font-weight: 600;
    white-space: nowrap;
  }

  .hw-meta-pill.combined {
    background: var(--glass-card-sub-bg);
    color: var(--glass-text);
    font-weight: 700;
  }

  .hw-main-spec {
    display: flex;
    flex-direction: column;
    gap: 3px;
  }

  .hw-spec-name {
    font-size: 13px;
    font-weight: 700;
    color: var(--glass-text);
    line-height: 1.3;
    word-break: break-word;
  }

  .hw-spec-sub {
    font-size: 10.5px;
    color: var(--glass-text-dim);
  }

  .hw-nested-panel {
    background: var(--glass-card-sub-bg);
    border: none;
    border-radius: 12px;
    padding: 7px 10px;
    display: flex;
    flex-direction: column;
    gap: 5px;
  }

  .hw-nested-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
  }

  .hw-nested-label-group {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .hw-nested-label {
    font-size: 10.5px;
    font-weight: 700;
    text-transform: uppercase;
    letter-spacing: 0.05em;
    color: var(--glass-text-dim);
  }

  .hw-arch-badge {
    background: var(--glass-card-sub-bg);
    color: var(--glass-text);
    font-family: var(--font-mono);
    font-size: 11px;
    font-weight: 700;
    padding: 2px 8px;
    border-radius: 7px;
  }

  .hw-nested-meta {
    font-size: 10.5px;
    color: var(--glass-text-faint);
  }

  .hw-sub-chips-grid {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }

  .hw-sub-chip {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    background: var(--glass-card-sub-bg);
    border-radius: 9px;
    padding: 5px 11px;
    font-family: var(--font-mono);
    font-size: 11px;
    font-weight: 600;
    color: var(--glass-text);
  }

  .hw-memory-panels {
    display: flex;
    flex-direction: column;
    gap: 5px;
  }

  .hw-mem-subcard {
    background: var(--glass-card-sub-bg);
    border: none;
    border-radius: 12px;
    padding: 7px 10px;
    display: flex;
    flex-direction: column;
    gap: 5px;
  }

  .hw-mem-subcard-head {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: 8px;
  }

  .hw-mem-type {
    display: inline-flex;
    align-items: baseline;
    gap: 6px;
  }

  .hw-mem-tag {
    font-size: 11px;
    font-weight: 700;
    color: var(--glass-text-dim);
    text-transform: uppercase;
    letter-spacing: 0.05em;
  }

  .hw-mem-exact {
    font-family: var(--font-mono);
    font-size: 12.5px;
    font-weight: 700;
    color: var(--glass-text);
  }

  .hw-mem-detail {
    font-family: var(--font-mono);
    font-size: 10px;
    color: var(--glass-text-dim);
  }

  .hw-bar-track {
    height: 4px;
    background: rgba(255, 255, 255, 0.07);
    border-radius: 999px;
    overflow: hidden;
  }

  .hw-bar-fill {
    height: 100%;
    background: #ffffff;
    border-radius: 999px;
    transition: width 0.4s var(--ease);
  }

  .hw-bar-fill.vram {
    background: linear-gradient(90deg, #ffffff, #888888);
  }

  .hw-card-v2.hw-gpu-card,
  .hw-card-v2.hw-disk-card {
    grid-column: 1 / -1;
  }

  .pill-segmented-toggle {
    position: relative;
    display: inline-flex;
    align-items: center;
    background: rgba(255, 255, 255, 0.08);
    border: none;
    border-radius: 9999px;
    padding: 3px;
    height: 32px;
    width: 114px;
    box-sizing: border-box;
    user-select: none;
    flex-shrink: 0;
  }

  .pill-slider {
    position: absolute;
    top: 3px;
    bottom: 3px;
    left: 3px;
    width: 52px;
    background: #ffffff;
    border-radius: 9999px;
    box-shadow: 0 2px 8px rgba(0, 0, 0, 0.4);
    transition: transform 240ms cubic-bezier(0.22, 1, 0.36, 1);
    pointer-events: none;
    z-index: 1;
  }

  .pill-slider.on {
    transform: translateX(0);
  }

  .pill-slider.off {
    transform: translateX(54px);
  }

  .pill-seg-btn {
    position: relative;
    z-index: 2;
    flex: 1;
    height: 100%;
    border: none;
    background: transparent;
    font-family: var(--font-sans);
    font-size: 11px;
    font-weight: 700;
    letter-spacing: 0.03em;
    color: #666666;
    cursor: pointer;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    transition: color 180ms ease;
    padding: 0;
  }

  .pill-seg-btn.active {
    color: #000000;
  }

  .hw-gpu-subpanels {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: 6px;
  }

  .hw-gpu-subpanels.single {
    grid-template-columns: 1fr;
  }

  @media (max-width: 800px) {
    .hw-gpu-subpanels {
      grid-template-columns: 1fr;
    }
  }

  .hw-gpu-subcard {
    background: var(--glass-card-sub-bg);
    border: none;
    border-radius: 12px;
    padding: 7px 9px;
    display: flex;
    flex-direction: column;
    gap: 2px;
    transition: background 260ms ease;
  }

  .hw-gpu-sub-label {
    font-size: 10.5px;
    font-weight: 600;
    color: var(--glass-text-dim);
    text-transform: uppercase;
    letter-spacing: 0.04em;
  }

  .hw-gpu-sub-value {
    font-family: var(--font-mono);
    font-size: 13px;
    font-weight: 700;
    color: var(--glass-text);
    display: inline-flex;
    align-items: center;
    gap: 7px;
  }

  .hw-gpu-sub-value.status {
    font-family: var(--font-sans);
    font-size: 12px;
  }

  .hw-card-v2.hw-gpu-card.is-disabled {
    background: rgba(24, 24, 24, 0.36) !important;
    border: none !important;
  }

  .hw-card-v2.hw-gpu-card.is-disabled .hw-card-title,
  .hw-card-v2.hw-gpu-card.is-disabled .hw-spec-name,
  .hw-card-v2.hw-gpu-card.is-disabled .hw-gpu-sub-value,
  .hw-card-v2.hw-gpu-card.is-disabled .hw-icon-wrap {
    color: #484848 !important;
  }

  .hw-card-v2.hw-gpu-card.is-disabled .hw-icon-wrap {
    background: rgba(255, 255, 255, 0.02) !important;
  }

  .hw-card-v2.hw-gpu-card.is-disabled .hw-spec-sub,
  .hw-card-v2.hw-gpu-card.is-disabled .hw-gpu-sub-label {
    color: #353535 !important;
  }

  .hw-card-v2.hw-gpu-card.is-disabled .hw-gpu-subcard {
    background: rgba(18, 18, 18, 0.36) !important;
    border: none !important;
  }

  .dep-tab-wrapper {
    display: flex;
    flex-direction: column;
    gap: 18px;
    width: 100%;
  }

  .dep-action-header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 16px;
    padding-bottom: 4px;
  }

  .dep-section-title {
    margin: 0;
    font-size: 16px;
    font-weight: 700;
    color: #ffffff;
    letter-spacing: -0.01em;
  }

  .dep-section-sub {
    margin: 2px 0 0;
    font-size: 12.5px;
    color: var(--text-dim);
  }

  .dep-check-updates-btn {
    border: none;
    border-radius: 999px;
    padding: 8px 18px;
    background: rgba(255, 255, 255, 0.1);
    color: #ffffff;
    font-family: var(--font-sans);
    font-size: 12.5px;
    font-weight: 600;
    cursor: pointer;
    display: inline-flex;
    align-items: center;
    gap: 8px;
    flex-shrink: 0;
    transition: all 0.2s cubic-bezier(0.2, 0.8, 0.2, 1);
  }

  .dep-check-updates-btn:hover:not(:disabled) {
    background: #ffffff;
    color: #000000;
    transform: translateY(-1px);
    box-shadow: 0 4px 16px rgba(255, 255, 255, 0.2);
  }

  .dep-check-updates-btn:disabled {
    opacity: 0.6;
    cursor: default;
  }

  .dep-check-icon.spin {
    display: inline-flex;
    animation: spin 1s linear infinite;
  }

  .dep-alert-banner,
  .dep-alert-banner.update,
  .dep-alert-banner.ready {
    background: var(--glass-card-bg);
    backdrop-filter: blur(22px);
    -webkit-backdrop-filter: blur(22px);
    border: none !important;
  }

  .dep-alert-banner {
    display: flex;
    align-items: center;
    gap: 14px;
    padding: 14px 18px;
    border-radius: 24px;
    animation: settings-card-in 0.4s var(--ease) both;
  }

  .dep-alert-banner.error {
    background: #1c1414;
    border: none !important;
    color: #e06060;
  }

  .dep-alert-icon {
    width: 36px;
    height: 36px;
    border-radius: 12px;
    background: rgba(255, 255, 255, 0.08);
    border: none !important;
    display: flex;
    align-items: center;
    justify-content: center;
    color: #ffffff;
    flex-shrink: 0;
  }

  .dep-alert-icon.check {
    background: rgba(255, 255, 255, 0.12);
    color: #ffffff;
  }

  .dep-alert-body {
    flex: 1;
    display: flex;
    flex-direction: column;
    gap: 3px;
  }

  .dep-alert-title-row {
    display: flex;
    align-items: center;
    gap: 10px;
    flex-wrap: wrap;
  }

  .dep-alert-title {
    font-size: 13.5px;
    font-weight: 700;
    color: #ffffff;
  }

  .dep-update-showcase,
  .dep-update-showcase.not-installed {
    background: var(--glass-card-bg);
    backdrop-filter: blur(22px);
    -webkit-backdrop-filter: blur(22px);
    border: none !important;
    border-radius: 28px;
    padding: 18px 20px;
    gap: 12px;
    display: flex;
    flex-direction: column;
    animation: settings-card-in 0.4s var(--ease) both;
  }

  .dep-update-header {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 18px;
    flex-wrap: wrap;
  }

  .dep-update-title-col {
    display: flex;
    flex-direction: column;
    gap: 4px;
    min-width: 0;
    flex: 1;
  }

  .dep-update-badge {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 3px 10px;
    border-radius: 999px;
    background: rgba(255, 255, 255, 0.1);
    color: #ffffff;
    font-size: 10.5px;
    font-weight: 700;
    letter-spacing: 0.06em;
    width: fit-content;
    margin-bottom: 2px;
  }

  .dep-update-badge.red {
    background: rgba(255, 80, 80, 0.15);
    color: #ff6060;
  }

  .dep-update-name {
    margin: 0;
    font-size: 18px;
    font-weight: 700;
    color: #ffffff;
    letter-spacing: -0.01em;
  }

  .dep-update-date {
    font-size: 13px;
    font-weight: 500;
    color: var(--text-dim);
  }

  .dep-update-sub {
    margin: 0;
    font-size: 12.5px;
    color: var(--text-dim);
    line-height: 1.45;
  }

  .dep-update-actions {
    display: flex;
    align-items: center;
    gap: 10px;
    flex-shrink: 0;
  }

  .dep-btn-install {
    border: none;
    border-radius: 999px;
    padding: 10px 22px;
    background: #ffffff;
    color: #000000;
    font-family: var(--font-sans);
    font-size: 13px;
    font-weight: 700;
    cursor: pointer;
    display: inline-flex;
    align-items: center;
    gap: 8px;
    transition: all 0.2s cubic-bezier(0.2, 0.8, 0.2, 1);
  }

  .dep-btn-install:hover:not(:disabled) {
    transform: translateY(-1px) scale(1.02);
    box-shadow: 0 4px 20px rgba(255, 255, 255, 0.3);
  }

  .dep-btn-install:disabled {
    opacity: 0.6;
    cursor: default;
  }

  .dep-changelog-box {
    display: flex;
    flex-direction: column;
    gap: 10px;
    padding: 14px 16px;
    border-radius: 14px;
    background: rgba(255, 255, 255, 0.04);
    border: none !important;
  }

  .dep-changelog-box.compact {
    margin-top: -6px;
  }

  .dep-changelog-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
  }

  .dep-changelog-title {
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: 12px;
    font-weight: 700;
    color: #ffffff;
    text-transform: uppercase;
    letter-spacing: 0.04em;
  }

  .dep-changelog-link {
    border: none;
    background: none;
    color: var(--text-dim);
    font-size: 11.5px;
    font-weight: 600;
    cursor: pointer;
    display: inline-flex;
    align-items: center;
    gap: 4px;
    padding: 0;
    transition: color 0.15s ease;
  }

  .dep-changelog-link:hover {
    color: #ffffff;
  }

  .dep-changelog-toggle-btn {
    border: none;
    background: rgba(255, 255, 255, 0.08);
    color: #cccccc;
    font-size: 11.5px;
    font-weight: 600;
    padding: 3px 10px;
    border-radius: 999px;
    cursor: pointer;
    display: inline-flex;
    align-items: center;
    gap: 5px;
    transition: all 0.15s ease;
  }

  .dep-changelog-toggle-btn:hover {
    background: rgba(255, 255, 255, 0.15);
    color: #ffffff;
  }

  .dep-changelog-list {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .dep-change-row {
    display: flex;
    align-items: baseline;
    gap: 8px;
    font-size: 12.5px;
    line-height: 1.45;
  }

  .dep-tag {
    font-family: var(--font-mono);
    font-size: 10px;
    font-weight: 700;
    text-transform: uppercase;
    padding: 1px 6px;
    border-radius: 6px;
    background: rgba(255, 255, 255, 0.08);
    color: #b0b0b0;
    flex-shrink: 0;
  }

  .dep-dot {
    color: var(--text-dim);
    flex-shrink: 0;
  }

  .dep-change-text {
    color: #dddddd;
  }

  .dep-card-action-row {
    margin-top: 14px;
    display: flex;
  }

  .dep-card-update-btn {
    width: 100%;
    padding: 9px 14px;
    border: none;
    border-radius: 12px;
    background: rgba(255, 255, 255, 0.1);
    color: #ffffff;
    font-family: var(--font-sans);
    font-size: 12px;
    font-weight: 600;
    cursor: pointer;
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 7px;
    transition: all 0.2s ease;
  }

  .dep-card-update-btn:hover:not(:disabled) {
    background: #ffffff;
    color: #000000;
  }

  .dep-card-update-btn:disabled {
    opacity: 0.6;
    cursor: default;
  }

  .dep-paths-list {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .dep-path-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    padding: 10px 14px;
    border-radius: 14px;
    background: rgba(255, 255, 255, 0.04);
  }

  .dep-path-info {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }

  .dep-path-label {
    font-size: 10.5px;
    font-weight: 700;
    text-transform: uppercase;
    letter-spacing: 0.05em;
    color: var(--text-dim);
  }

  .dep-path-val {
    font-family: var(--font-mono);
    font-size: 12px;
    color: #ffffff;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .dep-folder-btn {
    border: none;
    border-radius: 999px;
    padding: 5px 12px;
    background: rgba(255, 255, 255, 0.08);
    color: #ffffff;
    font-size: 11px;
    font-weight: 600;
    cursor: pointer;
    flex-shrink: 0;
    transition: all 0.15s ease;
  }

  .dep-folder-btn:hover {
    background: rgba(255, 255, 255, 0.18);
  }

  .dep-wizard-action {
    display: flex;
    margin-top: 4px;
  }

  .dep-open-wizard-btn {
    width: 100%;
    padding: 12px 18px;
    border: none;
    border-radius: 14px;
    background: rgba(255, 255, 255, 0.04);
    color: #ffffff;
    font-family: var(--font-sans);
    font-size: 13px;
    font-weight: 600;
    cursor: pointer;
    display: flex;
    align-items: center;
    justify-content: space-between;
    transition: all 0.2s cubic-bezier(0.2, 0.8, 0.2, 1);
  }

  .dep-open-wizard-btn:hover {
    background: #ffffff;
    color: #000000;
  }
</style>