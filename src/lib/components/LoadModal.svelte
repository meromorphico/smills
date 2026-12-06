<script lang="ts">
  import { onMount, tick, untrack } from 'svelte';
  import { fade } from 'svelte/transition';
  import { engine, loadedCtx, engineLoading, startModel, isGpuEnabled, getModelLoadPrefs, saveModelLoadPrefs } from '../stores/engine';
  import { hardwareInfo, fetchHardwareInfo } from '../stores/hardware';
  import { dependencyReport } from '../stores/dependencies';
  import { currentView } from '../stores/config';
  import Icon from './Icon.svelte';
  import Odometer from './Odometer.svelte';
  import PixelTriDots from './PixelTriDots.svelte';
  import { createSliderAnimator, sliderPct } from '../fx/sliderAnim';
  import type { GgufModel, VramEstimate } from '../types';

  let {
    model,
    anchor,
    onclose,
  }: {
    model: GgufModel;
    anchor: { left: number; top: number; right: number; bottom: number };
    onclose: () => void;
  } = $props();

  const initialPrefs = getModelLoadPrefs(model.file_name);
  const initialCtx =
    $engine.running && $engine.running_model === model.file_name && $loadedCtx > 0
      ? $loadedCtx
      : initialPrefs.ctx;
  let ctx = $state(initialCtx);
  let ctxVisual = $state(initialCtx);
  let ctxAnimating = $state(false);
  let batch = $state(initialPrefs.batch);
  let gpuLayers = $state(
    isGpuEnabled() ? initialPrefs.gpu_layers : 0,
  );
  let gpuLayersTouched = $state(false);
  let threads = $state(initialPrefs.threads ?? 4);

  let vramEstimate = $state<VramEstimate | null>(null);
  let loadError = $state('');

  const ctxMax = $derived(vramEstimate?.context_length ?? 32768);
  const threadsMax = $derived(
    Math.max(2, Math.min(128, Math.floor(Number($hardwareInfo?.cpu_cores) || 8))),
  );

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
    const card = target.closest('.lm-card, .lm-body') as HTMLElement | null;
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

  const CARD_W = 320;
  const EST_H = 304;
  let left = $state(0);
  let top = $state(0);
  let cardW = $state(CARD_W);
  let btnW = $state(54);
  let btnH = $state(28);
  let btnRelTop = $state(0);
  let btnRelRight = $state(0);
  let cardEl = $state<HTMLElement>();

  type Phase = 'idle' | 'loading';
  let phase = $state<Phase>('idle');

  let invokeFn: ((cmd: string, args?: Record<string, unknown>) => Promise<unknown>) | null = null;

  function computePosition() {
    const bw = Math.max(44, (anchor.right - anchor.left) || 54);
    const bh = Math.max(24, (anchor.bottom - anchor.top) || 28);
    btnW = bw;
    btnH = bh;

    const w = Math.min(CARD_W, window.innerWidth - 24);
    cardW = w;

    const l = Math.max(12, Math.min(anchor.right - w, window.innerWidth - w - 12));
    const t = Math.max(36, Math.min(anchor.top, window.innerHeight - EST_H - 14));
    left = l;
    top = t;
    btnRelTop = Math.max(0, anchor.top - t);
    btnRelRight = Math.max(0, (l + w) - anchor.right);
  }

  computePosition();

  onMount(() => {
    fetchHardwareInfo();
    computePosition();

    import('@tauri-apps/api/core')
      .then(core => {
        invokeFn = core.invoke;
        updateEstimate();
      })
      .catch(() => {
        invokeFn = null;
        updateEstimate();
      });

    requestAnimationFrame(() => {
      const r = cardEl?.getBoundingClientRect();
      if (r && r.bottom > window.innerHeight - 12) {
        const nextTop = Math.max(36, window.innerHeight - 12 - r.height);
        top = nextTop;
        btnRelTop = Math.max(0, anchor.top - nextTop);
      }
    });
  });

  let estimateTimer: ReturnType<typeof setTimeout> | null = null;

  async function updateEstimate() {
    if (!model) return;
    try {
      if (invokeFn) {
        vramEstimate = (await invokeFn('estimate_vram', {
          fileName: model.file_name,
          ctx,
          batch: untrack(() => batch),
        })) as VramEstimate;
      }
    } catch {

    }
  }

  $effect(() => {
    if (!ctxAnimating && ctx && batch && model) {
      saveModelLoadPrefs(model.file_name, {
        ctx,
        batch,
        gpu_layers: gpuLayers,
        threads,
      });
    }
  });

  $effect(() => {
    const file = model?.file_name;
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
    if (
      !gpuLayersTouched &&
      gpuLayers >= 99 &&
      vramEstimate &&
      $hardwareInfo &&
      $hardwareInfo.gpu_vram_mb >= 1000 &&
      $hardwareInfo.gpu_vram_mb <= 6500 &&
      $hardwareInfo.gpu_backend !== 'Metal'
    ) {
      const usable = Math.max(512, $hardwareInfo.gpu_vram_mb - 450);
      if (vramEstimate.total_mb > usable && vramEstimate.n_layers && vramEstimate.n_layers > 0) {
        const kvOverhead = vramEstimate.kv_cache_mb + vramEstimate.overhead_mb;
        const availForWeights = Math.max(0, usable - kvOverhead);
        const ratio = Math.max(0, Math.min(1, availForWeights / Math.max(1, vramEstimate.file_mb)));
        gpuLayers = Math.max(0, Math.min(vramEstimate.n_layers, Math.floor(vramEstimate.n_layers * ratio)));
      }
    }
  });

  function fmtNum(n: number): string {
    return n.toLocaleString('en-US').replace(/,/g, ' ');
  }

  function formatMb(mb: number): string {
    return mb >= 1024 ? `${(mb / 1024).toFixed(2)} GB` : `${Math.round(mb)} MB`;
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
    const raw = editValue.replace(/[^\d.]/g, '');
    const n = parseInt(raw, 10);
    if (Number.isFinite(n)) {
      if (key === 'ctx') animateCtxTo(Math.min(ctxMax, Math.max(512, n)));
      else if (key === 'batch') batch = Math.min(2048, Math.max(64, n));
      else if (key === 'gpu') {
        gpuLayersTouched = true;
        gpuLayers = Math.min(99, Math.max(0, n));
      }
      else if (key === 'threads') threads = Math.min(threadsMax, Math.max(1, n));
    }
    editing = null;
  }

  function onEditKey(e: KeyboardEvent, key: EditKey) {
    if (e.key === 'Enter') {
      e.preventDefault();
      commitEdit(key);
    } else if (e.key === 'Escape') {
      editing = null;
    }
  }

  function morphFromRun(node: HTMLElement, { duration = 360 }: { duration?: number } = {}) {
    const h = node.offsetHeight || EST_H;
    const w = node.offsetWidth || cardW;
    const insetTop = Math.min(h - btnH, Math.max(0, btnRelTop));
    const insetRight = Math.min(w - btnW, Math.max(0, btnRelRight));
    const insetLeft = Math.max(0, w - btnW - insetRight);
    const insetBottom = Math.max(0, h - btnH - insetTop);

    return {
      duration,
      css: (t: number, u: number) => {
        const ease = 1 - Math.pow(u, 3);
        const k = 1 - ease;
        const cT = (insetTop * k).toFixed(1);
        const cR = (insetRight * k).toFixed(1);
        const cB = (insetBottom * k).toFixed(1);
        const cL = (insetLeft * k).toFixed(1);
        const cr = (22 + 90 * k).toFixed(1);
        const blur = (Math.pow(k, 1.5) * 4.5).toFixed(2);
        return `-webkit-clip-path: inset(${cT}px ${cR}px ${cB}px ${cL}px round ${cr}px); clip-path: inset(${cT}px ${cR}px ${cB}px ${cL}px round ${cr}px); filter: blur(${blur}px); opacity: ${Math.min(1, t * 2.8).toFixed(3)};`;
      },
    };
  }

  function morphToRun(node: HTMLElement, { duration = 210 }: { duration?: number } = {}) {
    const h = node.offsetHeight || EST_H;
    const w = node.offsetWidth || cardW;
    const insetTop = Math.min(h - btnH, Math.max(0, btnRelTop));
    const insetRight = Math.min(w - btnW, Math.max(0, btnRelRight));
    const insetLeft = Math.max(0, w - btnW - insetRight);
    const insetBottom = Math.max(0, h - btnH - insetTop);

    return {
      duration,
      css: (t: number, u: number) => {
        const k = Math.pow(u, 1.5);
        const cT = (insetTop * k).toFixed(1);
        const cR = (insetRight * k).toFixed(1);
        const cB = (insetBottom * k).toFixed(1);
        const cL = (insetLeft * k).toFixed(1);
        const cr = (22 + 90 * k).toFixed(1);
        const blur = (u * 5).toFixed(2);
        return `-webkit-clip-path: inset(${cT}px ${cR}px ${cB}px ${cL}px round ${cr}px); clip-path: inset(${cT}px ${cR}px ${cB}px ${cL}px round ${cr}px); filter: blur(${blur}px); opacity: ${t.toFixed(3)};`;
      },
    };
  }

  async function handleLoad() {
    if (phase !== 'idle' || $engineLoading) return;
    loadError = '';
    phase = 'loading';

    const err = await startModel(model.file_name, {
      ctx,
      batch,
      gpu_layers: gpuOffloadSupported ? gpuLayers : 0,
      threads,
      temp: 0.8,
    });

    if (err) {
      loadError = err.replace(/^Error:\s*/, '');
      phase = 'idle';
    } else {
      onclose();
      currentView.set('chat');
    }
  }

  function onOverlayClick(e: MouseEvent) {
    if (e.target === e.currentTarget && phase === 'idle' && !$engineLoading) {
      onclose();
    }
  }

  function onKeydown(e: KeyboardEvent) {
    if (e.key === 'Escape' && phase === 'idle' && !$engineLoading) {
      onclose();
    }
  }

  const cardStyle = $derived(`left: ${left}px; top: ${top}px; width: ${cardW}px;`);
</script>

<svelte:window onkeydown={onKeydown} />

<div
  class="lm-overlay"
  onclick={onOverlayClick}
  onkeydown={e => e.key === 'Escape' && phase === 'idle' && !$engineLoading && onclose()}
  role="dialog"
  aria-modal="true"
  aria-label="Load Model Settings"
  tabindex="-1"
>
  <div
    class="lm-card"
    style={cardStyle}
    bind:this={cardEl}
    in:morphFromRun
    out:morphToRun
  >

    {#if phase === 'idle'}
      <div
        class="lm-morph-pill"
        style="top: {btnRelTop}px; right: {btnRelRight}px; width: {btnW}px; height: {btnH}px;"
        aria-hidden="true"
      >
        Run
      </div>
    {/if}

    <div class="lm-inner">
      <div class="lm-fade lm-head">
        <span class="lm-title">{model.file_name}</span>
        <div class="lm-sub">
          <span>{formatMb(model.size_mb)}</span>
          {#if model.quant}
            <span class="lm-quant-chip">{model.quant}</span>
          {/if}
        </div>
      </div>

      {#if loadError && phase === 'idle'}
        <div class="lm-fade lm-error" role="alert">
          <Icon name="alert" size={13} />
          <span>{loadError}</span>
        </div>
      {/if}

      <div class="lm-fade lm-body">
        <div class="lm-section">
          <div class="lm-section-head">
            <span class="lm-label">
              CONTEXT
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
                  onkeydown={e => onEditKey(e, 'ctx')}
                  onblur={() => commitEdit('ctx')}
                  spellcheck="false"
                  inputmode="numeric"
                  aria-label="Context size in tokens"
                />
              {:else}
                <button class="lm-editable" onclick={() => startEdit('ctx', ctx)}>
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
              BATCH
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
              GPU OFFLOAD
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
              gpuLayersTouched = true;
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
              CPU THREADS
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

      <div class="lm-fade lm-footer">
        <button
          class="lm-load"
          class:running={phase === 'loading'}
          onclick={handleLoad}
          disabled={phase !== 'idle' || $engineLoading}
        >
          {#if phase === 'loading'}
            <span>{$engine.running && $engine.running_model && $engine.running_model !== model.file_name ? 'SWITCHING...' : 'RUNNING'}</span>
            <span class="lm-dots-wrap"><PixelTriDots size="sm" /></span>
          {:else if $engine.running && $engine.running_model && $engine.running_model !== model.file_name}
            <span>SWITCH</span>
          {:else}
            <span>RUN</span>
          {/if}
        </button>
      </div>
    </div>
  </div>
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
  .lm-overlay {
    position: fixed;
    inset: 0;
    background: transparent;
    z-index: 1000;
  }

  .lm-card {
    position: fixed;
    max-height: calc(100vh - 48px);
    display: flex;
    flex-direction: column;
    border-radius: 22px;
    background: #141414;
    overflow: hidden;
    box-shadow:
      0 1px 1px rgba(0, 0, 0, 0.3),
      0 12px 32px -6px rgba(0, 0, 0, 0.72),
      0 24px 56px -14px rgba(0, 0, 0, 0.82);
    will-change: clip-path, transform, opacity, filter;
    transition:
      left 0.48s cubic-bezier(0.22, 1, 0.36, 1),
      top 0.48s cubic-bezier(0.22, 1, 0.36, 1),
      width 0.48s cubic-bezier(0.22, 1, 0.36, 1),
      height 0.48s cubic-bezier(0.22, 1, 0.36, 1),
      border-radius 0.48s cubic-bezier(0.22, 1, 0.36, 1);
  }

  .lm-morph-pill {
    position: absolute;
    border-radius: 999px;
    background: #ffffff;
    color: #000000;
    font-family: var(--font-sans);
    font-size: 12px;
    font-weight: 700;
    display: flex;
    align-items: center;
    justify-content: center;
    pointer-events: none;
    z-index: 4;
    animation: lm-pill-dissolve 220ms cubic-bezier(0.22, 1, 0.36, 1) forwards;
  }

  @keyframes lm-pill-dissolve {
    0% {
      opacity: 1;
      filter: blur(0px);
    }
    100% {
      opacity: 0;
      filter: blur(5px);
    }
  }

  .lm-inner {
    display: flex;
    flex-direction: column;
    min-height: 0;
    flex: 1;
    animation: lm-inner-reveal 300ms cubic-bezier(0.22, 1, 0.36, 1) 40ms both;
  }

  @keyframes lm-inner-reveal {
    0% {
      opacity: 0;
      filter: blur(5px);
    }
    100% {
      opacity: 1;
      filter: blur(0px);
    }
  }

  .lm-fade {
    transition: opacity 0.22s ease;
  }

  .lm-head {
    padding: 14px 16px 0;
  }

  .lm-title {
    display: block;
    font-family: var(--font-sans);
    font-size: 13px;
    font-weight: 700;
    color: #fff;
    letter-spacing: -0.01em;
    line-height: 1.3;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .lm-sub {
    display: flex;
    align-items: center;
    gap: 6px;
    margin-top: 4px;
    font-family: var(--font-sans);
    font-size: 11px;
    font-weight: 500;
    color: var(--text-faint);
  }

  .lm-quant-chip {
    padding: 1px 7px;
    border-radius: 999px;
    background: rgba(255, 255, 255, 0.08);
    color: var(--text-dim);
    font-family: var(--font-sans);
    font-size: 10.5px;
    font-weight: 600;
    flex-shrink: 0;
  }

  .lm-error {
    margin: 10px 16px 0;
    padding: 8px 11px;
    display: flex;
    align-items: center;
    gap: 7px;
    border-radius: 12px;
    background: rgba(255, 85, 102, 0.1);
    color: var(--danger);
    font-size: 11.5px;
  }

  .lm-body {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    padding: 12px 16px 10px;
    display: flex;
    flex-direction: column;
    gap: 11px;
  }

  .lm-section {
    display: flex;
    flex-direction: column;
    gap: 6px;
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
    gap: 7px;
    font-family: var(--font-sans);
    font-size: 11px;
    font-weight: 700;
    color: var(--text);
    text-transform: uppercase;
    letter-spacing: 0.45px;
  }

  .lm-max {
    padding: 2px 8px;
    border: none;
    border-radius: 999px;
    background: rgba(255, 255, 255, 0.08);
    color: var(--text-dim);
    font-family: var(--font-sans);
    font-size: 10px;
    font-weight: 600;
    cursor: pointer;
    transition: background var(--t-fast), color var(--t-fast);
    white-space: nowrap;
  }

  .lm-max:hover {
    background: rgba(255, 255, 255, 0.15);
    color: #fff;
  }

  .lm-max-dim {
    color: var(--text-faint);
  }

  .lm-value-slot {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    min-width: 0;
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
    font-family: var(--font-sans);
    font-variant-numeric: tabular-nums;
    font-size: 12px;
    font-weight: 600;
    line-height: 1.18;
    cursor: text;
    transition: border-color var(--t-fast), color var(--t-fast);
    white-space: nowrap;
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
    font-family: var(--font-sans);
    font-size: 12px;
    font-weight: 600;
    padding: 0 1px 1px;
  }

  .lm-unit {
    font-family: var(--font-sans);
    font-size: 10.5px;
    color: var(--text-faint);
  }

  .lm-slider {
    -webkit-appearance: none;
    appearance: none;
    width: 100%;
    height: 4px;
    margin: 2px 0;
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
    height: 4px;
    border-radius: 999px;
    border: none !important;
    outline: none !important;
    background: transparent;
  }

  .lm-slider::-webkit-slider-thumb {
    -webkit-appearance: none;
    appearance: none;
    width: 13px;
    height: 13px;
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

  .lm-footer {
    padding: 6px 16px 14px;
  }

  .lm-load {
    width: 100%;
    height: 36px;
    gap: 10px;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    border: none;
    border-radius: 999px;
    background: #fff;
    color: #000;
    font-family: var(--font-sans);
    font-size: 12.5px;
    font-weight: 700;
    letter-spacing: 0.03em;
    cursor: pointer;
    box-shadow: 0 2px 12px rgba(255, 255, 255, 0.14);
    transition: background-color 180ms ease, color 180ms ease, transform var(--t-fast), box-shadow var(--t-fast), opacity var(--t-fast);
  }

  .lm-load.running {
    background: #2a2a2a;
    color: #f2f2f2;
    box-shadow: none;
    cursor: default;
  }

  .lm-dots-wrap {
    display: inline-flex;
    align-items: center;
    justify-content: center;
  }

  .lm-load:hover:not(:disabled) {
    transform: translateY(-1px);
    box-shadow: 0 4px 18px rgba(255, 255, 255, 0.28);
  }

  .lm-load:active:not(:disabled) {
    transform: translateY(0);
  }

  .lm-load:disabled:not(.running) {
    opacity: 0.4;
    cursor: not-allowed;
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
