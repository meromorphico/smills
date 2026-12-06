<script lang="ts">
  import { onMount, onDestroy } from 'svelte';

  let canvasEl = $state<HTMLCanvasElement>();
  let ctx: CanvasRenderingContext2D | null = null;
  let animId: number | null = null;
  let unlistenTrigger: (() => void) | null = null;
  let destroyed = false;
  let lastFrameTime = 0;

  interface Wave {
    cx: number;
    cy: number;
    radius: number;
    maxRadius: number;
    speed: number;
    amplitude: number;
    wavelength: number;
    age: number;
    life: number;
  }

  let waves: Wave[] = [];
  let isRippling = $state(false);

  function createRipple(x: number, y: number) {
    const maxR = Math.max(window.innerWidth, window.innerHeight) * 1.4;

    waves = [
      { cx: x, cy: y, radius: 0, maxRadius: maxR, speed: 18, amplitude: 1.0, wavelength: 40, age: 0, life: 1.25 },
      { cx: x, cy: y, radius: -35, maxRadius: maxR, speed: 17, amplitude: 0.85, wavelength: 48, age: 0, life: 1.25 },
      { cx: x, cy: y, radius: -75, maxRadius: maxR, speed: 16, amplitude: 0.7, wavelength: 56, age: 0, life: 1.25 },
      { cx: x, cy: y, radius: -120, maxRadius: maxR, speed: 15, amplitude: 0.55, wavelength: 65, age: 0, life: 1.25 },
      { cx: x, cy: y, radius: -170, maxRadius: maxR, speed: 14, amplitude: 0.4, wavelength: 75, age: 0, life: 1.25 },
      { cx: x, cy: y, radius: -230, maxRadius: maxR, speed: 13, amplitude: 0.28, wavelength: 85, age: 0, life: 1.25 },
    ];
    isRippling = true;
    lastFrameTime = performance.now();
    startAnimation();
  }

  function startAnimation() {
    if (animId) cancelAnimationFrame(animId);

    const render = (now: number) => {
      if (!canvasEl || destroyed) return;
      if (!ctx) {
        ctx = canvasEl.getContext('2d');
      }
      if (!ctx) return;

      const dtSec = Math.min(0.08, Math.max(0.001, (now - lastFrameTime) * 0.001));
      lastFrameTime = now;
      const dtNorm = dtSec * 60;

      ctx.clearRect(0, 0, canvasEl.width, canvasEl.height);

      let activeCount = 0;

      for (const w of waves) {
        w.age += dtSec;
        w.radius += w.speed * dtNorm;

        if (w.radius > 0 && w.age < w.life) {
          activeCount++;
          const progress = Math.min(1, w.age / w.life);

          const fade = Math.pow(1 - progress, 1.8) * w.amplitude;

          if (fade > 0.005) {
            ctx.save();

            ctx.beginPath();
            ctx.arc(w.cx, w.cy, w.radius, 0, Math.PI * 2);
            ctx.lineWidth = Math.max(1.5, (1 - progress * 0.5) * 4);
            ctx.strokeStyle = `rgba(255, 255, 255, ${fade * 0.38})`;
            ctx.stroke();

            if (w.radius > 8) {
              ctx.beginPath();
              ctx.arc(w.cx, w.cy, Math.max(0, w.radius - w.wavelength * 0.3), 0, Math.PI * 2);
              ctx.lineWidth = 2.5;
              ctx.strokeStyle = `rgba(200, 230, 255, ${fade * 0.22})`;
              ctx.stroke();
            }

            ctx.beginPath();
            ctx.arc(w.cx, w.cy, w.radius + w.wavelength * 0.35, 0, Math.PI * 2);
            ctx.lineWidth = 3.5;
            ctx.strokeStyle = `rgba(0, 0, 0, ${fade * 0.18})`;
            ctx.stroke();

            ctx.restore();
          }
        }
      }

      const firstWave = waves[0];
      const splashDuration = 0.37;
      if (firstWave && firstWave.age < splashDuration) {
        const dropFade = 1 - firstWave.age / splashDuration;
        const grad = ctx.createRadialGradient(firstWave.cx, firstWave.cy, 0, firstWave.cx, firstWave.cy, 90);
        grad.addColorStop(0, `rgba(255, 255, 255, ${dropFade * 0.5})`);
        grad.addColorStop(0.3, `rgba(210, 240, 255, ${dropFade * 0.25})`);
        grad.addColorStop(1, 'rgba(255, 255, 255, 0)');
        ctx.fillStyle = grad;
        ctx.beginPath();
        ctx.arc(firstWave.cx, firstWave.cy, 90, 0, Math.PI * 2);
        ctx.fill();
      }

      if (activeCount > 0) {
        animId = requestAnimationFrame(render);
      } else {
        isRippling = false;
        hideRipple();
      }
    };

    animId = requestAnimationFrame(render);
  }

  async function hideRipple() {
    try {
      const { invoke } = await import('@tauri-apps/api/core');
      await invoke('spotlight_hide_ripple');
    } catch {

    }
  }

  function resizeCanvas() {
    if (!canvasEl) return;
    const dpr = Math.min(window.devicePixelRatio || 1, 2);
    canvasEl.width = window.innerWidth * dpr;
    canvasEl.height = window.innerHeight * dpr;
    ctx = canvasEl.getContext('2d');
    if (ctx) {
      ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    }
  }

  onMount(() => {
    resizeCanvas();
    window.addEventListener('resize', resizeCanvas);

    const defaultX = window.innerWidth / 2;
    const defaultY = 75;

    import('@tauri-apps/api/event').then(({ listen }) => {
      if (destroyed) return;
      listen('trigger-ripple', () => {
        resizeCanvas();
        createRipple(window.innerWidth / 2, 75);
      }).then(unsub => {
        if (destroyed) {
          unsub();
        } else {
          unlistenTrigger = unsub;
        }
      });
    }).catch(() => {
      createRipple(defaultX, defaultY);
    });

    createRipple(defaultX, defaultY);

    return () => {
      destroyed = true;
      if (animId) cancelAnimationFrame(animId);
      window.removeEventListener('resize', resizeCanvas);
      if (unlistenTrigger) unlistenTrigger();
      ctx = null;
    };
  });
</script>

<div class="ripple-viewport">
  <canvas bind:this={canvasEl} class="ripple-canvas"></canvas>
</div>

<style>
  :global(html), :global(body) {
    margin: 0;
    padding: 0;
    width: 100vw;
    height: 100vh;
    overflow: hidden;
    background: transparent !important;
    pointer-events: none !important;
    user-select: none;
  }

  .ripple-viewport {
    position: fixed;
    inset: 0;
    width: 100vw;
    height: 100vh;
    overflow: hidden;
    pointer-events: none;
    z-index: 999999;
  }

  .ripple-canvas {
    width: 100%;
    height: 100%;
    display: block;
    pointer-events: none;
  }
</style>
