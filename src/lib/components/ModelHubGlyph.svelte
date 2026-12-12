<script lang="ts">
  import { onMount, onDestroy } from 'svelte';

  interface Props {
    size?: number;
  }

  let { size = 32 }: Props = $props();

  let canvasEl = $state<HTMLCanvasElement | null>(null);
  let rafId = 0;

  interface Pt3 {
    x: number;
    y: number;
    z: number;
    glow?: number;
  }

  const N = 27;
  const CYCLE_SECS = 11.2;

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

  function rotX(p: Pt3, a: number): Pt3 {
    const ca = Math.cos(a);
    const sa = Math.sin(a);
    return { x: p.x, y: p.y * ca - p.z * sa, z: p.y * sa + p.z * ca };
  }

  function rotY(p: Pt3, a: number): Pt3 {
    const ca = Math.cos(a);
    const sa = Math.sin(a);
    return { x: p.x * ca + p.z * sa, y: p.y, z: -p.x * sa + p.z * ca };
  }

  function rotZ(p: Pt3, a: number): Pt3 {
    const ca = Math.cos(a);
    const sa = Math.sin(a);
    return { x: p.x * ca - p.y * sa, y: p.x * sa + p.y * ca, z: p.z };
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
      // Phase 0: 3x3x3 tensor lattice cube with sweeping diagonal activation
      case 0: {
        const ix = (i % 3) - 1;
        const iy = (Math.floor(i / 3) % 3) - 1;
        const iz = Math.floor(i / 9) - 1;
        const diag = (ix + iy + iz + 3) / 6;
        const wave = Math.sin(tSec * 4.4 - diag * Math.PI * 2);
        const pulse = Math.pow(Math.max(0, (wave + 1) * 0.5), 2.4);
        const step = 0.52 * (1 + 0.06 * pulse);
        const p = { x: ix * step, y: iy * step, z: iz * step };
        const r1 = rotY(p, tSec * 1.05);
        const r2 = rotX(r1, 0.42 + Math.sin(tSec * 0.65) * 0.24);
        return {
          x: r2.x,
          y: r2.y,
          z: r2.z,
          glow: 0.2 + 0.8 * Math.max(pulse, (r2.z + 1) * 0.3),
        };
      }

      // Phase 1: 3D tri-axis hub gyroscope (three tilted orbital rings)
      case 1: {
        const ring = Math.floor(i / 9);
        const idx = i % 9;
        const a = (idx / 9) * Math.PI * 2 + tSec * (1.7 + ring * 0.32);
        const rad = 0.82;
        let p: Pt3;
        if (ring === 0) {
          p = rotX({ x: Math.cos(a) * rad, y: Math.sin(a) * rad, z: 0 }, 0.58);
        } else if (ring === 1) {
          p = rotY({ x: 0, y: Math.cos(a) * rad, z: Math.sin(a) * rad }, 0.58);
        } else {
          p = rotZ({ x: Math.cos(a) * rad, y: 0, z: Math.sin(a) * rad }, 0.58);
        }
        const r = rotY(rotX(p, Math.sin(tSec * 0.55) * 0.25), tSec * 0.55);
        const beacon = Math.pow(Math.max(0, Math.cos(a - tSec * 2.4 - ring * 2.1)), 3);
        return {
          x: r.x,
          y: r.y,
          z: r.z,
          glow: 0.26 + 0.74 * Math.max(beacon, (r.z + 1) * 0.34),
        };
      }

      // Phase 2: 3-arm spiral vortex converging in perspective
      case 2: {
        const arm = i % 3;
        const step = Math.floor(i / 3) / 8;
        const rad = 0.16 + 0.78 * step;
        const angle = arm * ((Math.PI * 2) / 3) + step * Math.PI * 1.55 - tSec * 2.0;
        const yWave = Math.sin(step * Math.PI * 2 - tSec * 3.1) * 0.15;
        const r = rotX(
          {
            x: Math.cos(angle) * rad,
            y: yWave,
            z: Math.sin(angle) * rad,
          },
          0.76 + Math.sin(tSec * 0.7) * 0.14
        );
        const pulse = Math.pow(Math.max(0, Math.sin(tSec * 4.0 - step * Math.PI * 2) * 0.5 + 0.5), 2.2);
        return {
          x: r.x,
          y: r.y,
          z: r.z,
          glow: 0.24 + 0.76 * (0.68 * pulse + 0.32 * clamp01((r.z + 1) * 0.5)),
        };
      }

      // Phase 3: 3-layer neural cascade with forward-pass wave
      default: {
        const layer = Math.floor(i / 9);
        const idx = i % 9;
        const sig = Math.sin(tSec * 4.2 - layer * 1.35);
        const act = Math.pow(Math.max(0, (sig + 1) * 0.5), 2.5);
        const lx = (layer - 1) * 0.62;
        let ly = 0;
        let lz = 0;
        if (idx > 0) {
          const a = ((idx - 1) / 8) * Math.PI * 2 + tSec * (layer % 2 === 0 ? 1.15 : -1.15);
          const layerRad = 0.54 * (1 + 0.1 * act);
          ly = Math.cos(a) * layerRad;
          lz = Math.sin(a) * layerRad;
        }
        const r1 = rotY({ x: lx, y: ly, z: lz }, 0.55 + Math.sin(tSec * 0.8) * 0.2);
        const r2 = rotX(r1, 0.28);
        return {
          x: r2.x,
          y: r2.y,
          z: r2.z,
          glow: 0.2 + 0.8 * act,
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
    const PHASES = 4;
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
      const dotScale = Math.max(0.85, size / 22);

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
        const rad = (0.68 + 0.48 * clamp01((z + 1) * 0.5)) * (0.76 + 0.32 * glow) * dotScale;
        const alpha = clamp01(0.18 + 0.82 * glow);

        pts.push({ sx, sy, z, alpha, rad });
      }

      pts.sort((u, v) => u.z - v.z);

      for (const p of pts) {
        if (p.alpha > 0.62) {
          ctx.beginPath();
          ctx.arc(p.sx, p.sy, p.rad * 2.05, 0, Math.PI * 2);
          ctx.fillStyle = `rgba(${r}, ${g}, ${b}, ${(p.alpha * 0.16).toFixed(3)})`;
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

<span class="hub-glyph-host" style="width: {size}px; height: {size}px;" aria-hidden="true">
  <canvas bind:this={canvasEl} class="hub-glyph-canvas" style="width: {size}px; height: {size}px;"></canvas>
</span>

<style>
  .hub-glyph-host {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    flex-shrink: 0;
    color: rgba(255, 255, 255, 0.92);
  }

  :global(.light-theme) .hub-glyph-host {
    color: #141416;
  }

  .hub-glyph-canvas {
    display: block;
    color: inherit;
  }
</style>
