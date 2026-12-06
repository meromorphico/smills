<script lang="ts">
  import { onMount, onDestroy } from 'svelte';

  interface Props {
    size?: number;
  }

  let { size = 18 }: Props = $props();

  let canvasEl = $state<HTMLCanvasElement | null>(null);
  let rafId = 0;

  interface Pt3 {
    x: number;
    y: number;
    z: number;
    glow?: number;
  }

  const N = 25;
  const CYCLE_SECS = 12.5;

  const SPHERE: Pt3[] = Array.from({ length: N }, (_, i) => {
    const phi = Math.acos(1 - (2 * (i + 0.5)) / N);
    const theta = Math.PI * (1 + Math.sqrt(5)) * i;
    return {
      x: Math.sin(phi) * Math.cos(theta),
      y: Math.cos(phi),
      z: Math.sin(phi) * Math.sin(theta),
    };
  });

  const MATRIX: Pt3[] = Array.from({ length: N }, (_, i) => {
    const col = i % 5;
    const row = Math.floor(i / 5);
    return {
      x: (col - 2) * 0.44,
      y: (row - 2) * 0.44,
      z: 0,
    };
  });

  function clamp01(v: number): number {
    return v < 0 ? 0 : v > 1 ? 1 : v;
  }

  function easeInOut(t: number): number {
    const c = clamp01(t);
    return c < 0.5 ? 4 * c * c * c : 1 - Math.pow(-2 * c + 2, 3) / 2;
  }

  function lerp(a: number, b: number, t: number): number {
    return a + (b - a) * t;
  }

  function rotY(p: Pt3, a: number): Pt3 {
    const ca = Math.cos(a);
    const sa = Math.sin(a);
    return { x: p.x * ca + p.z * sa, y: p.y, z: -p.x * sa + p.z * ca };
  }

  function rotX(p: Pt3, a: number): Pt3 {
    const ca = Math.cos(a);
    const sa = Math.sin(a);
    return { x: p.x, y: p.y * ca - p.z * sa, z: p.y * sa + p.z * ca };
  }

  function parseRgb(cssColor: string): [number, number, number] {
    const m = cssColor.match(/\d+/g);
    if (m && m.length >= 3) {
      return [Number(m[0]), Number(m[1]), Number(m[2])];
    }
    return [255, 255, 255];
  }

  function samplePhase(phaseIdx: number, i: number, tSec: number): Pt3 {
    switch (phaseIdx) {
      case 0: {
        const r1 = rotY(SPHERE[i], tSec * 1.35);
        const r2 = rotX(r1, Math.sin(tSec * 0.7) * 0.55 + 0.35);
        const pulse = 0.92 + 0.08 * Math.sin(tSec * 2.4 + i * 0.25);
        return { x: r2.x * pulse, y: r2.y * pulse, z: r2.z * pulse, glow: 0.45 + 0.55 * ((r2.z + 1) * 0.5) };
      }
      case 1: {
        const base = MATRIX[i];
        const col = i % 5;
        const row = Math.floor(i / 5);
        const diag = (col + row) / 8;
        const wave = Math.sin(tSec * 5.2 - diag * Math.PI * 2.2);
        const glow = 0.22 + 0.78 * Math.pow(Math.max(0, (wave + 1) * 0.5), 2.2);
        return { x: base.x, y: base.y, z: (glow - 0.5) * 0.4, glow };
      }
      case 2: {
        const strand = i % 2;
        const k = Math.floor(i / 2) / 12;
        const angle = k * Math.PI * 2.8 + tSec * 3.1 + strand * Math.PI;
        const rad = 0.32 + 0.62 * Math.sin(k * Math.PI);
        const p = {
          x: Math.cos(angle) * rad,
          y: (k - 0.5) * 1.75,
          z: Math.sin(angle) * rad,
        };
        const r = rotX(p, 0.35);
        return { x: r.x, y: r.y, z: r.z, glow: 0.35 + 0.65 * ((r.z + 1) * 0.5) };
      }
      case 3: {
        const a = (i / N) * Math.PI * 2 + tSec * 1.8;
        const head = (tSec * 2.6) % (Math.PI * 2);
        const diff = Math.atan2(Math.sin(a - head), Math.cos(a - head));
        const trail = diff <= 0 ? Math.exp(diff * 1.15) : Math.exp(-diff * 4.5);
        const radius = 0.84 + 0.08 * trail;
        return {
          x: Math.cos(a) * radius,
          y: Math.sin(a) * radius,
          z: trail * 0.6,
          glow: 0.18 + 0.82 * trail,
        };
      }
      default: {
        const breath = 0.08 + 0.14 * Math.abs(Math.sin(tSec * 4.2));
        const a = (i / N) * Math.PI * 2 + tSec * 4.5;
        return {
          x: Math.cos(a) * breath,
          y: Math.sin(a) * breath,
          z: 0.7,
          glow: 0.95,
        };
      }
    }
  }

  onMount(() => {
    const canvas = canvasEl;
    if (!canvas) return;
    const ctx = canvas.getContext('2d');
    if (!ctx) return;

    const dpr = Math.min(window.devicePixelRatio || 1, 2);
    canvas.width = Math.round(size * dpr);
    canvas.height = Math.round(size * dpr);

    const startTime = performance.now();
    const PHASES = 5;
    const PHASE_DUR = CYCLE_SECS / PHASES;
    const MORPH_FRAC = 0.34;

    const render = (now: number) => {
      const elapsed = (now - startTime) / 1000;
      const cyclePos = (elapsed % CYCLE_SECS) / PHASE_DUR;
      const pIdx = Math.floor(cyclePos) % PHASES;
      const nextIdx = (pIdx + 1) % PHASES;
      const local = cyclePos - Math.floor(cyclePos);

      const morphStart = 1 - MORPH_FRAC;
      const mix = local > morphStart ? easeInOut((local - morphStart) / MORPH_FRAC) : 0;

      const [r, g, b] = parseRgb(getComputedStyle(canvas).color);

      ctx.save();
      ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
      ctx.clearRect(0, 0, size, size);

      const cx = size * 0.5;
      const cy = size * 0.5;
      const scale = size * 0.38;

      const pts: Array<{ sx: number; sy: number; z: number; alpha: number; rad: number }> = [];

      for (let i = 0; i < N; i++) {
        const a = samplePhase(pIdx, i, elapsed);
        const bPt = mix > 0 ? samplePhase(nextIdx, i, elapsed) : a;

        const x = lerp(a.x, bPt.x, mix);
        const y = lerp(a.y, bPt.y, mix);
        const z = lerp(a.z, bPt.z, mix);
        const glow = lerp(a.glow ?? 0.7, bPt.glow ?? 0.7, mix);

        const persp = 1 / (1 - z * 0.22);
        const sx = cx + x * scale * persp;
        const sy = cy + y * scale * persp;
        const rad = (0.72 + 0.55 * clamp01((z + 1) * 0.5)) * (0.78 + 0.35 * glow);
        const alpha = clamp01(0.18 + 0.82 * glow);

        pts.push({ sx, sy, z, alpha, rad });
      }

      pts.sort((u, v) => u.z - v.z);

      for (const p of pts) {
        if (p.alpha > 0.65) {
          ctx.beginPath();
          ctx.arc(p.sx, p.sy, p.rad * 2.1, 0, Math.PI * 2);
          ctx.fillStyle = `rgba(${r}, ${g}, ${b}, ${(p.alpha * 0.18).toFixed(3)})`;
          ctx.fill();
        }
        ctx.beginPath();
        ctx.arc(p.sx, p.sy, p.rad, 0, Math.PI * 2);
        ctx.fillStyle = `rgba(${r}, ${g}, ${b}, ${p.alpha.toFixed(3)})`;
        ctx.fill();
      }

      ctx.restore();
      rafId = requestAnimationFrame(render);
    };

    rafId = requestAnimationFrame(render);
  });

  onDestroy(() => {
    if (rafId) cancelAnimationFrame(rafId);
  });
</script>

<span class="working-glyph-host" style="width: {size}px; height: {size}px;" aria-hidden="true">
  <canvas bind:this={canvasEl} class="working-glyph-canvas" style="width: {size}px; height: {size}px;"></canvas>
</span>

<style>
  .working-glyph-host {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    flex-shrink: 0;
    color: #ffffff;
  }

  :global(.light-theme) .working-glyph-host {
    color: #111111;
  }

  .working-glyph-canvas {
    display: block;
    color: inherit;
  }
</style>
