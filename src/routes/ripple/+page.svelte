<script lang="ts">
  import { onMount } from 'svelte';

  interface AuraPayload {
    portalWidth?: number;
    topMargin?: number;
    screenW?: number;
    screenH?: number;
  }

  let canvasEl = $state<HTMLCanvasElement | null>(null);
  let destroyed = false;
  let rafId = 0;
  let unlistenTrigger: (() => void) | null = null;
  let unlistenExit: (() => void) | null = null;

  let portalWidthPx = 440;
  let animStartMs = 0;
  let exiting = false;
  let exitStartMs = 0;
  let exitStartVal = 0;
  let lastTriggerMs = 0;

  const TOTAL_LIFE_SEC = 7.0;
  const EARLY_EXIT_SEC = 0.55;

  const VERT_SRC = `#version 300 es
precision highp float;
in vec2 aPos;
void main() {
  gl_Position = vec4(aPos, 0.0, 1.0);
}
`;

  const FRAG_SRC = `#version 300 es
precision highp float;

uniform vec2 uResolution;
uniform float uDpr;
uniform float uTime;
uniform float uPortalWidth;
uniform float uExitAlpha;

out vec4 fragColor;

float ign(vec2 p) {
  vec3 magic = vec3(0.06711056, 0.00583715, 52.9829189);
  return fract(magic.z * fract(dot(p, magic.xy)));
}

float hash21(vec2 p) {
  p = fract(p * vec2(123.34, 456.21));
  p += dot(p, p + 45.32);
  return fract(p.x * p.y);
}

float valueNoise(vec2 p) {
  vec2 i = floor(p);
  vec2 f = fract(p);
  f = f * f * (3.0 - 2.0 * f);
  float a = hash21(i);
  float b = hash21(i + vec2(1.0, 0.0));
  float c = hash21(i + vec2(0.0, 1.0));
  float d = hash21(i + vec2(1.0, 1.0));
  return mix(mix(a, b, f.x), mix(c, d, f.x), f.y);
}

void main() {
  vec2 fragPx = vec2(gl_FragCoord.x, uResolution.y - gl_FragCoord.y);
  vec2 halfSize = uResolution * 0.5;
  float minDim = min(uResolution.x, uResolution.y);

  // Soft distance inward from screen edges (NO sharp rounded-bezel rim outline)
  float distX = min(fragPx.x, uResolution.x - fragPx.x);
  float distY = min(fragPx.y, uResolution.y - fragPx.y);
  float edgeDist = min(distX, distY);

  // Side emphasis (left/right side blur + soft top/bottom periphery)
  float sideWeight = exp(-pow(distX / (190.0 * uDpr), 1.55));
  float vertWeight = exp(-pow(distY / (145.0 * uDpr), 1.55));
  float normY = clamp(fragPx.y / max(1.0, uResolution.y), 0.0, 1.0);
  float centerDx = abs(fragPx.x - halfSize.x);

  // Organic frosted silk motion for ambient blur
  vec2 noiseUv = fragPx / max(1.0, minDim) * 2.8;
  float n1 = valueNoise(noiseUv + vec2(uTime * 0.28, -uTime * 0.22));
  float n2 = valueNoise(noiseUv * 2.0 + vec2(-uTime * 0.19, uTime * 0.25));
  float mist = 0.85 + 0.15 * (n1 * 0.65 + n2 * 0.35);

  // 1) Blurry radial wave expanding from center of screen in all directions (0 -> ~1.55s)
  vec2 centered = (fragPx - halfSize) / vec2(1.0, 0.90);
  float rPx = length(centered);
  float maxR = length(halfSize / vec2(1.0, 0.90)) * 1.15;

  // Organic wobble so wavefront feels fluid & optical rather than geometric
  float angleNoise = valueNoise(vec2(atan(centered.y, centered.x) * 1.6, uTime * 0.9)) - 0.5;
  float rWarped = rPx + angleNoise * 26.0 * uDpr;

  float w1P = clamp(uTime / 1.15, 0.0, 1.0);
  float w1Ease = 1.0 - pow(1.0 - w1P, 2.35);
  float w1Radius = w1Ease * maxR;
  float w1Sigma = mix(64.0, 185.0, w1Ease) * uDpr;
  float w1Band = exp(-pow((rWarped - w1Radius) / w1Sigma, 2.0));
  float w1Fade = smoothstep(0.0, 0.08, uTime) * pow(1.0 - w1P, 1.45);

  // Trailing soft secondary blurry wave (0.10s -> 1.50s)
  float w2T = max(0.0, uTime - 0.10);
  float w2P = clamp(w2T / 1.38, 0.0, 1.0);
  float w2Ease = 1.0 - pow(1.0 - w2P, 2.15);
  float w2Radius = w2Ease * maxR * 1.04;
  float w2Sigma = mix(84.0, 225.0, w2Ease) * uDpr;
  float w2Band = exp(-pow((rWarped - w2Radius) / w2Sigma, 2.0));
  float w2Fade = smoothstep(0.0, 0.12, w2T) * pow(1.0 - w2P, 1.75);

  // Soft central bloom flash where the wave originates
  float centerFlash = exp(-pow(rPx / (190.0 * uDpr), 2.0))
    * (1.0 - exp(-uTime * 18.0))
    * pow(1.0 - clamp(uTime / 0.52, 0.0, 1.0), 2.0) * 0.24;

  float centerWave = (w1Band * w1Fade * 0.28 + w2Band * w2Fade * 0.16) * mist + centerFlash;

  // 2) Wide soft white edge & side blur lingering smoothly for ~7 seconds
  float edgeAttack = smoothstep(0.0, 0.30, uTime);
  // Subtle surge when center wave arrives at screen sides (~0.32s - 1.1s), then calm 7s linger
  float surge = exp(-pow((uTime - 0.52) / 0.42, 2.0)) * 0.35;
  float lingerDecay = pow(1.0 - clamp((uTime - 1.0) / 6.0, 0.0, 1.0), 1.45);
  float breathe = 0.90 + 0.10 * sin(uTime * 1.35);

  // Pure diffuse Gaussian edge fog (NO sharp border outline, strong soft side/wall blur)
  float wideFog = exp(-pow(edgeDist / (185.0 * uDpr), 1.42));
  float sideFog = (sideWeight * 0.72 + vertWeight * 0.42) * (0.90 + 0.10 * wideFog);
  float edgeGlow = (wideFog * 0.24 + sideFog * 0.24) * mist * edgeAttack * (lingerDecay * breathe + surge * lingerDecay);

  // Soft top-center glow where card drops down
  float portalSigma = max(170.0 * uDpr, uPortalWidth * uDpr * 0.68);
  float portalX = exp(-pow(centerDx / portalSigma, 2.0));
  float portalY = exp(-pow(normY / 0.22, 1.45));
  float portalGlow = portalX * portalY * smoothstep(0.04, 0.35, uTime) * pow(1.0 - clamp((uTime - 0.3) / 2.2, 0.0, 1.0), 1.8) * 0.22;

  float totalAlpha = clamp((centerWave + edgeGlow + portalGlow) * uExitAlpha, 0.0, 0.62);

  // Strictly pure neutral white (zero blue tint)
  vec3 col = vec3(1.0, 1.0, 1.0);

  // Dither to prevent 8-bit banding in long subtle fades
  float dither = (ign(gl_FragCoord.xy) - 0.5) / 255.0;
  float alpha = clamp(totalAlpha + dither * step(0.0015, totalAlpha), 0.0, 1.0);

  fragColor = vec4(col * alpha, alpha);
}
`;

  function computeEnvelope(tSec: number): number {
    const attack = Math.min(1, tSec / 0.34);
    const decayP = Math.max(0, Math.min(1, (tSec - 0.75) / (TOTAL_LIFE_SEC - 0.75)));
    return attack * Math.pow(1 - decayP, 1.65);
  }

  async function hideOverlay() {
    try {
      const { invoke } = await import('@tauri-apps/api/core');
      await invoke('spotlight_hide_ripple');
    } catch {}
  }

  onMount(() => {
    const canvas = canvasEl;
    if (!canvas) return;

    const gl = canvas.getContext('webgl2', {
      alpha: true,
      antialias: false,
      depth: false,
      stencil: false,
      premultipliedAlpha: true,
      powerPreference: 'high-performance',
    });

    let ctx2d: CanvasRenderingContext2D | null = null;
    let program: WebGLProgram | null = null;
    let vao: WebGLVertexArrayObject | null = null;
    let vbo: WebGLBuffer | null = null;
    let locRes: WebGLUniformLocation | null = null;
    let locDpr: WebGLUniformLocation | null = null;
    let locTime: WebGLUniformLocation | null = null;
    let locPortal: WebGLUniformLocation | null = null;
    let locExit: WebGLUniformLocation | null = null;

    if (gl) {
      const compile = (type: number, src: string) => {
        const s = gl.createShader(type);
        if (!s) return null;
        gl.shaderSource(s, src);
        gl.compileShader(s);
        if (!gl.getShaderParameter(s, gl.COMPILE_STATUS)) {
          gl.deleteShader(s);
          return null;
        }
        return s;
      };
      const vs = compile(gl.VERTEX_SHADER, VERT_SRC);
      const fs = compile(gl.FRAGMENT_SHADER, FRAG_SRC);
      if (vs && fs) {
        const p = gl.createProgram();
        if (p) {
          gl.attachShader(p, vs);
          gl.attachShader(p, fs);
          gl.linkProgram(p);
          gl.deleteShader(vs);
          gl.deleteShader(fs);
          if (gl.getProgramParameter(p, gl.LINK_STATUS)) {
            program = p;
            locRes = gl.getUniformLocation(p, 'uResolution');
            locDpr = gl.getUniformLocation(p, 'uDpr');
            locTime = gl.getUniformLocation(p, 'uTime');
            locPortal = gl.getUniformLocation(p, 'uPortalWidth');
            locExit = gl.getUniformLocation(p, 'uExitAlpha');

            vao = gl.createVertexArray();
            vbo = gl.createBuffer();
            gl.bindVertexArray(vao);
            gl.bindBuffer(gl.ARRAY_BUFFER, vbo);
            gl.bufferData(
              gl.ARRAY_BUFFER,
              new Float32Array([-1, -1, 3, -1, -1, 3]),
              gl.STATIC_DRAW,
            );
            const posLoc = gl.getAttribLocation(p, 'aPos');
            gl.enableVertexAttribArray(posLoc);
            gl.vertexAttribPointer(posLoc, 2, gl.FLOAT, false, 0, 0);
            gl.bindVertexArray(null);
          } else {
            gl.deleteProgram(p);
          }
        }
      }
    }

    if (!program) {
      ctx2d = canvas.getContext('2d');
    }

    const syncSize = () => {
      if (!canvas) return;
      const dpr = Math.min(window.devicePixelRatio || 1, 2);
      const w = Math.max(1, Math.round(window.innerWidth * dpr));
      const h = Math.max(1, Math.round(window.innerHeight * dpr));
      if (canvas.width !== w || canvas.height !== h) {
        canvas.width = w;
        canvas.height = h;
      }
      if (gl && program) {
        gl.viewport(0, 0, w, h);
      }
    };

    const drawFallback2d = (tSec: number, exitAlpha: number) => {
      if (!ctx2d || !canvas) return;
      const w = canvas.width;
      const h = canvas.height;
      const dpr = Math.min(window.devicePixelRatio || 1, 2);
      ctx2d.clearRect(0, 0, w, h);

      const env = computeEnvelope(tSec) * exitAlpha;
      if (env <= 0.002) return;

      const edgePx = 150 * dpr;
      const gTop = ctx2d.createLinearGradient(0, 0, 0, edgePx);
      gTop.addColorStop(0, `rgba(255,255,255,${(0.32 * env).toFixed(3)})`);
      gTop.addColorStop(0.45, `rgba(255,255,255,${(0.11 * env).toFixed(3)})`);
      gTop.addColorStop(1, 'rgba(255,255,255,0)');
      ctx2d.fillStyle = gTop;
      ctx2d.fillRect(0, 0, w, edgePx);

      const gBot = ctx2d.createLinearGradient(0, h, 0, h - edgePx);
      gBot.addColorStop(0, `rgba(255,255,255,${(0.28 * env).toFixed(3)})`);
      gBot.addColorStop(0.45, `rgba(255,255,255,${(0.09 * env).toFixed(3)})`);
      gBot.addColorStop(1, 'rgba(255,255,255,0)');
      ctx2d.fillStyle = gBot;
      ctx2d.fillRect(0, h - edgePx, w, edgePx);

      const gLeft = ctx2d.createLinearGradient(0, 0, edgePx * 1.2, 0);
      gLeft.addColorStop(0, `rgba(255,255,255,${(0.36 * env).toFixed(3)})`);
      gLeft.addColorStop(0.45, `rgba(255,255,255,${(0.12 * env).toFixed(3)})`);
      gLeft.addColorStop(1, 'rgba(255,255,255,0)');
      ctx2d.fillStyle = gLeft;
      ctx2d.fillRect(0, 0, edgePx * 1.2, h);

      const gRight = ctx2d.createLinearGradient(w, 0, w - edgePx * 1.2, 0);
      gRight.addColorStop(0, `rgba(255,255,255,${(0.36 * env).toFixed(3)})`);
      gRight.addColorStop(0.45, `rgba(255,255,255,${(0.12 * env).toFixed(3)})`);
      gRight.addColorStop(1, 'rgba(255,255,255,0)');
      ctx2d.fillStyle = gRight;
      ctx2d.fillRect(w - edgePx * 1.2, 0, edgePx * 1.2, h);

      if (tSec < 1.25) {
        const p = Math.min(1, tSec / 1.15);
        const r = (1 - Math.pow(1 - p, 2.3)) * Math.hypot(w, h) * 0.65;
        const wf = Math.pow(1 - p, 1.5) * exitAlpha;
        const gr = ctx2d.createRadialGradient(w * 0.5, h * 0.5, Math.max(0, r - 110 * dpr), w * 0.5, h * 0.5, r + 110 * dpr);
        gr.addColorStop(0, 'rgba(255,255,255,0)');
        gr.addColorStop(0.5, `rgba(255,255,255,${(0.24 * wf).toFixed(3)})`);
        gr.addColorStop(1, 'rgba(255,255,255,0)');
        ctx2d.fillStyle = gr;
        ctx2d.fillRect(0, 0, w, h);
      }
    };

    const stopAndClear = () => {
      if (rafId) {
        cancelAnimationFrame(rafId);
        rafId = 0;
      }
      if (gl && program) {
        gl.clearColor(0, 0, 0, 0);
        gl.clear(gl.COLOR_BUFFER_BIT);
      } else if (ctx2d && canvas) {
        ctx2d.clearRect(0, 0, canvas.width, canvas.height);
      }
      void hideOverlay();
    };

    const renderFrame = (now: number) => {
      if (destroyed) return;
      syncSize();

      const tSec = Math.max(0, (now - animStartMs) * 0.001);
      let exitAlpha = 1;
      if (exiting) {
        const ep = Math.min(1, Math.max(0, (now - exitStartMs) * 0.001 / EARLY_EXIT_SEC));
        exitAlpha = exitStartVal * Math.pow(1 - ep, 2.0);
        if (ep >= 1) {
          stopAndClear();
          return;
        }
      }

      if (tSec >= TOTAL_LIFE_SEC) {
        stopAndClear();
        return;
      }

      const dpr = Math.min(window.devicePixelRatio || 1, 2);
      if (gl && program && vao) {
        gl.useProgram(program);
        gl.bindVertexArray(vao);
        gl.clearColor(0, 0, 0, 0);
        gl.clear(gl.COLOR_BUFFER_BIT);
        gl.uniform2f(locRes, canvas.width, canvas.height);
        gl.uniform1f(locDpr, dpr);
        gl.uniform1f(locTime, tSec);
        gl.uniform1f(locPortal, portalWidthPx);
        gl.uniform1f(locExit, exitAlpha);
        gl.drawArrays(gl.TRIANGLES, 0, 3);
      } else {
        drawFallback2d(tSec, exitAlpha);
      }

      rafId = requestAnimationFrame(renderFrame);
    };

    const startAura = (payload?: AuraPayload) => {
      const now = performance.now();
      if (payload?.portalWidth && Number.isFinite(payload.portalWidth)) {
        portalWidthPx = payload.portalWidth;
      }
      if (now - lastTriggerMs < 110 && rafId) {
        return;
      }
      lastTriggerMs = now;
      exiting = false;
      exitStartVal = 1;
      animStartMs = now;
      syncSize();
      if (rafId) cancelAnimationFrame(rafId);
      rafId = requestAnimationFrame(renderFrame);
    };

    const startEarlyExit = () => {
      if (!rafId || exiting) return;
      const now = performance.now();
      exiting = true;
      exitStartMs = now;
      exitStartVal = 1;
    };

    window.addEventListener('resize', syncSize);

    import('@tauri-apps/api/event')
      .then(({ listen }) => {
        if (destroyed) return;
        listen<AuraPayload>('trigger-ripple', event => {
          startAura(event.payload);
        }).then(unsub => {
          if (destroyed) unsub();
          else unlistenTrigger = unsub;
        });

        listen('ripple-exit', () => {
          startEarlyExit();
        }).then(unsub => {
          if (destroyed) unsub();
          else unlistenExit = unsub;
        });
      })
      .catch(() => {});

    startAura();

    return () => {
      destroyed = true;
      if (rafId) cancelAnimationFrame(rafId);
      window.removeEventListener('resize', syncSize);
      if (unlistenTrigger) unlistenTrigger();
      if (unlistenExit) unlistenExit();
      if (gl) {
        if (program) gl.deleteProgram(program);
        if (vbo) gl.deleteBuffer(vbo);
        if (vao) gl.deleteVertexArray(vao);
      }
      ctx2d = null;
    };
  });
</script>

<div class="aura-viewport" aria-hidden="true">
  <canvas bind:this={canvasEl} class="aura-canvas"></canvas>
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

  .aura-viewport {
    position: fixed;
    inset: 0;
    width: 100vw;
    height: 100vh;
    overflow: hidden;
    pointer-events: none;
    z-index: 999999;
  }

  .aura-canvas {
    width: 100%;
    height: 100%;
    display: block;
    pointer-events: none;
  }
</style>
