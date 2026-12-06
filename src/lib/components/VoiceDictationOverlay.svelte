<script lang="ts">
  import { onMount, onDestroy } from 'svelte';
  import { fade } from 'svelte/transition';
  import { windowPaused } from '../stores/config';

  export type DictationVisualPhase = 'idle' | 'loading' | 'listening' | 'processing' | 'settling';

  const CARET_PITCH = 3.3;
  const H_CELL = CARET_PITCH * 0.74;
  const CELL_ROUND = 0.12;
  const FRAME_MIN_MS = 1000 / 60.5;
  const SETTLE_LINE_MS = 700;
  const SHINE_SWEEP_MS = 750;

  let {
    phase = 'idle',
    elapsedSecs = 0,
    getLevel = null,
    mirrorEl = null,
    caretAnchorEl = null,
    onSettled,
  }: {
    phase: DictationVisualPhase;
    elapsedSecs: number;
    getLevel?: (() => number) | null;
    mirrorEl?: HTMLElement | null;
    caretAnchorEl?: HTMLElement | null;
    onSettled?: () => void;
  } = $props();

  let canvasEl = $state<HTMLCanvasElement | null>(null);
  let ctx: CanvasRenderingContext2D | null = null;
  let width = 0;
  let height = 0;
  let dpr = 1;
  let rafId = 0;
  let loopRunning = false;
  let destroyed = false;

  let activityPaused = false;
  let isHidden = false;
  let isLightTheme = false;

  let lastDrawMs = 0;
  let lastFrameMs = 0;
  let startTs = 0;
  let settleStartMs = 0;

  let masterAlpha = 0;
  let smoothAmp = 0.16;
  let flash = 0;
  let cx = 20;
  let cy = 22;
  let hasCaretPos = false;

  interface Spark {
    sx: number;
    sy: number;
    tx: number;
    ty: number;
    bornSec: number;
    durSec: number;
  }

  let sparks: Spark[] = [];

  let cellSprite: HTMLCanvasElement | null = null;
  let spriteThemeLight: boolean | null = null;

  function clamp01(v: number): number {
    return v < 0 ? 0 : v > 1 ? 1 : v;
  }

  function hash2(a: number, b: number): number {
    const h = Math.sin(a * 127.1 + b * 311.7) * 43758.5453123;
    return h - Math.floor(h);
  }

  function buildSprites(light: boolean) {
    if (typeof document === 'undefined' || spriteThemeLight === light) return;
    spriteThemeLight = light;

    const canvas = document.createElement('canvas');
    canvas.width = 24;
    canvas.height = 24;
    const gctx = canvas.getContext('2d');
    if (gctx) {
      const rgb = light ? '18, 18, 20' : '255, 255, 255';

      const grad = gctx.createRadialGradient(12, 12, 2, 12, 12, 12);
      grad.addColorStop(0, `rgba(${rgb}, ${light ? '0.16' : '0.42'})`);
      grad.addColorStop(0.55, `rgba(${rgb}, ${light ? '0.07' : '0.16'})`);
      grad.addColorStop(1, `rgba(${rgb}, 0)`);
      gctx.fillStyle = grad;
      gctx.fillRect(0, 0, 24, 24);

      const s = 12;
      const x0 = 6;
      const y0 = 6;
      const r = s * CELL_ROUND;
      gctx.fillStyle = light ? '#121214' : '#ffffff';
      gctx.beginPath();
      if (typeof gctx.roundRect === 'function') {
        gctx.roundRect(x0, y0, s, s, r);
      } else {
        gctx.rect(x0, y0, s, s);
      }
      gctx.fill();
    }
    cellSprite = canvas;
  }

  function drawCell(
    c: CanvasRenderingContext2D,
    x: number,
    y: number,
    cellSize: number,
    alpha: number,
  ) {
    if (!cellSprite || alpha <= 0.015) return;
    const drawSize = cellSize * 2.0;
    c.globalAlpha = Math.min(1, alpha);
    c.drawImage(cellSprite, x - drawSize * 0.5, y - drawSize * 0.5, drawSize, drawSize);
  }

  export function spawnCharSparks(charEl: HTMLElement): void {
    if (destroyed || phase === 'idle' || phase === 'settling') return;
    flash = 1;

    if (!canvasEl) return;
    const cRect = canvasEl.getBoundingClientRect();
    const sRect = charEl.getBoundingClientRect();
    if (sRect.width === 0 && sRect.height === 0) return;

    const nowSec = performance.now() / 1000;
    const originX = hasCaretPos ? cx : Math.max(14, sRect.right - cRect.left + 4);
    const originY = hasCaretPos ? cy : (sRect.top - cRect.top) + sRect.height * 0.5;

    for (let v = 0; v < 4; v++) {
      const sx = originX;
      const sy = originY + (v - 1.5) * CARET_PITCH * 1.6;
      const tx = sRect.left - cRect.left + sRect.width * (0.2 + 0.2 * v);
      const ty = sRect.top - cRect.top + sRect.height * (0.3 + 0.13 * v);
      sparks.push({
        sx,
        sy,
        tx,
        ty,
        bornSec: nowSec,
        durSec: 0.16 + v * 0.025,
      });
    }
    if (sparks.length > 64) {
      sparks.splice(0, sparks.length - 64);
    }
  }

  function formatTimer(s: number): string {
    const m = Math.floor(s / 60);
    const sec = s % 60;
    return `${m}:${sec.toString().padStart(2, '0')}`;
  }

  function updateCanvasSize() {
    if (!canvasEl) return;
    const rect = canvasEl.getBoundingClientRect();
    if (rect.width <= 0 || rect.height <= 0) return;
    dpr = Math.min(window.devicePixelRatio || 1, 1.5);
    width = rect.width;
    height = rect.height;
    const targetW = Math.max(1, Math.round(width * dpr));
    const targetH = Math.max(1, Math.round(height * dpr));
    if (canvasEl.width !== targetW || canvasEl.height !== targetH) {
      canvasEl.width = targetW;
      canvasEl.height = targetH;
    }
  }

  function stopLoop() {
    if (rafId) {
      cancelAnimationFrame(rafId);
      rafId = 0;
    }
    loopRunning = false;
  }

  function wakeLoop() {
    if (destroyed || loopRunning || activityPaused || isHidden || phase === 'idle' || !ctx) {
      return;
    }
    loopRunning = true;
    lastDrawMs = 0;
    lastFrameMs = performance.now();
    rafId = requestAnimationFrame(frame);
  }

  let prevPhase: DictationVisualPhase = 'idle';

  $effect(() => {
    const el = canvasEl;
    if (!el) {
      ctx = null;
      width = 0;
      height = 0;
      hasCaretPos = false;
      stopLoop();
      return;
    }

    ctx = el.getContext('2d');
    updateCanvasSize();

    const ro = new ResizeObserver(() => updateCanvasSize());
    ro.observe(el);

    if (phase !== 'idle') {
      wakeLoop();
    }

    return () => {
      ro.disconnect();
      if (canvasEl !== el) return;
      ctx = null;
      stopLoop();
    };
  });

  $effect(() => {
    const p = phase;
    if (p === prevPhase) return;
    const wasIdle = prevPhase === 'idle';
    prevPhase = p;

    if (p === 'idle') {
      sparks = [];
      masterAlpha = 0;
      hasCaretPos = false;
      flash = 0;
      if (ctx && canvasEl) {
        ctx.clearRect(0, 0, canvasEl.width, canvasEl.height);
      }
      stopLoop();
      return;
    }

    if (wasIdle) {
      startTs = performance.now();
      masterAlpha = 0.01;
      sparks = [];
      hasCaretPos = false;
      flash = 0;
    }
    if (p === 'settling') {
      settleStartMs = performance.now();
    }
    wakeLoop();
  });

  function frame(now: number) {
    if (!loopRunning || destroyed || !ctx || !canvasEl) {
      loopRunning = false;
      return;
    }
    rafId = requestAnimationFrame(frame);

    if (activityPaused || isHidden || phase === 'idle') {
      stopLoop();
      return;
    }

    if (lastDrawMs && now - lastDrawMs < FRAME_MIN_MS) {
      return;
    }
    lastDrawMs = now;

    if (width <= 0 || height <= 0) {
      updateCanvasSize();
      if (width <= 0 || height <= 0) return;
    }

    buildSprites(isLightTheme);

    const dtSec = Math.min(0.05, Math.max(0.001, (now - lastFrameMs) / 1000));
    lastFrameMs = now;
    const tSec = (now - startTs) / 1000;
    const nowSec = now / 1000;

    if (caretAnchorEl) {
      const cRect = canvasEl.getBoundingClientRect();
      const aRect = caretAnchorEl.getBoundingClientRect();
      if (aRect.height > 0) {
        const tx = aRect.left - cRect.left + 2;
        const ty = aRect.top - cRect.top + aRect.height * 0.5;
        if (!hasCaretPos || Math.abs(ty - cy) > 10) {
          cx = tx;
          cy = ty;
          hasCaretPos = true;
        } else {
          const lerp = Math.min(1, dtSec * 45);
          cx += (tx - cx) * lerp;
          cy += (ty - cy) * lerp;
        }
      }
    }

    const rawLevel = phase === 'listening' && getLevel ? getLevel() : 0;
    const targetAmp = phase === 'listening' ? Math.max(0.16, rawLevel) : 0;
    smoothAmp += (targetAmp - smoothAmp) * Math.min(1, dtSec * 18);
    flash *= Math.exp(-dtSec * 9);

    let settleElapsed = 0;
    if (phase === 'settling') {
      settleElapsed = now - settleStartMs;
      const doneSettling = settleElapsed >= SHINE_SWEEP_MS && sparks.length === 0;
      if (doneSettling) {
        ctx.clearRect(0, 0, canvasEl.width, canvasEl.height);
        stopLoop();
        onSettled?.();
        return;
      }
      masterAlpha = 1;
    } else {
      masterAlpha = Math.min(1, masterAlpha + dtSec * 5.5);
    }

    ctx.save();
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    ctx.clearRect(0, 0, width, height);

    if (hasCaretPos) {
      if (phase === 'listening') {

        const C = smoothAmp;
        const step = Math.floor(tSec * 16);
        for (let L = 0; L < 3; L++) {
          const N = clamp01(
            C * (0.55 + 0.45 * Math.sin(tSec * 9 + L * 1.7)) * 1.3 +
              flash * 0.25 +
              hash2(L, step) * 0.1 * C,
          );
          const de = Math.max(0.5, N * 3.5);
          for (let V = 0; V < 7; V++) {
            const ee = Math.abs(V - 3);
            const ve = clamp01(de - ee + 0.5);
            if (ve < 0.03) continue;
            const alpha = Math.max(ve, ee === 0 ? 0.5 : 0) * masterAlpha;
            drawCell(ctx, cx + L * CARET_PITCH + CARET_PITCH * 0.5, cy + (V - 3) * CARET_PITCH, H_CELL, alpha);
          }
        }
      } else if (phase === 'loading' || phase === 'processing') {

        for (let C = 0; C < 3; C++) {
          const jumpY = -Math.max(0, Math.sin(tSec * 7 - C * 0.8)) * CARET_PITCH * 1.6;
          for (let L = 0; L < 2; L++) {
            for (let N = 0; N < 2; N++) {
              drawCell(
                ctx,
                cx + 2 + C * (CARET_PITCH * 2 + 6) + L * CARET_PITCH,
                cy - CARET_PITCH * 0.5 + N * CARET_PITCH + jumpY,
                H_CELL,
                0.92 * masterAlpha,
              );
            }
          }
        }
      } else if (phase === 'settling') {

        const barAlpha = Math.max(0, 1 - settleElapsed / SETTLE_LINE_MS);
        if (barAlpha > 0.01) {
          const barH = CARET_PITCH * 6.4;
          const barW = 2;
          const bx = cx + 1;
          const by = cy - barH * 0.5;
          ctx.save();
          ctx.globalAlpha = barAlpha * 0.9;
          ctx.fillStyle = isLightTheme ? '#121214' : '#ffffff';
          ctx.beginPath();
          if (typeof ctx.roundRect === 'function') {
            ctx.roundRect(bx, by, barW, barH, 1);
          } else {
            ctx.rect(bx, by, barW, barH);
          }
          ctx.fill();
          ctx.restore();
        }
      }
    }

    if (phase === 'settling' && mirrorEl) {
      const sweepProg = clamp01(settleElapsed / SHINE_SWEEP_MS);
      const cRect = canvasEl.getBoundingClientRect();
      const mRect = mirrorEl.getBoundingClientRect();
      const mLeft = mRect.left - cRect.left;
      const mTop = mRect.top - cRect.top;
      const mW = Math.max(80, mRect.width - 52);
      const mH = mRect.height;

      if (mW > 0 && mH > 0) {
        const sweepW = 52;
        const sx = mLeft - sweepW + sweepProg * (mW + sweepW * 2);
        const rgb = isLightTheme ? '18, 18, 20' : '255, 255, 255';
        const peakAlpha = Math.sin(sweepProg * Math.PI) * (isLightTheme ? 0.16 : 0.28);

        if (peakAlpha > 0.005) {
          ctx.save();
          ctx.beginPath();
          ctx.rect(mLeft, mTop, mRect.width, mH);
          ctx.clip();
          const grad = ctx.createLinearGradient(sx, 0, sx + sweepW, 0);
          grad.addColorStop(0, `rgba(${rgb}, 0)`);
          grad.addColorStop(0.5, `rgba(${rgb}, ${peakAlpha.toFixed(3)})`);
          grad.addColorStop(1, `rgba(${rgb}, 0)`);
          ctx.fillStyle = grad;
          ctx.fillRect(sx, mTop, sweepW, mH);
          ctx.restore();
        }
      }
    }

    if (sparks.length > 0) {
      const nextSparks: Spark[] = [];
      for (let i = 0; i < sparks.length; i++) {
        const sp = sparks[i];
        const L = (nowSec - sp.bornSec) / sp.durSec;
        if (L >= 1) continue;
        const clampedL = Math.max(0, L);
        const N = 1 - Math.pow(1 - clampedL, 2);
        const px = sp.sx + (sp.tx - sp.sx) * N;
        const py = sp.sy + (sp.ty - sp.sy) * N - Math.sin(clampedL * Math.PI) * 3;
        const sz = H_CELL * (1 - 0.4 * clampedL);
        const al = (1 - clampedL * 0.6) * masterAlpha;
        drawCell(ctx, px, py, sz, al);
        nextSparks.push(sp);
      }
      sparks = nextSparks;
    }

    ctx.restore();
  }

  let unsubPaused: (() => void) | null = null;
  let themeObs: MutationObserver | null = null;

  onMount(() => {
    isLightTheme = document.documentElement.classList.contains('light-theme');
    isHidden = document.hidden;

    unsubPaused = windowPaused.subscribe((paused) => {
      activityPaused = paused;
      if (activityPaused) stopLoop();
      else wakeLoop();
    });

    const onVis = () => {
      isHidden = document.hidden;
      if (isHidden) stopLoop();
      else wakeLoop();
    };
    document.addEventListener('visibilitychange', onVis);

    themeObs = new MutationObserver(() => {
      isLightTheme = document.documentElement.classList.contains('light-theme');
    });
    themeObs.observe(document.documentElement, { attributes: true, attributeFilter: ['class'] });

    return () => {
      document.removeEventListener('visibilitychange', onVis);
    };
  });

  onDestroy(() => {
    destroyed = true;
    stopLoop();
    unsubPaused?.();
    themeObs?.disconnect();
  });
</script>

{#if phase !== 'idle'}
  <canvas
    class="dictation-canvas"
    bind:this={canvasEl}
    aria-hidden="true"
  ></canvas>

  {#if phase === 'listening' || phase === 'processing'}
    <div class="dictation-timer" transition:fade={{ duration: 200 }} aria-hidden="true">
      <span class="dictation-timer-text">{formatTimer(elapsedSecs)}</span>
    </div>
  {/if}
{/if}

<style>
  .dictation-canvas {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    border-radius: inherit;
    overflow: hidden;
    pointer-events: none;
    z-index: 4;
  }

  .dictation-timer {
    position: absolute;
    top: 10px;
    right: 14px;
    z-index: 5;
    pointer-events: none;
    display: inline-flex;
    align-items: center;
    user-select: none;
  }

  .dictation-timer-text {
    font-family: var(--font-mono);
    font-variant-numeric: tabular-nums;
    font-size: 11.5px;
    font-weight: 500;
    color: rgba(255, 255, 255, 0.72);
    letter-spacing: 0.01em;
  }

  :global(.light-theme) .dictation-timer-text {
    color: rgba(0, 0, 0, 0.65);
  }
</style>
