<script lang="ts">
  import { onMount, tick, untrack } from 'svelte';
  import { get } from 'svelte/store';
  import { fade, fly, slide } from 'svelte/transition';
  import { cubicOut } from 'svelte/easing';
  import { cloudModel, currentView, selectCloudModel } from '../stores/config';
  import { engine, engineUnloading, models, startModel, stopModel, loadedCtx, loadedModelName, pendingCtxDrainIntro, deferCtxRingIntro, isGpuEnabled, getModelLoadPrefs, saveModelLoadPrefs } from '../stores/engine';
  import { hardwareInfo, fetchHardwareInfo } from '../stores/hardware';
  import { dependencyReport } from '../stores/dependencies';
  import Icon from './Icon.svelte';
  import PixelTriDots from './PixelTriDots.svelte';
  import Odometer from './Odometer.svelte';
  import CloudPanel from './cloud/CloudPanel.svelte';
  import { appearance } from '../stores/appearance';
  import { openrouterStore } from '../stores/openrouterStore.svelte';
  import { groqStore } from '../stores/groqStore.svelte';
  import { geminiStore } from '../stores/geminiStore.svelte';
  import { createSliderAnimator, sliderPct } from '../fx/sliderAnim';
  import type { GgufModel, VramEstimate } from '../types';

  let open = $state(false);
  let wrapEl = $state<HTMLElement | null>(null);
  let expandedModel = $state<string | null>(null);
  let busyModelId = $state<string | null>(null);
  let busyAction = $state<'run' | 'stop' | null>(null);
  let isHovered = $state(false);
  let modelLoadingInFlight = false;
  let revealCtxOnPanelOutro = false;
  let revealCtxFallbackTimer: ReturnType<typeof setTimeout> | null = null;

  function flushDeferCtxReveal() {
    if (revealCtxFallbackTimer) {
      clearTimeout(revealCtxFallbackTimer);
      revealCtxFallbackTimer = null;
    }
    if (revealCtxOnPanelOutro) {
      revealCtxOnPanelOutro = false;
      deferCtxRingIntro.set(false);
    }
  }


  const MODE_TABS = [
    { id: 'local', label: 'Local' },
    { id: 'cloud', label: 'Cloud' }
  ] as const;
  type ModeId = (typeof MODE_TABS)[number]['id'];

  let activeMode = $state<ModeId>($cloudModel ? 'cloud' : 'local');
  let segWrapEl = $state<HTMLElement | null>(null);
  let segBtnEls = $state<(HTMLButtonElement | null)[]>([null, null]);
  let segThumbX = $state(0);
  let segThumbW = $state(0);
  let segThumbReady = $state(false);

  let transitioningMode = $state(false);
  let renderedMode = $state<ModeId>($cloudModel ? 'cloud' : 'local');
  let switchTimer: ReturnType<typeof setTimeout> | null = null;

  let stageInnerEl = $state<HTMLElement | null>(null);
  let stageHeight = $state<number | null>(null);
  let stageHeightReady = $state(false);
  let isResizingHeight = $state(false);

  $effect(() => {
    if (!open || !stageInnerEl) {
      stageHeight = null;
      stageHeightReady = false;
      isResizingHeight = false;
      return;
    }

    const el = stageInnerEl;
    let readyTimer: ReturnType<typeof setTimeout> | null = null;
    let currentHeight: number | null = null;
    let ready = false;

    const updateHeight = () => {
      const next = el.offsetHeight;
      if (next <= 0) return;
      if (currentHeight === null) {
        currentHeight = next;
        stageHeight = next;
        readyTimer = setTimeout(() => {
          ready = true;
          stageHeightReady = true;
        }, 50);
      } else if (Math.abs(currentHeight - next) > 0.5) {
        currentHeight = next;
        if (ready) isResizingHeight = true;
        stageHeight = next;
      }
    };

    updateHeight();

    const ro = new ResizeObserver(() => {
      updateHeight();
    });
    ro.observe(el);

    return () => {
      ro.disconnect();
      if (readyTimer) clearTimeout(readyTimer);
    };
  });

  function measureSegThumb() {
    const idx = MODE_TABS.findIndex((t) => t.id === activeMode);
    const btn = segBtnEls[idx >= 0 ? idx : 0];
    if (!btn) return;
    segThumbX = btn.offsetLeft;
    segThumbW = btn.offsetWidth;
  }

  function switchMode(next: ModeId) {
    if (activeMode === next) return;
    activeMode = next;
    transitioningMode = true;
    if (switchTimer) clearTimeout(switchTimer);
    switchTimer = setTimeout(() => {
      renderedMode = next;
      requestAnimationFrame(() => {
        transitioningMode = false;
      });
    }, 150);
  }

  $effect(() => {
    activeMode;
    measureSegThumb();
  });

  $effect(() => {
    if (open) {
      untrack(() => {
        const targetMode: ModeId = $cloudModel ? 'cloud' : 'local';
        if (activeMode !== targetMode || renderedMode !== targetMode) {
          activeMode = targetMode;
          renderedMode = targetMode;
        }
        measureSegThumb();
        requestAnimationFrame(() => {
          measureSegThumb();
          setTimeout(() => {
            segThumbReady = true;
          }, 50);
        });
      });
    } else {
      segThumbReady = false;
    }
  });


  const listModels = $derived($models ?? []);

  const gpuOffloadSupported = $derived.by(() => {
    if (!isGpuEnabled()) return false;
    const hw = $hardwareInfo;
    if (!hw) return false;
    const hasUsable = hw.has_usable_gpu ?? !(hw.gpu_vram_mb === 0 && hw.compute_cap == null);
    if (!hasUsable) return false;
    const dep = $dependencyReport;
    if (dep && dep.installed && dep.recommended_backend === 'cpu') return false;
    return true;
  });


  let ctx = $state(8192);
  let ctxVisual = $state(8192);
  let ctxAnimating = $state(false);
  let batch = $state(512);
  let gpuLayers = $state(
    typeof localStorage !== 'undefined' && localStorage.getItem('smills_gpu_enabled') === '0' ? 0 : 99,
  );
  let threads = $state(4);

  let vramEstimate = $state<VramEstimate | null>(null);

  const ctxMax = $derived(vramEstimate?.context_length ?? 32768);
  const threadsMax = $derived(
    Math.max(2, Math.min(128, Math.floor(Number($hardwareInfo?.cpu_cores) || 8))),
  );

  type EditKey = 'ctx' | 'batch' | 'gpu' | 'threads';
  let editing = $state<EditKey | null>(null);
  let editValue = $state('');
  let editEl = $state<HTMLInputElement>();

  let tipData = $state<{ text: string; tip: string; top: number; left: number } | null>(null);
  let tipHideTimer: ReturnType<typeof setTimeout> | null = null;

  function portalToBody(node: HTMLElement) {
    document.body.appendChild(node);
    return {
      destroy() {
        if (node.parentNode) node.parentNode.removeChild(node);
      },
    };
  }

  function showInfoTip(e: MouseEvent, text: string, tip: string) {
    if (tipHideTimer) {
      clearTimeout(tipHideTimer);
      tipHideTimer = null;
    }
    const target = e.currentTarget as HTMLElement;
    const rect = target.getBoundingClientRect();
    const card = target.closest('.ms-popover, .lm-body') as HTMLElement | null;
    const anchor = card ? card.getBoundingClientRect() : rect;
    const tipWidth = 252;
    const leftSpace = anchor.left - 12;
    const left = leftSpace >= tipWidth + 8
      ? anchor.left - tipWidth - 12
      : Math.min(window.innerWidth - tipWidth - 12, anchor.right + 12);
    const clampedTop = Math.max(44, Math.min(rect.top + rect.height / 2, window.innerHeight - 64));
    tipData = { text, tip, top: clampedTop, left };
  }

  function hideInfoTip() {
    if (tipHideTimer) clearTimeout(tipHideTimer);
    tipHideTimer = setTimeout(() => {
      tipData = null;
      tipHideTimer = null;
    }, 90);
  }

  const ctxAnimator = createSliderAnimator({
    min: 512,
    step: 512,
    getVisual: () => ctxVisual,
    onVisual: v => (ctxVisual = v),
    onSnapped: v => (ctx = v),
    onStateChange: v => (ctxAnimating = v),
  });
  const stopCtxAnim = ctxAnimator.stop;
  const animateCtxTo = (target: number) => ctxAnimator.animateTo(target, ctxMax);

  let invokeFn: ((cmd: string, args?: Record<string, unknown>) => Promise<unknown>) | null = null;

  function applyLoadPrefsForModel(fileName: string) {
    const prefs = getModelLoadPrefs(fileName);
    const curEngine = get(engine);
    const nextCtx =
      curEngine.running && curEngine.running_model === fileName && get(loadedCtx) > 0
        ? get(loadedCtx)
        : prefs.ctx;
    ctx = nextCtx;
    ctxVisual = nextCtx;
    batch = prefs.batch;
    gpuLayers = isGpuEnabled() ? prefs.gpu_layers : 0;
    threads = prefs.threads ?? 4;
  }

  onMount(() => {
    fetchHardwareInfo();
    const curEngine = get(engine);
    if (curEngine.running && curEngine.running_model) {
      applyLoadPrefsForModel(curEngine.running_model);
    }
    if ($cloudModel?.startsWith('groq:')) {
      groqStore.ensureInitialized();
    } else if ($cloudModel?.startsWith('gemini:')) {
      geminiStore.ensureInitialized();
    }
    import('@tauri-apps/api/core')
      .then(async core => {
        invokeFn = core.invoke;
        try {
          const status = (await invokeFn('engine_status')) as any;
          const cur = get(engine);
          if (status && (status.running !== cur.running || status.running_model !== cur.running_model)) {
            engine.set(status);
          }
        } catch {}
      })
      .catch(() => {
        invokeFn = null;
      });
  });

  const activeModelObj = $derived(listModels.find(m => m.file_name === expandedModel) || null);

  let estimateTimer: ReturnType<typeof setTimeout> | null = null;

  async function updateEstimate() {
    if (!activeModelObj) return;
    try {
      if (invokeFn) {
        vramEstimate = (await invokeFn('estimate_vram', {
          fileName: activeModelObj.file_name,
          ctx,
          batch: untrack(() => batch),
        })) as VramEstimate;
      }
    } catch {

    }
  }

  $effect(() => {
    if (!ctxAnimating && vramEstimate && ctx > ctxMax) {
      ctx = ctxMax;
      ctxVisual = ctxMax;
    }
    if (!Number.isFinite(threads) || threads < 1) {
      threads = 1;
    } else if (threads > threadsMax) {
      threads = threadsMax;
    }
  });

  $effect(() => {
    if (expandedModel && !ctxAnimating && ctx && batch) {
      saveModelLoadPrefs(expandedModel, {
        ctx,
        batch,
        gpu_layers: gpuLayers,
        threads,
      });
    }
  });

  $effect(() => {
    const file = activeModelObj?.file_name;
    const _ctx = ctx;
    const _gpu = gpuLayers;
    if (!file || ctxAnimating || !_ctx) return;
    if (estimateTimer) clearTimeout(estimateTimer);
    estimateTimer = setTimeout(() => {
      estimateTimer = null;
      updateEstimate();
    }, 100);
    return () => {
      if (estimateTimer) {
        clearTimeout(estimateTimer);
        estimateTimer = null;
      }
    };
  });

  function fmtNum(n: number): string {
    return Math.round(n).toLocaleString('en-US').replace(/,/g, ' ');
  }

  function cleanModelName(fileName: string): string {
    return fileName
      .replace(/-\d{5}-of-\d{5}(?=\.gguf$)/i, '')
      .replace(/\.gguf$/i, '')
      .replace(/[-_.](IQ\d_[A-Z0-9]+|Q\d_[A-Z0-9_]+|F16|BF16|Q8_0|Q4_0|Q4_1).*$/i, '');
  }

  function getQuant(m: GgufModel): string {
    if (m.quant) return m.quant;
    const match = m.file_name.match(/(IQ\d_[A-Z0-9]+|Q\d_[A-Z0-9_]+|F16|BF16|Q8_0|Q4_0|Q4_1)/i);
    return match ? match[1].toUpperCase() : 'IQ4_XS';
  }

  const activeFileName = $derived(
    $engine.running && $engine.running_model
      ? $engine.running_model
      : (busyModelId || null)
  );

  const cloudModelDisplayName = $derived.by(() => {
    if (!$cloudModel) return null;
    if ($cloudModel.startsWith('groq:')) {
      const rawId = $cloudModel.slice(5);
      const found = groqStore.models.find(m => m.id === rawId);
      if (found) return found.display_name;
      return rawId.split('/').pop() || rawId;
    }
    if ($cloudModel.startsWith('gemini:')) {
      const rawId = $cloudModel.slice(7);
      const found = geminiStore.models.find(m => m.id === rawId);
      if (found) return found.display_name;
      return rawId.split('/').pop() || rawId;
    }
    const found = openrouterStore.models.find(m => m.id === $cloudModel);
    if (found) return found.display_name;

    const withoutPrefix = $cloudModel.split('/').pop() || $cloudModel;
    return withoutPrefix.replace(/:free$/i, '').replace(/\(free\)$/i, '');
  });

  const baseLabel = $derived(
    cloudModelDisplayName ?? (activeFileName ? cleanModelName(activeFileName) : 'Select Model')
  );

  function getModelSuffix(fileName: string | null): string {
    if (!fileName) return '';
    const clean = cleanModelName(fileName);
    const withoutGguf = fileName.replace(/\.gguf$/i, '');
    if (withoutGguf.length > clean.length) {
      return withoutGguf.slice(clean.length);
    }
    const match = fileName.match(/(IQ\d_[A-Z0-9]+|Q\d_[A-Z0-9_]+|F16|BF16|Q8_0|Q4_0|Q4_1)/i);
    return match ? `-${match[1].toUpperCase()}` : '';
  }

  const suffix = $derived(
    !cloudModelDisplayName && activeFileName ? getModelSuffix(activeFileName) : ''
  );
  const suffixChars = $derived(suffix ? suffix.split('') : []);

  function toggle() {
    open = !open;
    if (!open) {
      stopCtxAnim();
      expandedModel = null;
    }
  }

  function toggleExpand(fileName: string) {
    if (expandedModel === fileName) {
      expandedModel = null;
    } else {
      expandedModel = fileName;
      applyLoadPrefsForModel(fileName);
      updateEstimate();
    }
  }

  async function startEdit(key: EditKey, val: number) {
    editing = key;
    editValue = String(val);
    await tick();
    editEl?.focus();
    editEl?.select();
  }

  function commitEdit(key: EditKey) {
    if (editing !== key) return;
    const raw = editValue.replace(/[^\d]/g, '');
    const n = parseInt(raw, 10);
    if (Number.isFinite(n)) {
      if (key === 'ctx') animateCtxTo(Math.min(ctxMax, Math.max(512, n)));
      else if (key === 'batch') batch = Math.min(2048, Math.max(64, n));
      else if (key === 'gpu') gpuLayers = Math.min(99, Math.max(0, n));
      else if (key === 'threads') threads = Math.min(threadsMax, Math.max(1, n));
    }
    editing = null;
  }

  function onEditKey(e: KeyboardEvent, key: EditKey) {
    if (e.key === 'Enter') {
      e.preventDefault();
      e.stopPropagation();
      commitEdit(key);
    } else if (e.key === 'Escape') {
      e.preventDefault();
      e.stopPropagation();
      editing = null;
    }
  }

  async function handleRun(m: GgufModel) {
    if (busyModelId !== null) return;
    busyModelId = m.file_name;
    busyAction = 'run';
    modelLoadingInFlight = true;
    const wasRunningBefore = get(engine).running;
    if (!wasRunningBefore) {
      revealCtxOnPanelOutro = true;
      deferCtxRingIntro.set(true);
    }

    try {
      const startTime = Date.now();
      let err: string | null = null;
      try {
        err = await startModel(m.file_name, {
          ctx,
          batch,
          gpu_layers: gpuOffloadSupported ? gpuLayers : 0,
          threads,
        });
      } catch {

      }

      const elapsed = Date.now() - startTime;
      if (elapsed < 600) {
        await new Promise(r => setTimeout(r, 600 - elapsed));
      }

      if (!err && get(engine).running_model === m.file_name) {
        selectCloudModel(null);
        if (!get(engine).running || get(engine).running_model !== m.file_name) {
          pendingCtxDrainIntro.set(true);
        }
        engine.update(state => ({
          ...state,
          running: true,
          running_model: m.file_name,
        }));
        loadedModelName.set(m.file_name);
      } else {
        revealCtxOnPanelOutro = false;
        deferCtxRingIntro.set(false);
      }
    } finally {
      modelLoadingInFlight = false;
      if (open) {
        open = false;
        if (revealCtxOnPanelOutro) {
          if (revealCtxFallbackTimer) clearTimeout(revealCtxFallbackTimer);
          revealCtxFallbackTimer = setTimeout(flushDeferCtxReveal, 320);
        }
      } else {
        flushDeferCtxReveal();
      }
      setTimeout(() => {
        busyModelId = null;
        busyAction = null;
      }, 260);
    }
  }

  async function handleStop(m: GgufModel) {
    if (busyModelId !== null) return;
    busyModelId = m.file_name;
    busyAction = 'stop';

    try {
      const startTime = Date.now();
      try {
        await stopModel();
      } catch {

      }

      const elapsed = Date.now() - startTime;
      if (elapsed < 600) {
        await new Promise(r => setTimeout(r, 600 - elapsed));
      }

      engine.update(state => ({
        ...state,
        running: false,
        running_model: null,
      }));
      loadedModelName.set(null);
    } finally {
      busyModelId = null;
      busyAction = null;
    }
  }

  function handleSelectCloudModel(model: { id: string }) {
    selectCloudModel(model.id);
    open = false;
  }

  function onDocClick(e: MouseEvent) {
    if (!open) return;
    const target = e.target as HTMLElement | null;
    if (!target) return;

    if (target.closest('[data-openrouter-ui="true"]')) return;
    if (wrapEl && wrapEl.contains(target)) return;

    open = false;
    expandedModel = null;
  }

  function goToModelHub() {
    open = false;
    expandedModel = null;
    $currentView = 'hub';
  }

  $effect(() => {
    document.addEventListener('pointerdown', onDocClick);
    return () => document.removeEventListener('pointerdown', onDocClick);
  });
</script>

<div class="model-select" data-openrouter-ui="true" bind:this={wrapEl}>

  <button
    class="select-model-btn"
    onclick={toggle}
    onmouseenter={() => (isHovered = true)}
    onmouseleave={() => (isHovered = false)}
    aria-expanded={open}
  >
    <span class="ms-label">
      <span class="ms-name-base">{baseLabel}</span>
      {#if suffixChars.length > 0}
        <span class="ms-suffix-wrap" class:expanded={isHovered}>
          {#each suffixChars as ch, i (i)}
            <span
              class="ms-suffix-char"
              style="--idx: {i}; --total: {suffixChars.length};"
            >{ch}</span>
          {/each}
        </span>
      {/if}
    </span>
  </button>

  {#if open}
    <div
      class="ms-panel"
      data-openrouter-ui="true"
      transition:fly={{ y: 8, duration: 220, easing: cubicOut }}
      onoutroend={() => {
        if (!modelLoadingInFlight) flushDeferCtxReveal();
      }}
    >

      <div class="ms-pill-header">
        <div class="segmented-pill" bind:this={segWrapEl}>
          <span
            class="seg-thumb"
            class:ready={segThumbReady}
            style="transform: translate3d({segThumbX}px, 0, 0); width: {segThumbW}px;"
            aria-hidden="true"
          ></span>
          {#each MODE_TABS as tab, i}
            <button
              type="button"
              class="seg-btn"
              class:active={activeMode === tab.id}
              bind:this={segBtnEls[i]}
              onclick={() => switchMode(tab.id)}
            >
              {tab.label}
            </button>
          {/each}
        </div>
      </div>


      <div
        class="ms-stage"
        class:is-blurring={transitioningMode}
        class:height-ready={stageHeightReady}
        class:is-resizing={isResizingHeight}
        style={stageHeight !== null ? `height: ${stageHeight}px;` : undefined}
        ontransitionend={(e) => {
          if (e.target === e.currentTarget && e.propertyName === 'height') {
            isResizingHeight = false;
          }
        }}
      >
        <div class="ms-stage-inner" bind:this={stageInnerEl}>
        {#if renderedMode === 'local'}
      <div class="ms-list">
        {#if listModels.length === 0}
          <div class="ms-empty">
            <div class="ms-empty-text">No local models found</div>
            <button
              type="button"
              class="ms-empty-hub-btn"
              onclick={() => {
                open = false;
                currentView.set('hub');
              }}
            >
              Open Model Hub
            </button>
          </div>
        {:else}
        {#each listModels as m (m.file_name)}
          <div
            class="ms-model-card"
            class:expanded={expandedModel === m.file_name}
            class:active={$engine.running_model === m.file_name}
          >

            <button
              type="button"
              class="ms-model-header"
              onclick={() => toggleExpand(m.file_name)}
              aria-expanded={expandedModel === m.file_name}
            >
              <div class="ms-model-title-wrap">
                <span class="ms-model-name">{cleanModelName(m.file_name)}</span>
                <span class="ms-quant-badge">{getQuant(m)}</span>
                {#if m.parts_count && m.parts_count > 1}
                  <span class="ms-quant-badge">{m.parts_count} parts</span>
                {/if}
              </div>
              <div class="ms-header-right">
                {#if $engine.running && $engine.running_model === m.file_name}
                  <span class="active-pulse-dot"></span>
                {/if}
                <span class="ms-chevron" class:rotated={expandedModel === m.file_name}>
                  <Icon name="chevron" size={12} strokeWidth={2.4} />
                </span>
              </div>
            </button>


            {#if expandedModel === m.file_name}
              <div class="ms-model-drawer" transition:slide={{ duration: 280, easing: cubicOut }}>

                <div class="lm-head">
                  <div class="lm-title">{m.file_name.replace(/-\d{5}-of-\d{5}(?=\.gguf$)/i, '')}</div>
                </div>


                <div class="lm-body">

                  <div class="lm-section">
                    <div class="lm-section-head">
                      <span class="lm-label">
                        Context
                        <span
                          class="lm-info-ico"
                          role="button"
                          tabindex="-1"
                          onmouseenter={e =>
                            showInfoTip(
                              e,
                              'How much conversation history, code, and files the model can remember at once before forgetting earlier messages.',
                              '8K is fast and light for everyday chat. 32K–64K+ is best for coding, big files, and long chats, but uses extra RAM and VRAM.',
                            )}
                          onmouseleave={hideInfoTip}
                          onclick={e => e.stopPropagation()}
                          onpointerdown={e => e.stopPropagation()}
                        >
                          <Icon name="info" size={11} strokeWidth={1.9} />
                        </span>
                        {#if vramEstimate?.context_length}
                          <button class="lm-max" onclick={() => animateCtxTo(ctxMax)}>
                            {fmtNum(ctxMax)} <span class="lm-max-dim">- max</span>
                          </button>
                        {/if}
                      </span>
                      <span class="lm-value-slot">
                        {#if editing === 'ctx'}
                          <input
                            class="lm-edit"
                            style="width: {Math.max(5, editValue.length + 1)}ch"
                            bind:this={editEl}
                            bind:value={editValue}
                            onclick={e => e.stopPropagation()}
                            onpointerdown={e => e.stopPropagation()}
                            onkeydown={e => onEditKey(e, 'ctx')}
                            onblur={() => commitEdit('ctx')}
                            spellcheck="false"
                            inputmode="numeric"
                            aria-label="Context size"
                          />
                        {:else}
                          <button class="lm-editable" onclick={e => { e.stopPropagation(); e.preventDefault(); startEdit('ctx', ctx); }}>
                            <Odometer value={fmtNum(ctx)} direction="down" duration={190} alignRight />
                          </button>
                          <span class="lm-unit">tokens</span>
                        {/if}
                      </span>
                    </div>
                    <input
                      type="range"
                      min="512"
                      max={ctxMax}
                      step={ctxAnimating ? 'any' : 512}
                      value={ctxVisual}
                      style="--pct: {sliderPct(ctxVisual, 512, ctxMax)}"
                      onpointerdown={() => stopCtxAnim()}
                      oninput={e => {
                        stopCtxAnim();
                        const v = Number((e.target as HTMLInputElement).value);
                        ctx = v;
                        ctxVisual = v;
                      }}
                      class="lm-slider"
                      aria-label="Context window"
                    />
                  </div>


                  <div class="lm-section">
                    <div class="lm-section-head">
                      <span class="lm-label">
                        Batch
                        <span
                          class="lm-info-ico"
                          role="button"
                          tabindex="-1"
                          onmouseenter={e =>
                            showInfoTip(
                              e,
                              'How many tokens the model reads at the same time in a single pass when processing your prompt.',
                              '256–512 is the sweet spot for most PCs. Use 512–1024+ on strong GPUs for faster prompt reading, or 64–128 to save memory.',
                            )}
                          onmouseleave={hideInfoTip}
                          onclick={e => e.stopPropagation()}
                          onpointerdown={e => e.stopPropagation()}
                        >
                          <Icon name="info" size={11} strokeWidth={1.9} />
                        </span>
                      </span>
                      <span class="lm-value-slot">
                        {#if editing === 'batch'}
                          <input
                            class="lm-edit"
                            style="width: {Math.max(4, editValue.length + 1)}ch"
                            bind:this={editEl}
                            bind:value={editValue}
                            onkeydown={e => onEditKey(e, 'batch')}
                            onblur={() => commitEdit('batch')}
                            spellcheck="false"
                            inputmode="numeric"
                            aria-label="Batch size"
                          />
                        {:else}
                          <button class="lm-editable" onclick={() => startEdit('batch', batch)}>
                            <Odometer value={fmtNum(batch)} direction="down" duration={200} alignRight />
                          </button>
                        {/if}
                      </span>
                    </div>
                    <input
                      type="range"
                      min="64"
                      max="2048"
                      step="64"
                      bind:value={batch}
                      style="--pct: {sliderPct(batch, 64, 2048)}"
                      class="lm-slider"
                      aria-label="Batch size"
                    />
                  </div>


                  <div class="lm-section" class:is-unsupported={!gpuOffloadSupported}>
                    <div class="lm-section-head">
                      <span class="lm-label">
                        GPU Offload
                        <span
                          class="lm-info-ico"
                          role="button"
                          tabindex="-1"
                          onmouseenter={e =>
                            showInfoTip(
                              e,
                              'How much of the model runs on your graphics card (fast VRAM) instead of normal system RAM.',
                              'Leave on Auto — Smills automatically fits as much as possible onto your GPU and safely offloads the rest to RAM without freezing your PC.',
                            )}
                          onmouseleave={hideInfoTip}
                          onclick={e => e.stopPropagation()}
                          onpointerdown={e => e.stopPropagation()}
                        >
                          <Icon name="info" size={11} strokeWidth={1.9} />
                        </span>
                      </span>
                      <span class="lm-value-slot">
                        {#if editing === 'gpu' && gpuOffloadSupported}
                          <input
                            class="lm-edit"
                            style="width: {Math.max(4, editValue.length + 1)}ch"
                            bind:this={editEl}
                            bind:value={editValue}
                            onkeydown={e => onEditKey(e, 'gpu')}
                            onblur={() => commitEdit('gpu')}
                            spellcheck="false"
                            inputmode="numeric"
                            aria-label="GPU layers"
                          />
                        {:else}
                          <button
                            class="lm-editable"
                            disabled={!gpuOffloadSupported}
                            onclick={() => gpuOffloadSupported && startEdit('gpu', gpuLayers)}
                          >
                            {#if !gpuOffloadSupported}
                              CPU only
                            {:else if gpuLayers >= 99}
                              Auto
                            {:else if gpuLayers === 0}
                              CPU only
                            {:else}
                              <Odometer value={fmtNum(gpuLayers)} direction="down" duration={190} alignRight /> layers
                            {/if}
                          </button>
                        {/if}
                      </span>
                    </div>
                    <input
                      type="range"
                      min="0"
                      max="99"
                      step="1"
                      value={gpuOffloadSupported ? gpuLayers : 0}
                      disabled={!gpuOffloadSupported}
                      oninput={e => {
                        if (!gpuOffloadSupported) return;
                        gpuLayers = Number((e.currentTarget as HTMLInputElement).value);
                      }}
                      style="--pct: {sliderPct(gpuOffloadSupported ? gpuLayers : 0, 0, 99)}"
                      class="lm-slider"
                      aria-label="GPU offload layers"
                    />
                    {#if !gpuOffloadSupported}
                      <div class="lm-unsupported-note">CPU mode — GPU offload unavailable</div>
                    {/if}
                  </div>


                  <div class="lm-section">
                    <div class="lm-section-head">
                      <span class="lm-label">
                        CPU Threads
                        <span
                          class="lm-info-ico"
                          role="button"
                          tabindex="-1"
                          onmouseenter={e =>
                            showInfoTip(
                              e,
                              'How many processor threads help run the model, especially parts that spill into system RAM.',
                              '4–8 threads is great when the model fits on your GPU. For large models partially in RAM on 12–16+ core CPUs, set 8–16 threads.',
                            )}
                          onmouseleave={hideInfoTip}
                          onclick={e => e.stopPropagation()}
                          onpointerdown={e => e.stopPropagation()}
                        >
                          <Icon name="info" size={11} strokeWidth={1.9} />
                        </span>
                      </span>
                      <span class="lm-value-slot">
                        {#if editing === 'threads'}
                          <input
                            class="lm-edit"
                            style="width: {Math.max(4, editValue.length + 1)}ch"
                            bind:this={editEl}
                            bind:value={editValue}
                            onkeydown={e => onEditKey(e, 'threads')}
                            onblur={() => commitEdit('threads')}
                            spellcheck="false"
                            inputmode="numeric"
                            aria-label="CPU threads"
                          />
                        {:else}
                          <button class="lm-editable" onclick={() => startEdit('threads', threads)}>
                            <Odometer value={fmtNum(threads)} direction="down" duration={200} alignRight />
                          </button>
                        {/if}
                      </span>
                    </div>
                    <input
                      type="range"
                      min="1"
                      max={threadsMax}
                      step="1"
                      value={threads}
                      oninput={e => {
                        const v = Math.floor(Number((e.currentTarget as HTMLInputElement).value));
                        if (Number.isFinite(v)) {
                          threads = Math.min(threadsMax, Math.max(1, v));
                        }
                      }}
                      style="--pct: {sliderPct(threads, 1, threadsMax)}"
                      class="lm-slider"
                      aria-label="CPU threads"
                    />
                  </div>
                </div>


                <button
                  type="button"
                  class="btn-run-full"
                  class:running={busyModelId === m.file_name}
                  class:is-active-stop={$engine.running && $engine.running_model === m.file_name && busyModelId !== m.file_name}
                  onclick={() => {
                    if ($engine.running && $engine.running_model === m.file_name) {
                      handleStop(m);
                    } else {
                      handleRun(m);
                    }
                  }}
                  disabled={busyModelId !== null || $engineUnloading}
                >
                  {#if busyModelId === m.file_name && busyAction === 'run'}
                    <span>{$engine.running && $engine.running_model && $engine.running_model !== m.file_name ? 'SWITCHING...' : 'RUNNING'}</span>
                    <span class="run-spinner-wrap"><PixelTriDots size="sm" /></span>
                  {:else if (busyModelId === m.file_name && busyAction === 'stop') || ($engineUnloading && $engine.running_model === m.file_name)}
                    <span>STOPPING...</span>
                    <span class="run-spinner-wrap"><PixelTriDots size="sm" /></span>
                  {:else if $engine.running && $engine.running_model === m.file_name}
                    <span>STOP</span>
                  {:else if $engine.running && $engine.running_model}
                    <span>SWITCH</span>
                  {:else}
                    <span>RUN</span>
                  {/if}
                </button>
              </div>
            {/if}
          </div>
        {/each}
        {/if}
      </div>


      <div class="ms-footer">
        <button type="button" class="ms-hub-btn" onclick={goToModelHub}>
          <Icon name="models" size={14} />
          <span>Model Hub</span>
        </button>
      </div>
        {:else}
          <div class="cloud-panel-wrapper">
            <CloudPanel
              selectedCloudModelId={$cloudModel}
              isGlass={!($appearance.sidebarTransparent ?? true)}
              onSelectModel={handleSelectCloudModel}
            />
          </div>
        {/if}
        </div>
      </div>
    </div>
  {/if}
</div>

{#if tipData}
  <div
    class="lm-float-tip"
    use:portalToBody
    style="top: {tipData.top}px; left: {tipData.left}px;"
    role="tooltip"
  >
    <div class="lm-float-tip-main">{tipData.text}</div>
    <div class="lm-float-tip-div"></div>
    <div class="lm-float-tip-sub">{tipData.tip}</div>
  </div>
{/if}

<style>
  .model-select {
    position: relative;
    display: inline-flex;
    align-items: center;
  }

  .select-model-btn {
    background: none;
    border: none;
    color: #fff;
    font-size: 13px;
    font-weight: 500;
    cursor: pointer;
    padding: 5px 8px;
    border-radius: 9px;
    transform: translate(-6px, 1px);
    display: inline-flex;
    align-items: center;
    transition: background var(--t-fast), color var(--t-fast), transform var(--t-fast);
    filter: drop-shadow(0 1px 2px rgba(0, 0, 0, 0.45));
  }

  :global(.light-theme) .select-model-btn {
    color: #111111;
    filter: none;
  }

  .select-model-btn:hover {
    background: rgba(255, 255, 255, 0.08);
  }

  .ms-label {
    display: inline-flex;
    align-items: center;
    white-space: nowrap;
    overflow: hidden;
  }

  .ms-name-base {
    display: inline-block;
  }


  .ms-suffix-wrap {
    display: inline-flex;
    align-items: center;
    overflow: hidden;
    max-width: 0;
    opacity: 0;
    transform: translateX(-3px);
    transition: max-width 320ms cubic-bezier(0.22, 1, 0.36, 1),
                opacity 240ms ease,
                transform 320ms cubic-bezier(0.22, 1, 0.36, 1);
    white-space: pre;
    vertical-align: baseline;
    pointer-events: none;
  }

  .select-model-btn:hover .ms-suffix-wrap,
  .ms-suffix-wrap.expanded {
    max-width: 180px;
    opacity: 1;
    transform: translateX(0);
  }

  .ms-suffix-char {
    display: inline-block;
    opacity: 0;
    transform: translateY(3px) scale(0.9);
    filter: blur(2px);
    color: rgba(255, 255, 255, 0.72);
    font-family: var(--font-mono);
    font-size: 12px;
    font-weight: 500;
    letter-spacing: -0.2px;
    transition: opacity 160ms cubic-bezier(0.2, 0.8, 0.2, 1),
                transform 180ms cubic-bezier(0.2, 0.8, 0.2, 1),
                filter 180ms ease;

    transition-delay: calc((var(--total) - var(--idx) - 1) * 20ms);
  }

  .select-model-btn:hover .ms-suffix-char,
  .ms-suffix-wrap.expanded .ms-suffix-char {
    opacity: 1;
    transform: translateY(0) scale(1);
    filter: blur(0);

    transition-delay: calc(var(--idx) * 32ms + 30ms);
  }


  .ms-panel {
    position: absolute;
    bottom: calc(100% + 10px);
    left: 0;
    width: 288px;
    max-width: calc(100vw - 24px);
    max-height: calc(100vh - 120px);
    padding: 7px;
    border-radius: 22px;
    background: #111111;
    border: none;
    outline: none;
    box-shadow: 0 24px 60px rgba(0, 0, 0, 0.95);
    z-index: 70;
    overflow-y: auto;
    overflow-x: hidden;
  }

  .ms-pill-header {
    display: flex;
    justify-content: center;
    padding: 1px 2px 6px;
  }

  .segmented-pill {
    position: relative;
    display: flex;
    align-items: center;
    width: 100%;
    padding: 3px;
    border-radius: 999px;
    background: #1c1c1c;
    gap: 2px;
  }

  .seg-thumb {
    position: absolute;
    top: 3px;
    bottom: 3px;
    left: 0;
    border-radius: 999px;
    background: #ffffff;
    box-shadow: 0 2px 8px rgba(0, 0, 0, 0.25);
    pointer-events: none;
    z-index: 1;
    will-change: transform, width;
  }

  .seg-thumb.ready {
    transition:
      transform 0.42s cubic-bezier(0.76, 0, 0.24, 1),
      width 0.42s cubic-bezier(0.76, 0, 0.24, 1);
  }

  .seg-btn {
    flex: 1;
    position: relative;
    z-index: 2;
    border: none;
    outline: none;
    background: transparent;
    padding: 5px 12px;
    border-radius: 999px;
    font-size: 12px;
    font-weight: 600;
    color: #999999;
    cursor: pointer;
    transition: color 0.34s cubic-bezier(0.65, 0, 0.35, 1);
    text-align: center;
  }

  .seg-btn:hover {
    color: #ffffff;
  }

  .seg-btn.active {
    color: #141414;
  }

  .ms-stage {
    display: flex;
    flex-direction: column;
    width: 100%;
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

  .ms-stage:focus,
  .ms-stage:focus-visible,
  .ms-stage-inner:focus,
  .ms-stage-inner:focus-visible,
  .cloud-panel-wrapper:focus,
  .cloud-panel-wrapper:focus-visible {
    border: none;
    outline: none;
    box-shadow: none;
  }

  .ms-stage.height-ready {
    transition:
      height 0.44s cubic-bezier(0.76, 0, 0.24, 1),
      opacity 0.2s cubic-bezier(0.16, 1, 0.3, 1),
      filter 0.2s cubic-bezier(0.16, 1, 0.3, 1),
      transform 0.2s cubic-bezier(0.16, 1, 0.3, 1);
    will-change: height;
  }

  .ms-stage.is-resizing {
    overflow: hidden;
  }

  .ms-stage-inner {
    display: flex;
    flex-direction: column;
    width: 100%;
    border: none;
    outline: none;
    box-shadow: none;
  }

  .ms-stage.is-blurring {
    opacity: 0;
    filter: blur(8px);
    transform: scale(0.985);
    will-change: opacity, filter, transform;
  }

  .cloud-panel-wrapper {
    width: 100%;
    border: none;
    outline: none;
    box-shadow: none;
  }


  .ms-panel::-webkit-scrollbar {
    width: 3px;
  }
  .ms-panel::-webkit-scrollbar-track {
    background: transparent;
  }
  .ms-panel::-webkit-scrollbar-thumb {
    background: rgba(255, 255, 255, 0.14);
    border-radius: 3px;
  }

  .ms-list {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .ms-footer {
    padding-top: 8px;
    display: flex;
    justify-content: center;
  }

  .ms-hub-btn {
    width: 100%;
    padding: 8px 14px;
    border-radius: 9999px;
    background: #ffffff;
    color: #000000;
    border: none;
    font-size: 12.5px;
    font-weight: 700;
    letter-spacing: -0.2px;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 8px;
    cursor: pointer;
    box-shadow: 0 4px 14px rgba(255, 255, 255, 0.16), 0 2px 6px rgba(0, 0, 0, 0.4);
    transition: transform 0.18s cubic-bezier(0.2, 0.8, 0.2, 1), box-shadow 0.18s ease, filter 0.18s ease;
  }

  .ms-hub-btn:hover {
    transform: translateY(-1px) scale(1.01);
    box-shadow: 0 6px 20px rgba(255, 255, 255, 0.26), 0 2px 8px rgba(0, 0, 0, 0.5);
    filter: brightness(1.03);
  }

  .ms-hub-btn:active {
    transform: translateY(0.5px) scale(0.99);
  }


  .ms-model-card {
    border-radius: 16px;
    background: rgba(255, 255, 255, 0.04);
    border: none;
    overflow: hidden;
    transition: background 200ms ease;
  }

  .ms-model-card:hover {
    background: rgba(255, 255, 255, 0.07);
  }

  .ms-model-card.expanded {
    background: #171717;
  }

  .ms-model-card.active {
    background: rgba(255, 255, 255, 0.07);
  }

  .ms-model-header {
    width: 100%;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    padding: 8px 11px;
    background: none;
    border: none;
    cursor: pointer;
    text-align: left;
    user-select: none;
    color: inherit;
    font: inherit;
    border-radius: 16px;
  }

  .ms-model-title-wrap {
    display: flex;
    align-items: center;
    gap: 7px;
    min-width: 0;
    flex: 1;
  }

  .ms-model-name {
    font-size: 13px;
    font-weight: 600;
    color: #f2f2f2;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .ms-quant-badge {
    padding: 2px 7px;
    border-radius: 999px;
    background: rgba(255, 255, 255, 0.08);
    color: #cfcfcf;
    font-family: var(--font-mono);
    font-size: 9.5px;
    font-weight: 600;
    letter-spacing: 0.02em;
    border: none;
    flex-shrink: 0;
  }

  .ms-header-right {
    display: flex;
    align-items: center;
    gap: 6px;
    flex-shrink: 0;
  }

  .ms-chevron {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    color: var(--text-faint);
    transition: transform 240ms cubic-bezier(0.2, 0.8, 0.2, 1), color var(--t-fast);
  }

  .ms-chevron.rotated {
    transform: rotate(180deg);
    color: #fff;
  }


  .ms-model-drawer {
    padding: 2px 11px 10px;
    display: flex;
    flex-direction: column;
    gap: 8px;
    border-top: none;
  }


  .lm-head {
    padding-top: 4px;
    padding-bottom: 1px;
  }

  .lm-title {
    font-size: 11.5px;
    font-weight: 700;
    color: #fff;
    word-break: break-all;
    line-height: 1.3;
  }


  .lm-body {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .lm-section {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .lm-section-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
  }

  .lm-label {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    font-size: 10px;
    font-weight: 700;
    color: var(--text);
    text-transform: uppercase;
    letter-spacing: 0.5px;
  }

  .lm-max {
    padding: 1.5px 6px;
    border: none;
    border-radius: 999px;
    background: rgba(255, 255, 255, 0.07);
    color: var(--text-dim);
    font-family: var(--font-mono);
    font-size: 9px;
    cursor: pointer;
    transition: background var(--t-fast), color var(--t-fast);
    white-space: nowrap;
  }

  .lm-max:hover {
    background: rgba(255, 255, 255, 0.14);
    color: #fff;
  }

  .lm-max-dim {
    color: var(--text-faint);
  }

  .lm-value-slot {
    display: inline-flex;
    align-items: center;
    gap: 4px;
  }

  .lm-editable {
    display: inline-flex;
    align-items: center;
    gap: 3px;
    padding: 0 1px 1px;
    border: none;
    border-bottom: 1px dashed transparent;
    background: none;
    color: var(--text);
    font-family: var(--font-mono);
    font-size: 11px;
    line-height: 1.18;
    cursor: text;
    transition: border-color var(--t-fast), color var(--t-fast);
  }

  .lm-editable:hover {
    color: #fff;
    border-bottom-color: rgba(255, 255, 255, 0.35);
  }

  .lm-edit {
    border: none;
    border-bottom: 1px solid rgba(255, 255, 255, 0.5);
    background: none;
    outline: none;
    color: #fff;
    font-family: var(--font-mono);
    font-size: 11px;
    padding: 0 1px 1px;
  }

  .lm-unit {
    font-family: var(--font-mono);
    font-size: 9.5px;
    color: var(--text-faint);
  }

  .lm-slider {
    -webkit-appearance: none;
    appearance: none;
    width: 100%;
    height: 5px;
    margin: 4px 0 2px;
    border-radius: 999px;
    border: none !important;
    outline: none !important;
    box-shadow: none !important;
    background: linear-gradient(
      to right,
      #ffffff 0%,
      #ffffff var(--pct, 0%),
      rgba(255, 255, 255, 0.14) var(--pct, 0%),
      rgba(255, 255, 255, 0.14) 100%
    );
    cursor: pointer;
  }

  .lm-slider::-webkit-slider-runnable-track {
    height: 5px;
    border-radius: 999px;
    border: none !important;
    outline: none !important;
    background: transparent;
  }

  .lm-slider::-webkit-slider-thumb {
    -webkit-appearance: none;
    appearance: none;
    width: 14px;
    height: 14px;
    margin-top: -4.5px;
    border-radius: 50%;
    background: #ffffff;
    border: none !important;
    outline: none !important;
    box-shadow: 0 2px 8px rgba(0, 0, 0, 0.45);
    cursor: pointer;
    transition: transform 0.16s cubic-bezier(0.34, 1.56, 0.64, 1);
  }

  .lm-slider:hover::-webkit-slider-thumb,
  .lm-slider:active::-webkit-slider-thumb {
    transform: scale(1.16);
  }

  .lm-slider:focus,
  .lm-slider:focus-visible,
  .lm-slider:active {
    outline: none !important;
    border: none !important;
    box-shadow: none !important;
  }


  .btn-run-full {
    width: 100%;
    height: 32px;
    margin-top: 2px;
    background: #ffffff;
    color: #000000;
    border: none;
    border-radius: 999px;
    font-family: var(--font-sans);
    font-size: 12px;
    font-weight: 700;
    letter-spacing: 0.04em;
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 7px;
    cursor: pointer;
    box-shadow: none;
    transition: background 200ms ease, color 200ms ease, transform 140ms ease;
  }

  .btn-run-full:hover:not(:disabled):not(.running) {
    transform: translateY(-1px);
    box-shadow: 0 4px 14px rgba(255, 255, 255, 0.25);
  }

  .btn-run-full:active:not(:disabled):not(.running) {
    transform: translateY(0);
  }


  .btn-run-full.running {
    background: #2a2a2a;
    color: #f2f2f2;
    border: none;
    box-shadow: none;
    cursor: default;
    transform: none;
  }


  .btn-run-full.is-active-stop {
    background: #ffffff;
    color: #000000;
    border: none;
  }

  .btn-run-full.is-active-stop:hover:not(:disabled) {
    background: #ffffff;
    color: #000000;
    box-shadow: 0 4px 14px rgba(255, 255, 255, 0.25);
  }

  .run-spinner-wrap {
    display: inline-flex;
    align-items: center;
    justify-content: center;
  }

  .run-spinner {
    animation: run-spin 700ms linear infinite;
  }

  @keyframes run-spin {
    from {
      transform: rotate(0deg);
    }
    to {
      transform: rotate(360deg);
    }
  }


  .active-pulse-dot {
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background: #fff;
    box-shadow: 0 0 8px rgba(255, 255, 255, 0.85);
    animation: pulse-dot-anim 1.5s ease-in-out infinite;
  }

  @keyframes pulse-dot-anim {
    0%, 100% {
      transform: scale(0.85);
      opacity: 0.7;
    }
    50% {
      transform: scale(1.2);
      opacity: 1;
    }
  }

  .lm-section.is-unsupported {
    opacity: 0.42;
  }

  .lm-section.is-unsupported .lm-slider,
  .lm-section.is-unsupported .lm-editable {
    cursor: not-allowed;
  }

  .lm-unsupported-note {
    font-size: 9.5px;
    font-weight: 550;
    line-height: 1.25;
    color: var(--shell-text-faint, var(--text-faint));
    letter-spacing: -0.01em;
    margin-top: 2px;
  }

  .ms-empty {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 10px;
    padding: 26px 14px;
    text-align: center;
  }

  .ms-empty-text {
    font-size: 12px;
    font-weight: 500;
    color: var(--shell-text-dim, rgba(255, 255, 255, 0.55));
  }

  .ms-empty-hub-btn {
    border: 1px solid rgba(255, 255, 255, 0.14);
    background: rgba(255, 255, 255, 0.08);
    color: var(--shell-text, #ffffff);
    font-size: 11.5px;
    font-weight: 600;
    padding: 6px 14px;
    border-radius: 999px;
    cursor: pointer;
    transition: background 0.15s ease, transform 0.15s ease;
  }

  .ms-empty-hub-btn:hover {
    background: rgba(255, 255, 255, 0.14);
    transform: translateY(-1px);
  }

  .lm-info-ico {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 15px;
    height: 15px;
    color: var(--shell-text-faint, rgba(255, 255, 255, 0.45));
    opacity: 0.45;
    cursor: help;
    flex-shrink: 0;
    transition: opacity 150ms ease, color 150ms ease, transform 150ms ease;
  }

  .lm-section:hover .lm-info-ico,
  .lm-info-ico:hover {
    opacity: 0.95;
    color: var(--shell-text, #ffffff);
  }

  .lm-info-ico:hover {
    transform: scale(1.1);
  }

  .lm-float-tip {
    position: fixed;
    transform: translateY(-50%);
    width: 252px;
    padding: 10px 12px;
    border-radius: 14px;
    background: rgba(18, 18, 18, 0.96);
    color: #f0f0f0;
    font-family: var(--font-sans);
    font-size: 11px;
    font-weight: 500;
    line-height: 1.45;
    box-shadow: 0 14px 36px rgba(0, 0, 0, 0.65);
    backdrop-filter: blur(20px);
    -webkit-backdrop-filter: blur(20px);
    pointer-events: none;
    z-index: 99999;
    animation: lmTipIn 180ms cubic-bezier(0.22, 1, 0.36, 1) both;
  }

  .lm-float-tip-div {
    height: 1px;
    background: rgba(255, 255, 255, 0.09);
    margin: 7px 0;
  }

  .lm-float-tip-sub {
    opacity: 0.85;
  }

  :global(.light-theme) .lm-float-tip {
    background: rgba(252, 252, 252, 0.97);
    color: #161616;
    box-shadow: 0 12px 30px rgba(0, 0, 0, 0.16);
  }

  :global(.light-theme) .lm-float-tip-div {
    background: rgba(0, 0, 0, 0.08);
  }

  @keyframes lmTipIn {
    0% {
      opacity: 0;
      filter: blur(4px);
      transform: translateY(-50%) translateX(-5px) scale(0.96);
    }
    100% {
      opacity: 1;
      filter: blur(0px);
      transform: translateY(-50%) translateX(0) scale(1);
    }
  }
</style>
