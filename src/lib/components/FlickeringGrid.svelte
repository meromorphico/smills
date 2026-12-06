<script lang="ts">
  import { onMount } from 'svelte';
  import { derived } from 'svelte/store';
  import { windowPaused, shellAnimating } from '../stores/config';
  import { gridFxState } from '../stores/gridFx';

  interface Props {

    color?: string;

    squareSize?: number;

    gridGap?: number;

    borderRadius?: number;

    maxOpacity?: number;

    flickerSpeed?: number;
  }

  let {
    color = '#D97736',
    squareSize = 10,
    gridGap = 3,
    borderRadius = 2,
    maxOpacity = 0.72,
    flickerSpeed = 0.032,
  }: Props = $props();

  let canvas = $state<HTMLCanvasElement | null>(null);

  function parseHexToRgbTuple(hex: string): [number, number, number] {
    let c = (hex || '#D97736').replace('#', '').trim();
    if (c.length === 3) {
      c = c.split('').map(x => x + x).join('');
    }
    if (c.length !== 6) return [217, 119, 54];
    const num = parseInt(c, 16);
    if (isNaN(num)) return [217, 119, 54];
    return [(num >> 16) & 255, (num >> 8) & 255, num & 255];
  }

  const rgbTuple = $derived(parseHexToRgbTuple(color));
  const rgbString = $derived(`${rgbTuple[0]}, ${rgbTuple[1]}, ${rgbTuple[2]}`);

  let spriteCanvas: HTMLCanvasElement | null = null;
  let currentDpr = 1;
  let currentRgb = [217, 119, 54];
  let targetRgb = [217, 119, 54];
  let lastSpriteRgb = '';

  function rebuildSprite(r: number, g: number, b: number, dpr: number) {
    if (typeof document === 'undefined') return;
    const key = `${r},${g},${b}@${dpr}`;
    if (key === lastSpriteRgb && spriteCanvas) return;
    lastSpriteRgb = key;

    if (!spriteCanvas) {
      spriteCanvas = document.createElement('canvas');
    }
    const pxSize = Math.max(1, Math.round(squareSize * dpr));
    if (spriteCanvas.width !== pxSize || spriteCanvas.height !== pxSize) {
      spriteCanvas.width = pxSize;
      spriteCanvas.height = pxSize;
    }
    const sctx = spriteCanvas.getContext('2d');
    if (!sctx) return;
    sctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    sctx.clearRect(0, 0, squareSize, squareSize);
    sctx.fillStyle = `rgb(${r}, ${g}, ${b})`;
    sctx.beginPath();
    if (typeof sctx.roundRect === 'function') {
      sctx.roundRect(0, 0, squareSize, squareSize, borderRadius);
    } else {
      sctx.rect(0, 0, squareSize, squareSize);
    }
    sctx.fill();
  }

  $effect(() => {
    targetRgb = parseHexToRgbTuple(color);
  });

  onMount(() => {
    if (!canvas) return;
    const ctx = canvas.getContext('2d', { alpha: true });
    if (!ctx) return;

    let animationFrameId = 0;
    let loopRunning = false;
    let activityPaused = false;
    let isHidden = typeof document !== 'undefined' ? document.hidden : false;
    let disposed = false;

    let cols = 0;
    let rows = 0;
    let viewW = 0;
    let viewH = 0;

    let alphaArr = new Float32Array(0);
    let targetArr = new Float32Array(0);
    let falloffArr = new Float32Array(0);

    let cloudTime = Math.random() * 100;
    let lastFrameMs = typeof performance !== 'undefined' ? performance.now() : 0;
    let lastDrawMs = 0;

    function stopLoop() {
      if (animationFrameId) {
        cancelAnimationFrame(animationFrameId);
        animationFrameId = 0;
      }
      loopRunning = false;
    }

    function wakeLoop() {
      if (loopRunning || activityPaused || isHidden || disposed) return;
      loopRunning = true;
      lastDrawMs = 0;
      lastFrameMs = typeof performance !== 'undefined' ? performance.now() : 0;
      animationFrameId = requestAnimationFrame(render);
    }

    function sampleCloudTarget(row: number, col: number, rowFalloff: number, t: number): number {
      const wLarge = Math.sin(col * 0.11 + t * 0.28) * Math.cos(row * 0.12 - t * 0.22);
      const wMedium = Math.sin(col * 0.23 - row * 0.19 + t * 0.19);
      const wave = wLarge * 0.68 + wMedium * 0.32;

      if (wave < -0.18) {
        return Math.random() < 0.90 ? 0 : 0.025 * rowFalloff;
      }

      const r = Math.random();
      const boostBias = wave > 0.28 ? 0.015 : 0;
      if (r > 0.972 - boostBias) {
        return (0.45 + Math.random() * Math.max(0.05, maxOpacity - 0.45)) * rowFalloff;
      }
      if (r > 0.85) {
        return (0.14 + Math.random() * 0.20) * (0.45 + 0.55 * rowFalloff);
      }
      if (r > 0.58) {
        return (0.03 + Math.random() * 0.06) * rowFalloff;
      }
      return 0;
    }

    let resizeTimer: ReturnType<typeof setTimeout> | null = null;
    let hasSizedOnce = false;

    function setupGrid() {
      if (!canvas || !ctx) return;
      currentDpr = Math.min(window.devicePixelRatio || 1, 1.5);
      const rect = canvas.getBoundingClientRect();
      if (rect.width < 2 || rect.height < 2) return;

      viewW = rect.width;
      viewH = rect.height;

      const pw = Math.max(1, Math.round(viewW * currentDpr));
      const ph = Math.max(1, Math.round(viewH * currentDpr));
      if (canvas.width !== pw || canvas.height !== ph) {
        canvas.width = pw;
        canvas.height = ph;
      }
      ctx.setTransform(currentDpr, 0, 0, currentDpr, 0, 0);

      rebuildSprite(Math.round(currentRgb[0]), Math.round(currentRgb[1]), Math.round(currentRgb[2]), currentDpr);

      const prevCols = cols;
      const prevRows = rows;
      const prevAlpha = alphaArr;
      const prevTarget = targetArr;

      const step = squareSize + gridGap;
      cols = Math.ceil(viewW / step);
      rows = Math.ceil((viewH * 0.62) / step);

      const total = cols * rows;
      alphaArr = new Float32Array(total);
      targetArr = new Float32Array(total);
      falloffArr = new Float32Array(total);

      for (let i = 0; i < rows; i++) {
        const y = i * step;
        const yNorm = viewH > 0 ? y / viewH : 0;
        let vMask = 0;
        if (yNorm <= 0.11) {
          vMask = 0.42 + (yNorm / 0.11) * (1.0 - 0.42);
        } else if (yNorm <= 0.26) {
          vMask = 1.0 - ((yNorm - 0.11) / 0.15) * (1.0 - 0.86);
        } else if (yNorm <= 0.44) {
          vMask = 0.86 - ((yNorm - 0.26) / 0.18) * (0.86 - 0.30);
        } else if (yNorm <= 0.60) {
          vMask = 0.30 - ((yNorm - 0.44) / 0.16) * 0.30;
        } else {
          vMask = 0;
        }

        const ratio = rows > 1 ? i / (rows - 1) : 0;
        const baseRowFalloff = Math.max(0.22, 1 - Math.pow(ratio, 1.35) * 0.76);

        for (let j = 0; j < cols; j++) {
          const idx = i * cols + j;
          const x = j * step;
          const xNorm = viewW > 0 ? x / viewW : 0;
          let hMask = 0;
          if (xNorm <= 0.13) {
            hMask = (xNorm / 0.13) * 0.52;
          } else if (xNorm <= 0.28) {
            hMask = 0.52 + ((xNorm - 0.13) / 0.15) * (1.0 - 0.52);
          } else if (xNorm <= 0.72) {
            hMask = 1.0;
          } else if (xNorm <= 0.87) {
            hMask = 1.0 - ((xNorm - 0.72) / 0.15) * (1.0 - 0.52);
          } else if (xNorm <= 1.0) {
            hMask = 0.52 - ((xNorm - 0.87) / 0.13) * 0.52;
          } else {
            hMask = 0;
          }

          const combinedFalloff = baseRowFalloff * vMask * hMask;
          falloffArr[idx] = combinedFalloff;

          if (i < prevRows && j < prevCols) {
            const prevIdx = i * prevCols + j;
            alphaArr[idx] = prevAlpha[prevIdx];
            targetArr[idx] = prevTarget[prevIdx];
          } else {
            const init = sampleCloudTarget(i, j, combinedFalloff, cloudTime);
            alphaArr[idx] = init;
            targetArr[idx] = init;
          }
        }
      }

      hasSizedOnce = true;
      drawGridFrame(typeof performance !== 'undefined' ? performance.now() : 0);
    }

    function onGridResize() {
      if (!hasSizedOnce) {
        setupGrid();
        return;
      }
      if (resizeTimer) clearTimeout(resizeTimer);
      resizeTimer = setTimeout(() => {
        resizeTimer = null;
        setupGrid();
      }, 110);
    }

    setupGrid();
    const ro = new ResizeObserver(onGridResize);
    ro.observe(canvas);

    function onVisibilityChange() {
      isHidden = document.hidden;
      if (isHidden) {
        stopLoop();
      } else {
        lastFrameMs = typeof performance !== 'undefined' ? performance.now() : 0;
        wakeLoop();
      }
    }
    document.addEventListener('visibilitychange', onVisibilityChange);

    const unsubActivity = derived([windowPaused, shellAnimating], ([w, s]) => w || s).subscribe((nextPaused) => {
      if (nextPaused === activityPaused) return;
      activityPaused = nextPaused;
      if (activityPaused) {
        stopLoop();
      } else {
        lastFrameMs = typeof performance !== 'undefined' ? performance.now() : 0;
        wakeLoop();
      }
    });

    function drawGridFrame(now: number) {
      if (activityPaused || isHidden || disposed || !ctx || !spriteCanvas) return;

      const elapsed = Math.max(16, now - lastFrameMs);
      lastFrameMs = now;

      const dtSec = Math.min(0.1, elapsed * 0.001);
      const dtNorm = dtSec * 60;

      cloudTime += dtSec * 0.55;

      const colorDist =
        Math.abs(targetRgb[0] - currentRgb[0]) +
        Math.abs(targetRgb[1] - currentRgb[1]) +
        Math.abs(targetRgb[2] - currentRgb[2]);
      if (colorDist > 0.4) {
        const colorLerpRate = 1 - Math.pow(0.06, dtSec);
        currentRgb[0] += (targetRgb[0] - currentRgb[0]) * colorLerpRate;
        currentRgb[1] += (targetRgb[1] - currentRgb[1]) * colorLerpRate;
        currentRgb[2] += (targetRgb[2] - currentRgb[2]) * colorLerpRate;
        rebuildSprite(
          Math.round(currentRgb[0]),
          Math.round(currentRgb[1]),
          Math.round(currentRgb[2]),
          currentDpr,
        );
      } else if (colorDist > 0) {
        currentRgb[0] = targetRgb[0];
        currentRgb[1] = targetRgb[1];
        currentRgb[2] = targetRgb[2];
        rebuildSprite(
          Math.round(currentRgb[0]),
          Math.round(currentRgb[1]),
          Math.round(currentRgb[2]),
          currentDpr,
        );
      }

      if (gridFxState.promptActive) {
        if (now - gridFxState.promptStartMs > 350) {
          gridFxState.promptActive = false;
        }
      }
      const promptTarget = gridFxState.promptActive ? 0.50 : 0;
      const promptRate = gridFxState.promptActive ? 0.20 : 0.12;
      gridFxState.promptBrightness +=
        (promptTarget - gridFxState.promptBrightness) * (1 - Math.pow(1 - promptRate, dtNorm));
      if (gridFxState.promptBrightness < 0.002 && !gridFxState.promptActive) {
        gridFxState.promptBrightness = 0;
      }

      gridFxState.tokenSmooth +=
        (gridFxState.tokenImpulse - gridFxState.tokenSmooth) * (1 - Math.pow(1 - 0.22, dtNorm));
      gridFxState.tokenImpulse *= Math.pow(0.88, dtNorm);
      if (gridFxState.tokenImpulse < 0.002) gridFxState.tokenImpulse = 0;
      if (gridFxState.tokenSmooth < 0.002) gridFxState.tokenSmooth = 0;

      const brightMult = 1 + gridFxState.promptBrightness + gridFxState.tokenSmooth * 1.35;
      const subtleFillBoost = gridFxState.promptBrightness * 0.045 + gridFxState.tokenSmooth * 0.035;
      const speedMult = 1 + gridFxState.tokenSmooth * 3.8 + gridFxState.promptBrightness * 1.4;
      const effSpeed = 1 - Math.pow(1 - Math.min(0.35, flickerSpeed * speedMult), dtNorm);
      const retriggerProb = 0.024 * dtNorm * (1 + gridFxState.tokenSmooth * 2.5);

      ctx.clearRect(0, 0, viewW, viewH);

      const step = squareSize + gridGap;

      for (let i = 0; i < rows; i++) {
        const y = i * step;
        const rowOffset = i * cols;
        for (let j = 0; j < cols; j++) {
          const idx = rowOffset + j;
          const falloff = falloffArr[idx];
          if (falloff <= 0.004) continue;

          let a = alphaArr[idx];
          const target = targetArr[idx];

          a += (target - a) * effSpeed;
          alphaArr[idx] = a;

          if (Math.abs(target - a) < 0.015 && Math.random() < retriggerProb) {
            targetArr[idx] = sampleCloudTarget(i, j, falloff, cloudTime);
          }

          const outAlpha = a > 0.006 ? a * brightMult + subtleFillBoost * falloff : subtleFillBoost * 0.35 * falloff;
          if (outAlpha > 0.008) {
            ctx.globalAlpha = outAlpha > 0.96 ? 0.96 : outAlpha;
            ctx.drawImage(spriteCanvas, j * step, y, squareSize, squareSize);
          }
        }
      }
      ctx.globalAlpha = 1;
    }

    function render(now: number) {
      if (activityPaused || isHidden || disposed || !ctx || !spriteCanvas) {
        stopLoop();
        return;
      }
      animationFrameId = requestAnimationFrame(render);

      const targetFps = 30;
      const frameInterval = 1000 / targetFps;
      const elapsed = now - lastDrawMs;
      if (lastDrawMs !== 0 && elapsed < frameInterval - 0.75) return;
      lastDrawMs = lastDrawMs === 0 ? now : now - (elapsed % frameInterval);

      drawGridFrame(now);
    }

    wakeLoop();

    return () => {
      disposed = true;
      stopLoop();
      if (resizeTimer) clearTimeout(resizeTimer);
      ro.disconnect();
      document.removeEventListener('visibilitychange', onVisibilityChange);
      unsubActivity();
      spriteCanvas = null;
    };
  });
</script>

<div class="flickering-grid-root" aria-hidden="true">

  <div
    class="ambient-top-glow"
    style="background: radial-gradient(ellipse 78% 46% at 50% 0%, rgba({rgbString}, 0.065) 0%, rgba({rgbString}, 0.02) 48%, transparent 100%);"
  ></div>

  <canvas bind:this={canvas} class="flicker-canvas"></canvas>
</div>

<style>
  .flickering-grid-root {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    pointer-events: none;
    overflow: hidden;
  }

  .ambient-top-glow {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 60%;
    pointer-events: none;
    transition: background 0.45s ease;
  }

  .flicker-canvas {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    display: block;
    pointer-events: none;
  }
</style>
