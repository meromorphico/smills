<script lang="ts">
  import { onMount, onDestroy } from 'svelte';

  let { in: active = false, out: exiting = false }: { in?: boolean; out?: boolean } = $props();

  let canvasEl = $state<HTMLCanvasElement | null>(null);
  let hasRendered = false;

  function createPrng(seedVal = 777) {
    let s = seedVal;
    return function rand() {
      s = (s * 16807 + 0) % 2147483647;
      return (s - 1) / 2147483646;
    };
  }

  function randNorm(rand: () => number) {
    let u = 0, v = 0;
    while (u === 0) u = rand();
    while (v === 0) v = rand();
    return Math.sqrt(-2.0 * Math.log(u)) * Math.cos(2.0 * Math.PI * v);
  }

  function renderGalaxyArc() {
    if (!canvasEl) return;
    const ctx = canvasEl.getContext('2d');
    if (!ctx) return;

    const W = (canvasEl.width = window.innerWidth);
    const H = (canvasEl.height = window.innerHeight);

    ctx.fillStyle = '#000000';
    ctx.fillRect(0, 0, W, H);

    const imgData = ctx.getImageData(0, 0, W, H);
    const data = imgData.data;

    const rand = createPrng(888123);

    const cx = 2.05 * W;
    const cy = -0.45 * H;
    const arcRadius = Math.hypot(0.80 * W - cx, 0.45 * H - cy);

    const angleTop = Math.atan2(-0.15 * H - cy, 0.74 * W - cx);
    const angleBottom = Math.atan2(1.15 * H - cy, 0.92 * W - cx);

    const scale = Math.max(0.7, (W * H) / (1280 * 720));
    const MAIN_COUNT = Math.round(95000 * scale);
    const SUB_COUNT = Math.round(45000 * scale);
    const DUST_COUNT = Math.round(65000 * scale);
    const STARS_COUNT = Math.round(6000 * scale);

    for (let i = 0; i < MAIN_COUNT; i++) {
      const t = rand();
      const angle = angleTop + t * (angleBottom - angleTop);
      const spread = 0.065 * W;
      const offset = randNorm(rand) * spread;
      const r = arcRadius + offset;

      const px = Math.round(cx + r * Math.cos(angle));
      const py = Math.round(cy + r * Math.sin(angle));

      if (px >= 0 && px < W && py >= 0 && py < H) {
        const dNorm = Math.abs(offset) / spread;
        const intensity = Math.exp(-dNorm * dNorm * 1.8);
        const starBrightness = Math.pow(rand(), 1.6) * 235 + 20;
        const val = intensity * starBrightness;

        const idx = (py * W + px) * 4;
        const cur = data[idx];
        const next = Math.min(255, cur + val);
        data[idx] = next;
        data[idx + 1] = next;
        data[idx + 2] = next;
        data[idx + 3] = 255;
      }
    }

    const secondaryR = arcRadius - 0.055 * W;
    for (let i = 0; i < SUB_COUNT; i++) {
      const t = rand();
      const angle = angleTop + t * (angleBottom - angleTop);
      const spread = 0.038 * W;
      const offset = randNorm(rand) * spread;
      const r = secondaryR + offset;

      const px = Math.round(cx + r * Math.cos(angle));
      const py = Math.round(cy + r * Math.sin(angle));

      if (px >= 0 && px < W && py >= 0 && py < H) {
        const dNorm = Math.abs(offset) / spread;
        const intensity = Math.exp(-dNorm * dNorm * 2.2) * 0.7;
        const starBrightness = Math.pow(rand(), 1.8) * 190 + 20;
        const val = intensity * starBrightness;

        const idx = (py * W + px) * 4;
        const cur = data[idx];
        const next = Math.min(255, cur + val);
        data[idx] = next;
        data[idx + 1] = next;
        data[idx + 2] = next;
        data[idx + 3] = 255;
      }
    }

    for (let i = 0; i < DUST_COUNT; i++) {
      const t = rand();
      const angle = angleTop + t * (angleBottom - angleTop);
      const spread = 0.18 * W;
      const offset = randNorm(rand) * spread;
      const r = arcRadius + offset;

      const px = Math.round(cx + r * Math.cos(angle));
      const py = Math.round(cy + r * Math.sin(angle));

      if (px >= 0 && px < W && py >= 0 && py < H) {
        const dNorm = Math.abs(offset) / spread;
        const intensity = Math.exp(-dNorm * dNorm * 1.6) * 0.28;
        const starBrightness = Math.pow(rand(), 2.0) * 140 + 15;
        const val = intensity * starBrightness;

        const idx = (py * W + px) * 4;
        const cur = data[idx];
        const next = Math.min(255, cur + val);
        data[idx] = next;
        data[idx + 1] = next;
        data[idx + 2] = next;
        data[idx + 3] = 255;
      }
    }

    for (let i = 0; i < STARS_COUNT; i++) {
      const px = Math.floor(rand() * W);
      const py = Math.floor(rand() * H);
      const prob = px / W;
      if (rand() < 0.18 + prob * 0.6) {
        const rVal = rand();
        const starVal = rVal > 0.96 ? 160 : (rVal > 0.85 ? 80 : 28);
        const idx = (py * W + px) * 4;
        const cur = data[idx];
        const next = Math.min(255, cur + starVal);
        data[idx] = next;
        data[idx + 1] = next;
        data[idx + 2] = next;
        data[idx + 3] = 255;
      }
    }

    ctx.putImageData(imgData, 0, 0);
  }

  let resizeTimer: ReturnType<typeof setTimeout> | null = null;
  function onResize() {
    if (!hasRendered) return;
    if (resizeTimer) clearTimeout(resizeTimer);
    resizeTimer = setTimeout(renderGalaxyArc, 100);
  }

  $effect(() => {
    if (active && canvasEl && !hasRendered) {
      hasRendered = true;
      renderGalaxyArc();
    }
  });

  onMount(() => {
    window.addEventListener('resize', onResize);
  });

  onDestroy(() => {
    if (typeof window !== 'undefined') {
      window.removeEventListener('resize', onResize);
    }
    if (resizeTimer) clearTimeout(resizeTimer);
  });
</script>

<div class="splash-bg" class:in={active} class:out={exiting} aria-hidden="true">

  <canvas bind:this={canvasEl} class="galaxy-canvas"></canvas>

  <div class="vignette"></div>
</div>

<style>
  .splash-bg {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    overflow: hidden;
    background: #000000;
    pointer-events: none;
    user-select: none;
    opacity: 0;
    transform: scale(1.03);
    transition:
      opacity 1.35s cubic-bezier(0.25, 0.6, 0.3, 1),
      transform 2.6s cubic-bezier(0.22, 1, 0.36, 1);
  }

  .splash-bg.in {
    opacity: 1;
    transform: scale(1);
  }

  .splash-bg.out {
    opacity: 0;
    transform: scale(0.98);
    transition:
      opacity 0.75s ease,
      transform 0.75s ease;
  }

  canvas.galaxy-canvas {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    pointer-events: none;
    display: block;
  }

  .vignette {
    position: absolute;
    inset: 0;
    background: radial-gradient(
      ellipse 96% 86% at 50% 50%,
      transparent 45%,
      rgba(0, 0, 0, 0.45) 75%,
      #000000 100%
    );
    pointer-events: none;
  }
</style>
