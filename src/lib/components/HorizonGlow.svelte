<script lang="ts">
  import { onMount } from 'svelte';
  import { derived } from 'svelte/store';
  import { windowPaused, shellAnimating } from '../stores/config';

  interface Props {

    color?: string;

    visible?: boolean;
  }

  let {
    color = '#737373',
    visible = true,
  }: Props = $props();

  let canvas = $state<HTMLCanvasElement | null>(null);

  function parseHexToNormalizedRgb(hex: string): [number, number, number] {
    let c = (hex || '#737373').replace('#', '').trim();
    if (c.length === 3) {
      c = c.split('').map(x => x + x).join('');
    }
    if (c.length !== 6) return [115 / 255, 115 / 255, 115 / 255];
    const num = parseInt(c, 16);
    if (Number.isNaN(num)) return [115 / 255, 115 / 255, 115 / 255];
    return [
      ((num >> 16) & 255) / 255,
      ((num >> 8) & 255) / 255,
      (num & 255) / 255,
    ];
  }

  let targetRgb: [number, number, number] = [115 / 255, 115 / 255, 115 / 255];
  let currentRgb: [number, number, number] = [115 / 255, 115 / 255, 115 / 255];
  let hasInitColor = false;

  let currentReveal = 0;
  let revealFrom = 0;
  let revealTo = 0;
  let revealStartMs = 0;
  let revealDurationMs = 1500;
  let revealAnimating = false;
  let lastVisibleState: boolean | null = null;

  let wakeLoop: (() => void) | null = null;
  let stopLoop: (() => void) | null = null;
  let clearCanvas: (() => void) | null = null;

  function startRevealTransition(show: boolean) {
    if (lastVisibleState === show) return;
    const target = show ? 1 : 0;
    if (Math.abs(currentReveal - target) <= 0.0005) {
      currentReveal = target;
      revealFrom = target;
      revealTo = target;
      revealAnimating = false;
      lastVisibleState = show;
      if (!show) {
        clearCanvas?.();
        stopLoop?.();
      } else {
        wakeLoop?.();
      }
      return;
    }
    lastVisibleState = show;
    revealFrom = currentReveal;
    revealTo = target;
    revealStartMs = typeof performance !== 'undefined' ? performance.now() : 0;
    revealDurationMs = show ? 1520 : 540;
    revealAnimating = true;
    wakeLoop?.();
  }

  $effect(() => {
    const next = parseHexToNormalizedRgb(color);
    targetRgb = next;
    if (!hasInitColor) {
      currentRgb = [next[0], next[1], next[2]];
      hasInitColor = true;
    }
    if (currentReveal > 0.0005 || revealAnimating) {
      wakeLoop?.();
    }
  });

  $effect(() => {
    startRevealTransition(visible);
  });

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
uniform vec3 uColor;
uniform float uTime;
uniform float uReveal;
uniform float uLight;

out vec4 fragColor;

// Interleaved Gradient Noise for microscopic band-free dithering
float ign(vec2 p) {
  vec3 magic = vec3(0.06711056, 0.00583715, 52.9829189);
  return fract(magic.z * fract(dot(p, magic.xy)));
}

void main() {
  vec2 uv = gl_FragCoord.xy / max(uResolution, vec2(1.0));
  float nx = (uv.x - 0.5) * 2.0;

  float reveal = clamp(uReveal, 0.0, 1.0);
  if (reveal <= 0.0005) {
    fragColor = vec4(0.0);
    return;
  }

  // Smooth horizontal bloom spread during sunrise entrance
  float spread = mix(1.36, 1.0, reveal);
  float absX = clamp(abs(nx) * spread, 0.0, 1.0);

  // Wide gentle flat-topped arch silhouette:
  // Broad plateau in the center curving smoothly down toward left & right bottom edges
  float arch = 1.0 - pow(absX, 2.55);

  // Very subtle organic atmospheric drift
  float drift =
    sin(nx * 1.85 + uTime * 0.34) * 0.010 +
    cos(nx * 3.05 - uTime * 0.23) * 0.0055;

  // Vertical reach scales up smoothly from the bottom edge during entrance
  float riseScale = mix(0.12, 1.0, reveal);
  float domeHeight = (mix(0.17, 0.55, arch) + drift * reveal) * riseScale;

  // Primary smooth dome falloff (zero-slope smoothstep + power shaping -> zero hard edge)
  float dPrimary = clamp(uv.y / max(domeHeight, 0.0001), 0.0, 1.0);
  float tPrimary = 1.0 - dPrimary;
  float sPrimary = tPrimary * tPrimary * (3.0 - 2.0 * tPrimary);
  float coreGlow = pow(sPrimary, 1.85);

  // Secondary ultra-soft wider veil for invisible melting into upper canvas
  float veilHeight = domeHeight * 1.35;
  float dVeil = clamp(uv.y / max(veilHeight, 0.0001), 0.0, 1.0);
  float tVeil = 1.0 - dVeil;
  float sVeil = tVeil * tVeil * (3.0 - 2.0 * tVeil);
  float veilGlow = pow(sVeil, 2.65) * 0.20;

  // Gentle side sculpting so extreme corners stay soft
  float sideSoft = 1.0 - 0.14 * pow(abs(nx), 3.0);

  float rawIntensity = clamp((coreGlow * 0.86 + veilGlow) * sideSoft, 0.0, 1.0);
  float revealAlpha = smoothstep(0.0, 0.52, reveal);

  // Perceived luminance of chosen color (protects against overly harsh pure-white glow in dark mode)
  float luma = dot(uColor, vec3(0.299, 0.587, 0.114));
  vec3 chroma = uColor - vec3(luma);

  float darkPeak = mix(0.77, 0.54, smoothstep(0.65, 1.0, luma));
  float lightPeak = mix(0.47, 0.34, smoothstep(0.72, 1.0, luma));
  float peakAlpha = mix(darkPeak, lightPeak, uLight);
  float alpha = rawIntensity * peakAlpha * revealAlpha;

  // Subtle silk shimmer along the horizon arch
  float shimmer =
    (sin(nx * 1.55 - uTime * 0.22) * 0.5 + cos(nx * 2.65 + uTime * 0.16) * 0.5) * 0.038;

  // Internal tonal richness:
  // Vibrant luminous base near the bottom edge, gradually deepening & melting into the rest of the screen
  float bottomCore = pow(sPrimary, 3.0) * sideSoft;

  vec3 darkCol = uColor
    + chroma * (0.16 * bottomCore + 0.08 * (1.0 - sPrimary))
    + (uColor * 0.16 + vec3(0.035) * luma) * bottomCore;
  darkCol *= mix(0.82, 1.06, sPrimary) * (1.0 + shimmer);

  // Clean airy pastel adaptation for light theme (#f4f4f4)
  vec3 lightBase = mix(uColor, vec3(1.0), 0.18);
  vec3 lightCol = mix(lightBase, mix(uColor, vec3(1.0), 0.36), 1.0 - sPrimary);
  lightCol += chroma * 0.10 * bottomCore;
  lightCol *= (1.0 + shimmer * 0.55);

  vec3 rgb = clamp(mix(darkCol, lightCol, uLight), 0.0, 1.0);

  // Triangular-PDF micro-dither masked strictly to visible glow so empty sky stays 100% pure var(--bg)
  float ditherMask = smoothstep(0.0, 0.015, alpha);
  float n1 = ign(gl_FragCoord.xy);
  float n2 = ign(gl_FragCoord.xy + vec2(37.0, 17.0));
  float triNoise = (n1 + n2 - 1.0) / 255.0;

  alpha = clamp(alpha + triNoise * 1.35 * ditherMask, 0.0, 1.0);
  rgb = clamp(rgb + vec3(triNoise * 1.15 * ditherMask), 0.0, 1.0);

  // Premultiplied alpha output
  fragColor = vec4(rgb * alpha, alpha);
}
`;

  function compileShader(gl: WebGL2RenderingContext, type: number, src: string): WebGLShader | null {
    const shader = gl.createShader(type);
    if (!shader) return null;
    gl.shaderSource(shader, src);
    gl.compileShader(shader);
    if (!gl.getShaderParameter(shader, gl.COMPILE_STATUS)) {
      gl.deleteShader(shader);
      return null;
    }
    return shader;
  }

  onMount(() => {
    if (!canvas) return;

    let gl: WebGL2RenderingContext | null = null;
    let ctx2d: CanvasRenderingContext2D | null = null;
    let program: WebGLProgram | null = null;
    let vbo: WebGLBuffer | null = null;
    let vao: WebGLVertexArrayObject | null = null;
    let uResolution: WebGLUniformLocation | null = null;
    let uColor: WebGLUniformLocation | null = null;
    let uTime: WebGLUniformLocation | null = null;
    let uReveal: WebGLUniformLocation | null = null;
    let uLight: WebGLUniformLocation | null = null;

    function initWebGL(targetCanvas: HTMLCanvasElement): boolean {
      const context = targetCanvas.getContext('webgl2', {
        alpha: true,
        premultipliedAlpha: true,
        antialias: false,
        depth: false,
        stencil: false,
        preserveDrawingBuffer: false,
        powerPreference: 'low-power',
      });
      if (!context) return false;

      const vs = compileShader(context, context.VERTEX_SHADER, VERT_SRC);
      const fs = compileShader(context, context.FRAGMENT_SHADER, FRAG_SRC);
      if (!vs || !fs) {
        if (vs) context.deleteShader(vs);
        if (fs) context.deleteShader(fs);
        return false;
      }

      const prog = context.createProgram();
      if (!prog) {
        context.deleteShader(vs);
        context.deleteShader(fs);
        return false;
      }

      context.attachShader(prog, vs);
      context.attachShader(prog, fs);
      context.linkProgram(prog);
      context.deleteShader(vs);
      context.deleteShader(fs);

      if (!context.getProgramParameter(prog, context.LINK_STATUS)) {
        context.deleteProgram(prog);
        return false;
      }

      const vertexArray = context.createVertexArray();
      const buffer = context.createBuffer();
      context.bindVertexArray(vertexArray);
      context.bindBuffer(context.ARRAY_BUFFER, buffer);

      context.bufferData(
        context.ARRAY_BUFFER,
        new Float32Array([-1, -1, 3, -1, -1, 3]),
        context.STATIC_DRAW,
      );

      const posLoc = context.getAttribLocation(prog, 'aPos');
      context.enableVertexAttribArray(posLoc);
      context.vertexAttribPointer(posLoc, 2, context.FLOAT, false, 0, 0);
      context.bindVertexArray(null);

      gl = context;
      program = prog;
      vbo = buffer;
      vao = vertexArray;
      uResolution = context.getUniformLocation(prog, 'uResolution');
      uColor = context.getUniformLocation(prog, 'uColor');
      uTime = context.getUniformLocation(prog, 'uTime');
      uReveal = context.getUniformLocation(prog, 'uReveal');
      uLight = context.getUniformLocation(prog, 'uLight');
      return true;
    }

    let disposed = false;
    let loopRunning = false;
    let activityPaused = false;
    let pausedAtMs = 0;

    const usingWebGL = initWebGL(canvas);
    if (!usingWebGL) {
      ctx2d = canvas.getContext('2d', { alpha: true });
    }

    let viewW = 1;
    let viewH = 1;
    let dpr = 1;
    let needsDraw = true;
    let isHidden = typeof document !== 'undefined' ? document.hidden : false;
    let lastFrameMs = typeof performance !== 'undefined' ? performance.now() : 0;
    let lastDrawMs = 0;
    let timeSec = Math.random() * 40;
    let rafId = 0;
    let isColorMorphing = false;
    let isLightMorphing = false;

    const readLightTheme = () =>
      typeof document !== 'undefined' && document.documentElement.classList.contains('light-theme') ? 1 : 0;

    let targetLight = readLightTheme();
    let currentLight = targetLight;

    function stopLoopInternal() {
      if (rafId) {
        cancelAnimationFrame(rafId);
        rafId = 0;
      }
      loopRunning = false;
    }

    function wakeLoopInternal() {
      if (loopRunning || activityPaused || isHidden || disposed) return;
      loopRunning = true;
      lastDrawMs = 0;
      lastFrameMs = typeof performance !== 'undefined' ? performance.now() : 0;
      rafId = requestAnimationFrame(render);
    }

    function clearCanvasInternal() {
      if (gl) {
        gl.clearColor(0, 0, 0, 0);
        gl.clear(gl.COLOR_BUFFER_BIT);
      } else if (ctx2d) {
        ctx2d.clearRect(0, 0, viewW, viewH);
      }
    }

    wakeLoop = wakeLoopInternal;
    stopLoop = stopLoopInternal;
    clearCanvas = clearCanvasInternal;

    const mo = new MutationObserver(() => {
      targetLight = readLightTheme();
      needsDraw = true;
      if (currentReveal > 0.0005 || revealAnimating) {
        wakeLoopInternal();
      }
    });
    if (typeof document !== 'undefined') {
      mo.observe(document.documentElement, { attributes: true, attributeFilter: ['class'] });
    }

    function onVisibilityChange() {
      isHidden = document.hidden;
      if (isHidden) {
        stopLoopInternal();
      } else {
        lastFrameMs = typeof performance !== 'undefined' ? performance.now() : 0;
        needsDraw = true;
        if (currentReveal > 0.0005 || revealAnimating) {
          wakeLoopInternal();
        }
      }
    }
    document.addEventListener('visibilitychange', onVisibilityChange);

    const unsubActivity = derived([windowPaused, shellAnimating], ([w, s]) => w || s).subscribe((nextPaused) => {
      if (nextPaused === activityPaused) return;
      activityPaused = nextPaused;
      if (activityPaused) {
        pausedAtMs = typeof performance !== 'undefined' ? performance.now() : 0;
        stopLoopInternal();
      } else {
        if (pausedAtMs > 0 && typeof performance !== 'undefined') {
          const pauseDur = performance.now() - pausedAtMs;
          if (revealAnimating) revealStartMs += pauseDur;
          lastFrameMs = performance.now();
          pausedAtMs = 0;
        }
        needsDraw = true;
        if (currentReveal > 0.0005 || revealAnimating) {
          wakeLoopInternal();
        }
      }
    });

    function drawFallback2D(r: number, g: number, b: number, reveal: number, light: number) {
      if (!ctx2d) return;
      ctx2d.clearRect(0, 0, viewW, viewH);
      if (reveal <= 0.001) return;

      const R = Math.round(r * 255);
      const G = Math.round(g * 255);
      const B = Math.round(b * 255);
      const peakA = (light > 0.5 ? 0.44 : 0.72) * Math.min(1, reveal * 1.4);

      const cx = viewW * 0.5;
      const cy = viewH * (1.06 - 0.06 * reveal);
      const rx = viewW * (0.68 + 0.16 * reveal);
      const ry = viewH * (0.12 + 0.48 * reveal);

      ctx2d.save();
      ctx2d.translate(cx, cy);
      ctx2d.scale(1, ry / Math.max(1, rx));
      const grad = ctx2d.createRadialGradient(0, 0, 0, 0, 0, rx);
      grad.addColorStop(0.0, `rgba(${R}, ${G}, ${B}, ${peakA.toFixed(3)})`);
      grad.addColorStop(0.32, `rgba(${R}, ${G}, ${B}, ${(peakA * 0.68).toFixed(3)})`);
      grad.addColorStop(0.62, `rgba(${R}, ${G}, ${B}, ${(peakA * 0.24).toFixed(3)})`);
      grad.addColorStop(0.84, `rgba(${R}, ${G}, ${B}, ${(peakA * 0.05).toFixed(3)})`);
      grad.addColorStop(1.0, `rgba(${R}, ${G}, ${B}, 0)`);
      ctx2d.fillStyle = grad;
      ctx2d.fillRect(-rx, -rx, rx * 2, rx * 2);
      ctx2d.restore();
    }

    function drawFrame(now: number) {
      if (activityPaused || isHidden || disposed) return;

      const dtSec = Math.min(0.08, Math.max(0.001, (now - lastFrameMs) * 0.001));
      lastFrameMs = now;

      if (revealAnimating) {
        const rawT = Math.max(0, Math.min(1, (now - revealStartMs) / Math.max(1, revealDurationMs)));

        const eased =
          revealTo > revealFrom
            ? 1 - Math.pow(1 - rawT, 3.2)
            : rawT < 0.5
              ? 4 * rawT * rawT * rawT
              : 1 - Math.pow(-2 * rawT + 2, 3) / 2;

        currentReveal = revealFrom + (revealTo - revealFrom) * eased;
        if (rawT >= 1) {
          currentReveal = revealTo;
          revealAnimating = false;
        }
      }

      if (currentReveal <= 0.0005 && !revealAnimating) {
        clearCanvasInternal();
        stopLoopInternal();
        return;
      }

      const colorDist =
        Math.abs(targetRgb[0] - currentRgb[0]) +
        Math.abs(targetRgb[1] - currentRgb[1]) +
        Math.abs(targetRgb[2] - currentRgb[2]);
      isColorMorphing = colorDist > 0.0012;
      if (isColorMorphing) {
        const rate = 1 - Math.pow(0.035, dtSec);
        currentRgb[0] += (targetRgb[0] - currentRgb[0]) * rate;
        currentRgb[1] += (targetRgb[1] - currentRgb[1]) * rate;
        currentRgb[2] += (targetRgb[2] - currentRgb[2]) * rate;
      } else if (colorDist > 0) {
        currentRgb[0] = targetRgb[0];
        currentRgb[1] = targetRgb[1];
        currentRgb[2] = targetRgb[2];
      }

      const lightDist = Math.abs(targetLight - currentLight);
      isLightMorphing = lightDist > 0.002;
      if (isLightMorphing) {
        const rate = 1 - Math.pow(0.025, dtSec);
        currentLight += (targetLight - currentLight) * rate;
      } else if (lightDist > 0) {
        currentLight = targetLight;
      }

      lastDrawMs = now;
      needsDraw = false;

      timeSec += dtSec;

      if (gl && program && vao && canvas) {
        gl.useProgram(program);
        gl.bindVertexArray(vao);
        gl.uniform2f(uResolution, canvas.width, canvas.height);
        gl.uniform3f(uColor, currentRgb[0], currentRgb[1], currentRgb[2]);
        gl.uniform1f(uTime, timeSec);
        gl.uniform1f(uReveal, currentReveal);
        gl.uniform1f(uLight, currentLight);
        gl.clearColor(0, 0, 0, 0);
        gl.clear(gl.COLOR_BUFFER_BIT);
        gl.drawArrays(gl.TRIANGLES, 0, 3);
        gl.bindVertexArray(null);
      } else {
        drawFallback2D(currentRgb[0], currentRgb[1], currentRgb[2], currentReveal, currentLight);
      }
    }

    let resizeTimer: ReturnType<typeof setTimeout> | null = null;
    let hasSizedOnce = false;

    function applyCanvasResolution() {
      if (!canvas) return;
      dpr = Math.min(window.devicePixelRatio || 1, 1.0);
      const rect = canvas.getBoundingClientRect();
      if (rect.width < 2 || rect.height < 2) return;

      viewW = rect.width;
      viewH = rect.height;
      const pw = Math.max(1, Math.round(viewW * dpr));
      const ph = Math.max(1, Math.round(viewH * dpr));
      if (canvas.width !== pw || canvas.height !== ph) {
        canvas.width = pw;
        canvas.height = ph;
      }
      if (gl) {
        gl.viewport(0, 0, canvas.width, canvas.height);
      } else if (ctx2d) {
        ctx2d.setTransform(dpr, 0, 0, dpr, 0, 0);
      }
      hasSizedOnce = true;
      needsDraw = true;
      if (currentReveal > 0.0005 || revealAnimating) {
        drawFrame(typeof performance !== 'undefined' ? performance.now() : 0);
      }
    }

    function onResize() {
      if (!hasSizedOnce) {
        applyCanvasResolution();
        return;
      }
      if (resizeTimer) clearTimeout(resizeTimer);
      resizeTimer = setTimeout(() => {
        resizeTimer = null;
        applyCanvasResolution();
      }, 110);
    }

    applyCanvasResolution();
    const ro = new ResizeObserver(onResize);
    ro.observe(canvas);

    function onContextLost(e: Event) {
      e.preventDefault();
      stopLoopInternal();
      gl = null;
      program = null;
      vbo = null;
      vao = null;
    }

    function onContextRestored() {
      if (!canvas || disposed) return;
      initWebGL(canvas);
      applyCanvasResolution();
      if (currentReveal > 0.0005 || revealAnimating) {
        wakeLoopInternal();
      }
    }

    canvas.addEventListener('webglcontextlost', onContextLost);
    canvas.addEventListener('webglcontextrestored', onContextRestored);

    function render(now: number) {
      if (activityPaused || isHidden || disposed) {
        stopLoopInternal();
        return;
      }
      rafId = requestAnimationFrame(render);

      const activeTransition = revealAnimating || isColorMorphing || isLightMorphing || needsDraw;
      const targetFps = activeTransition ? 60 : 30;
      const frameInterval = 1000 / targetFps;
      const elapsed = now - lastDrawMs;
      if (lastDrawMs !== 0 && elapsed < frameInterval - 0.75) return;
      lastDrawMs = lastDrawMs === 0 ? now : now - (elapsed % frameInterval);

      drawFrame(now);
    }

    if (currentReveal > 0.0005 || revealAnimating) {
      wakeLoopInternal();
    }

    return () => {
      disposed = true;
      wakeLoop = null;
      stopLoop = null;
      clearCanvas = null;
      stopLoopInternal();
      if (resizeTimer) clearTimeout(resizeTimer);
      ro.disconnect();
      mo.disconnect();
      document.removeEventListener('visibilitychange', onVisibilityChange);
      canvas?.removeEventListener('webglcontextlost', onContextLost);
      canvas?.removeEventListener('webglcontextrestored', onContextRestored);
      unsubActivity();
      if (gl) {
        if (vao) gl.deleteVertexArray(vao);
        if (vbo) gl.deleteBuffer(vbo);
        if (program) gl.deleteProgram(program);
        gl.getExtension('WEBGL_lose_context')?.loseContext();
        gl = null;
      }
    };
  });
</script>

<div class="horizon-glow-root" aria-hidden="true">
  <canvas bind:this={canvas} class="horizon-canvas"></canvas>
</div>

<style>
  .horizon-glow-root {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    pointer-events: none;
    overflow: hidden;
  }

  .horizon-canvas {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    display: block;
    pointer-events: none;
  }
</style>
