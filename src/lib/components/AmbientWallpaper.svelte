<script lang="ts">
  import { onMount } from 'svelte';
  import { derived } from 'svelte/store';
  import { windowPaused, shellAnimating } from '../stores/config';

  export type AmbientMode = 'rays' | 'mesh' | 'topo' | 'silk' | 'dust';

  interface Props {

    mode: AmbientMode;

    color?: string;

    visible?: boolean;
  }

  let {
    mode,
    color = '#6366F1',
    visible = true,
  }: Props = $props();

  let canvas = $state<HTMLCanvasElement | null>(null);

  function parseHexToNormalizedRgb(hex: string): [number, number, number] {
    let c = (hex || '#6366F1').replace('#', '').trim();
    if (c.length === 3) {
      c = c.split('').map(x => x + x).join('');
    }
    if (c.length !== 6) return [99 / 255, 102 / 255, 241 / 255];
    const num = parseInt(c, 16);
    if (Number.isNaN(num)) return [99 / 255, 102 / 255, 241 / 255];
    return [
      ((num >> 16) & 255) / 255,
      ((num >> 8) & 255) / 255,
      (num & 255) / 255,
    ];
  }

  let targetRgb: [number, number, number] = [99 / 255, 102 / 255, 241 / 255];
  let currentRgb: [number, number, number] = [99 / 255, 102 / 255, 241 / 255];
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
    revealDurationMs = show ? 1500 : 540;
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

  const COMMON_GLSL = `#version 300 es
precision highp float;

uniform vec2 uResolution;
uniform vec3 uColor;
uniform float uTime;
uniform float uReveal;
uniform float uLight;

out vec4 fragColor;

float ign(vec2 p) {
  vec3 magic = vec3(0.06711056, 0.00583715, 52.9829189);
  return fract(magic.z * fract(dot(p, magic.xy)));
}

// Rodrigues hue rotation around neutral gray axis — preserves pure white/gray cleanly
vec3 shiftHue(vec3 col, float angleRad) {
  const vec3 k = vec3(0.57735027);
  float c = cos(angleRad);
  float s = sin(angleRad);
  return clamp(col * c + cross(k, col) * s + k * dot(k, col) * (1.0 - c), 0.0, 1.0);
}

vec4 finalizeOutput(vec3 rgb, float alpha) {
  float a = clamp(alpha, 0.0, 1.0);
  vec3 c = clamp(rgb, 0.0, 1.0);

  // Triangular-PDF micro-dither strictly inside visible alpha -> zero 8-bit banding, 100% pure sky
  float ditherMask = smoothstep(0.0, 0.015, a);
  float n1 = ign(gl_FragCoord.xy);
  float n2 = ign(gl_FragCoord.xy + vec2(37.0, 17.0));
  float triNoise = (n1 + n2 - 1.0) / 255.0;

  a = clamp(a + triNoise * 1.35 * ditherMask, 0.0, 1.0);
  c = clamp(c + vec3(triNoise * 1.15 * ditherMask), 0.0, 1.0);
  return vec4(c * a, a);
}
`;

  const FRAG_RAYS = `${COMMON_GLSL}
void main() {
  vec2 uv = gl_FragCoord.xy / max(uResolution, vec2(1.0));
  float reveal = clamp(uReveal, 0.0, 1.0);
  if (reveal <= 0.0005) {
    fragColor = vec4(0.0);
    return;
  }

  float aspect = uResolution.x / max(uResolution.y, 1.0);
  float topDist = 1.0 - uv.y;

  // Light canopy origin slightly above top edge, gently drifting
  vec2 origin = vec2(0.50 + sin(uTime * 0.14) * 0.06, 1.26);
  vec2 delta = uv - origin;
  delta.x *= aspect * 0.82;

  float angle = atan(delta.x, max(0.001, -delta.y));

  // Layered soft volumetric beam harmonics
  float b1 = pow(0.5 + 0.5 * sin(angle * 5.2 + uTime * 0.24), 3.0);
  float b2 = pow(0.5 + 0.5 * sin(angle * 8.6 - uTime * 0.18 + 1.35), 4.0);
  float b3 = pow(0.5 + 0.5 * sin(angle * 3.1 + uTime * 0.12 - 0.75), 2.1);
  float beamField = b1 * 0.46 + b2 * 0.30 + b3 * 0.36;

  // Wide optical cone envelope from top
  float coneSpread = mix(2.7, 1.75, reveal);
  float cone = exp(-angle * angle * coneSpread);

  // Smooth downward sweep during entrance
  float reach = mix(0.16, 0.90, reveal);
  float vt = clamp(1.0 - topDist / max(reach, 0.001), 0.0, 1.0);
  float vs = vt * vt * (3.0 - 2.0 * vt);
  float vFade = pow(vs, 1.65);

  // Subtle ambient crown glow right at the upper source
  float crown = pow(clamp(1.0 - topDist / max(reach * 0.58, 0.001), 0.0, 1.0), 2.5) * 0.34 * cone;
  float rawIntensity = clamp((beamField * cone * 0.88 + crown) * vFade, 0.0, 1.0);

  float luma = dot(uColor, vec3(0.299, 0.587, 0.114));
  vec3 chroma = uColor - vec3(luma);

  float darkPeak = mix(0.64, 0.42, smoothstep(0.65, 1.0, luma));
  float lightPeak = mix(0.40, 0.26, smoothstep(0.70, 1.0, luma));
  float alpha = rawIntensity * mix(darkPeak, lightPeak, uLight) * smoothstep(0.0, 0.50, reveal);

  float topCore = pow(vs, 2.8) * cone;
  vec3 darkCol = uColor
    + chroma * (0.14 * topCore + 0.06 * (1.0 - vs))
    + (uColor * 0.20 + vec3(0.04) * luma) * topCore;
  darkCol *= mix(0.82, 1.06, vs);

  vec3 lightCol = mix(mix(uColor, vec3(1.0), 0.20), mix(uColor, vec3(1.0), 0.38), 1.0 - vs);
  lightCol += chroma * 0.08 * topCore;

  fragColor = finalizeOutput(mix(darkCol, lightCol, uLight), alpha);
}
`;

  const FRAG_MESH = `${COMMON_GLSL}
void main() {
  vec2 uv = gl_FragCoord.xy / max(uResolution, vec2(1.0));
  float reveal = clamp(uReveal, 0.0, 1.0);
  if (reveal <= 0.0005) {
    fragColor = vec4(0.0);
    return;
  }

  float aspect = uResolution.x / max(uResolution.y, 1.0);
  float t = uTime;

  // Liquid-silk coordinate warp
  vec2 warp = vec2(
    sin(uv.y * 2.7 + t * 0.22) * 0.055 + cos(uv.x * 2.1 - t * 0.16) * 0.030,
    cos(uv.x * 2.5 - t * 0.19) * 0.055 + sin(uv.y * 2.2 + t * 0.15) * 0.030
  );
  vec2 p = uv + warp;

  // Harmonious analogous trio derived from user's chosen color
  vec3 col1 = uColor;
  vec3 col2 = shiftHue(uColor, 0.46);
  vec3 col3 = shiftHue(uColor, -0.42);

  // 3 slowly gliding aurora blobs blooming outward on entrance
  vec2 c1 = vec2(0.20 + sin(t * 0.18) * 0.14, 0.78 + cos(t * 0.15) * 0.12);
  vec2 c2 = vec2(0.82 + cos(t * 0.16) * 0.13, 0.22 + sin(t * 0.20) * 0.13);
  vec2 c3 = vec2(0.74 + sin(t * 0.13 + 2.1) * 0.16, 0.80 + cos(t * 0.17 + 1.1) * 0.14);

  float radScale = mix(0.42, 1.0, reveal);
  vec2 sc = vec2(aspect * 0.72, 1.0);

  float d1 = length((p - c1) * sc) / (0.86 * radScale);
  float d2 = length((p - c2) * sc) / (0.82 * radScale);
  float d3 = length((p - c3) * sc) / (0.76 * radScale);

  float w1 = pow(clamp(1.0 - d1, 0.0, 1.0), 2.35);
  float w2 = pow(clamp(1.0 - d2, 0.0, 1.0), 2.35);
  float w3 = pow(clamp(1.0 - d3, 0.0, 1.0), 2.45);

  float wSum = w1 + w2 + w3;
  vec3 blendedCol = (col1 * w1 + col2 * w2 + col3 * w3) / max(wSum, 0.0001);

  // Keep chat reading center gently calmer while outer frame & glass sidebar glow richly
  float centerDist = length((uv - vec2(0.54, 0.50)) * vec2(1.05, 1.25));
  float centerRelief = mix(0.68, 1.0, smoothstep(0.08, 0.62, centerDist));

  float rawIntensity = clamp(1.0 - exp(-wSum * 1.45), 0.0, 1.0) * centerRelief;

  float luma = dot(blendedCol, vec3(0.299, 0.587, 0.114));
  float darkPeak = mix(0.52, 0.34, smoothstep(0.65, 1.0, luma));
  float lightPeak = mix(0.36, 0.24, smoothstep(0.70, 1.0, luma));
  float alpha = rawIntensity * mix(darkPeak, lightPeak, uLight) * smoothstep(0.0, 0.58, reveal);

  vec3 darkCol = blendedCol * mix(0.88, 1.08, rawIntensity);
  vec3 lightCol = mix(blendedCol, vec3(1.0), 0.24);

  fragColor = finalizeOutput(mix(darkCol, lightCol, uLight), alpha);
}
`;

  const FRAG_TOPO = `${COMMON_GLSL}
// Ashima 2D Simplex Noise (fast, smooth, artifact-free)
vec3 mod289(vec3 x) { return x - floor(x * (1.0 / 289.0)) * 289.0; }
vec2 mod289(vec2 x) { return x - floor(x * (1.0 / 289.0)) * 289.0; }
vec3 permute(vec3 x) { return mod289(((x * 34.0) + 1.0) * x); }

float snoise(vec2 v) {
  const vec4 C = vec4(
    0.211324865405187,
    0.366025403784439,
   -0.577350269189626,
    0.024390243902439
  );
  vec2 i = floor(v + dot(v, C.yy));
  vec2 x0 = v - i + dot(i, C.xx);
  vec2 i1 = (x0.x > x0.y) ? vec2(1.0, 0.0) : vec2(0.0, 1.0);
  vec4 x12 = x0.xyxy + C.xxzz;
  x12.xy -= i1;
  i = mod289(i);
  vec3 p = permute(permute(i.y + vec3(0.0, i1.y, 1.0)) + i.x + vec3(0.0, i1.x, 1.0));
  vec3 m = max(0.5 - vec3(dot(x0, x0), dot(x12.xy, x12.xy), dot(x12.zw, x12.zw)), 0.0);
  m = m * m;
  m = m * m;
  vec3 x = 2.0 * fract(p * C.www) - 1.0;
  vec3 h = abs(x) - 0.5;
  vec3 ox = floor(x + 0.5);
  vec3 a0 = x - ox;
  m *= 1.79284291400159 - 0.85373472095314 * (a0 * a0 + h * h);
  vec3 g;
  g.x = a0.x * x0.x + h.x * x0.y;
  g.yz = a0.yz * x12.xz + h.yz * x12.yw;
  return 130.0 * dot(m, g);
}

void main() {
  vec2 uv = gl_FragCoord.xy / max(uResolution, vec2(1.0));
  float reveal = clamp(uReveal, 0.0, 1.0);
  if (reveal <= 0.0005) {
    fragColor = vec4(0.0);
    return;
  }

  float minDim = max(min(uResolution.x, uResolution.y), 1.0);
  vec2 p = (gl_FragCoord.xy - 0.5 * uResolution) / minDim;

  // Gently drifting 2-octave elevation field
  vec2 q = p * 1.42;
  float n =
    snoise(q + vec2(uTime * 0.036, -uTime * 0.025)) * 0.68 +
    snoise(q * 2.05 - vec2(uTime * 0.028, uTime * 0.032) + vec2(3.7, -1.9)) * 0.32;

  // Screen-space anti-aliased topographic hairlines + index contours (every 4th line)
  float levels = 11.5;
  float v = n * levels;
  float distLine = abs(fract(v - 0.5) - 0.5) / max(fwidth(v), 0.0001);
  float fineLine = 1.0 - smoothstep(0.55, 1.45, distLine);

  float vMajor = n * (levels * 0.25);
  float distMajor = abs(fract(vMajor - 0.5) - 0.5) / max(fwidth(vMajor), 0.0001);
  float majorLine = 1.0 - smoothstep(0.65, 1.75, distMajor);

  float stroke = clamp(fineLine * 0.58 + majorLine * 0.55, 0.0, 1.0);
  float elevationMist = smoothstep(-0.15, 0.95, n) * 0.065;

  // Radial reveal scan expanding outward from center
  float rCenter = length(uv - vec2(0.5, 0.5));
  float scanEdge = reveal * 1.18;
  float revealMask = (1.0 - smoothstep(scanEdge - 0.36, scanEdge, rCenter)) * smoothstep(0.0, 0.35, reveal);

  // Soft outer fade + gentle reading-center calm
  float outerFade = smoothstep(0.0, 0.14, uv.x) * smoothstep(1.0, 0.86, uv.x)
                  * smoothstep(0.0, 0.14, uv.y) * smoothstep(1.0, 0.86, uv.y);
  float centerCalm = mix(0.46, 1.0, smoothstep(0.10, 0.62, length((uv - vec2(0.54, 0.48)) * vec2(1.1, 1.3))));

  float luma = dot(uColor, vec3(0.299, 0.587, 0.114));
  float darkPeak = mix(0.44, 0.30, smoothstep(0.72, 1.0, luma));
  float lightPeak = mix(0.36, 0.26, smoothstep(0.72, 1.0, luma));

  float alpha = (stroke * mix(darkPeak, lightPeak, uLight) + elevationMist) * centerCalm * mix(0.38, 1.0, outerFade) * revealMask;

  vec3 darkCol = mix(uColor * 0.92, min(vec3(1.0), uColor * 1.18 + vec3(0.05)), majorLine);
  vec3 lightCol = mix(uColor * 0.78, uColor * 0.62, majorLine);

  fragColor = finalizeOutput(mix(darkCol, lightCol, uLight), alpha);
}
`;

  const FRAG_SILK = `${COMMON_GLSL}
float silkRibbon(vec2 uv, float baseY, float amp, float freq, float speed, float phase, float width, float t) {
  float wave =
    sin(uv.x * freq + t * speed + phase) * amp +
    sin(uv.x * (freq * 1.82) - t * (speed * 0.68) + phase * 1.7) * (amp * 0.42) +
    cos(uv.x * (freq * 0.64) + t * (speed * 0.44) - phase) * (amp * 0.34);
  float dist = abs(uv.y - (baseY + wave));
  float body = exp(-pow(dist / max(width, 0.001), 1.7));
  float ridge = exp(-pow(dist / max(width * 0.23, 0.001), 1.55)) * 0.52;
  return body * 0.70 + ridge;
}

void main() {
  vec2 uv = gl_FragCoord.xy / max(uResolution, vec2(1.0));
  float reveal = clamp(uReveal, 0.0, 1.0);
  if (reveal <= 0.0005) {
    fragColor = vec4(0.0);
    return;
  }

  float t = uTime;
  float ampScale = mix(0.22, 1.0, reveal);
  float widthScale = mix(0.55, 1.0, reveal);

  vec3 col1 = uColor;
  vec3 col2 = shiftHue(uColor, 0.34);
  vec3 col3 = shiftHue(uColor, -0.32);

  float r1 = silkRibbon(uv, 0.36 + (uv.x - 0.5) * 0.16, 0.075 * ampScale, 3.1, 0.34, 0.0, 0.115 * widthScale, t);
  float r2 = silkRibbon(uv, 0.47 - (uv.x - 0.5) * 0.14, 0.068 * ampScale, 3.8, -0.28, 2.1, 0.105 * widthScale, t);
  float r3 = silkRibbon(uv, 0.56 + (uv.x - 0.5) * 0.09, 0.060 * ampScale, 2.6, 0.24, 4.3, 0.095 * widthScale, t);

  float sum = r1 + r2 + r3;
  vec3 silkCol = (col1 * r1 + col2 * r2 + col3 * r3) / max(sum, 0.0001);

  // Horizontal unfurl from center outward during entrance
  float absX = abs(uv.x * 2.0 - 1.0);
  float unfurl = (1.0 - smoothstep(reveal * 1.38 - 0.38, reveal * 1.38, absX)) * smoothstep(0.0, 0.45, reveal);
  float sideFeather = mix(0.42, 1.0, smoothstep(0.0, 0.20, uv.x) * smoothstep(1.0, 0.80, uv.x));

  float rawIntensity = clamp(1.0 - exp(-sum * 0.85), 0.0, 1.0) * sideFeather;

  float luma = dot(silkCol, vec3(0.299, 0.587, 0.114));
  float darkPeak = mix(0.48, 0.33, smoothstep(0.65, 1.0, luma));
  float lightPeak = mix(0.34, 0.24, smoothstep(0.70, 1.0, luma));
  float alpha = rawIntensity * mix(darkPeak, lightPeak, uLight) * unfurl;

  // Bright silky caustic highlight on overlapping crests
  float highlight = smoothstep(0.75, 1.85, sum) * 0.18;
  vec3 darkCol = silkCol + vec3(highlight) * (0.45 + 0.55 * luma);
  vec3 lightCol = mix(silkCol, vec3(1.0), 0.20);

  fragColor = finalizeOutput(mix(darkCol, lightCol, uLight), alpha);
}
`;

  const FRAG_DUST = `${COMMON_GLSL}
// Sin-free deterministic hash (identical across NVIDIA / AMD / Intel / Apple)
vec3 hash32(vec2 p) {
  vec3 p3 = fract(vec3(p.xyx) * vec3(0.1031, 0.1030, 0.0973));
  p3 += dot(p3, p3.yxz + 33.33);
  return fract((p3.xxy + p3.yzz) * p3.zyx);
}

vec2 dustLayer(
  vec2 uv,
  float aspect,
  float scale,
  vec2 driftDir,
  float threshold,
  float baseRad,
  float seed,
  float t,
  float reveal
) {
  vec2 p = vec2(uv.x * aspect, uv.y) * scale;
  p -= driftDir * t + vec2(0.0, (1.0 - reveal) * 0.35);

  vec2 cell = floor(p);
  vec2 local = fract(p) - 0.5;

  vec3 h1 = hash32(cell + vec2(seed * 19.7, seed * 7.3));
  if (h1.z < threshold) return vec2(0.0);

  vec3 h2 = hash32(cell * 1.37 + vec2(seed * 31.1, seed * 13.9));

  // Organic slow meandering wander per dust mote (always stays well inside cell bounds)
  vec2 baseOff = (h1.xy - 0.5) * 0.44;
  vec2 wander = vec2(
    sin(t * (0.16 + h2.y * 0.22) + h1.x * 6.28318),
    cos(t * (0.14 + h2.z * 0.20) + h1.y * 6.28318)
  ) * 0.11;
  vec2 pos = baseOff + wander;

  float d = length(local - pos);

  // Subtle natural size variety (mostly tiny specks, some slightly larger)
  float rad = baseRad * mix(0.62, 1.38, h2.x);
  float speck = smoothstep(rad, rad * 0.22, d);

  // Gentle slow light-catch tumble like real dust in calm air
  float tumble = 0.42 + 0.58 * (0.5 + 0.5 * sin(t * (0.32 + h2.y * 0.52) + h1.z * 6.28318));
  float alpha = speck * mix(0.38, 1.0, h2.z) * tumble;
  return vec2(alpha, h2.x);
}

void main() {
  vec2 uv = gl_FragCoord.xy / max(uResolution, vec2(1.0));
  float reveal = clamp(uReveal, 0.0, 1.0);
  if (reveal <= 0.0005) {
    fragColor = vec4(0.0);
    return;
  }

  float aspect = uResolution.x / max(uResolution.y, 1.0);
  float t = uTime;

  // 4 sparse layers of real tiny floating dust (mostly small, a few slightly bigger), NO extra mist/glow
  vec2 d1 = dustLayer(uv, aspect, 26.0, vec2( 0.018,  0.032), 0.72, 0.024, 1.1, t, reveal);
  vec2 d2 = dustLayer(uv, aspect, 18.5, vec2(-0.022,  0.044), 0.74, 0.028, 2.9, t, reveal);
  vec2 d3 = dustLayer(uv, aspect, 13.0, vec2( 0.026,  0.054), 0.80, 0.033, 5.4, t, reveal);
  vec2 d4 = dustLayer(uv, aspect,  9.2, vec2(-0.016,  0.064), 0.88, 0.042, 8.7, t, reveal);

  float a1 = d1.x * 0.62;
  float a2 = d2.x * 0.78;
  float a3 = d3.x * 0.88;
  float a4 = d4.x * 0.68;

  float totalAlpha = clamp(a1 + a2 + a3 + a4, 0.0, 1.0);
  if (totalAlpha <= 0.001) {
    fragColor = vec4(0.0);
    return;
  }

  // Subtle brightness nuance per grain (strictly within the user's chosen color)
  float shadeVar = (d1.y * a1 + d2.y * a2 + d3.y * a3 + d4.y * a4) / max(a1 + a2 + a3 + a4, 0.0001);

  // Soft outer edge fade so dust gently disappears near window borders
  float vigX = smoothstep(0.0, 0.08, uv.x) * smoothstep(1.0, 0.92, uv.x);
  float vigY = smoothstep(0.0, 0.08, uv.y) * smoothstep(1.0, 0.92, uv.y);
  float vig = mix(0.25, 1.0, vigX * vigY);

  float alpha = totalAlpha * mix(0.86, 0.66, uLight) * vig * smoothstep(0.0, 0.65, reveal);

  vec3 darkCol = mix(uColor * 0.82, min(vec3(1.0), uColor * 1.16 + vec3(0.05)), shadeVar);
  vec3 lightCol = mix(uColor * 0.72, uColor * 0.92, shadeVar);

  fragColor = finalizeOutput(mix(darkCol, lightCol, uLight), alpha);
}
`;

  function getFragmentSource(m: AmbientMode): string {
    switch (m) {
      case 'rays':
        return FRAG_RAYS;
      case 'mesh':
        return FRAG_MESH;
      case 'topo':
        return FRAG_TOPO;
      case 'silk':
        return FRAG_SILK;
      case 'dust':
        return FRAG_DUST;
    }
  }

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
    const activeMode = mode;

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
      const fs = compileShader(context, context.FRAGMENT_SHADER, getFragmentSource(activeMode));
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
    let timeSec = Math.random() * 50;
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
      const peakA = (light > 0.5 ? 0.30 : 0.45) * reveal;

      const cx = viewW * 0.5;
      const cy = activeMode === 'rays' ? 0 : viewH * 0.45;
      const rad = Math.max(viewW, viewH) * 0.72;
      const grad = ctx2d.createRadialGradient(cx, cy, 0, cx, cy, rad);
      grad.addColorStop(0, `rgba(${R}, ${G}, ${B}, ${peakA.toFixed(3)})`);
      grad.addColorStop(0.55, `rgba(${R}, ${G}, ${B}, ${(peakA * 0.25).toFixed(3)})`);
      grad.addColorStop(1, `rgba(${R}, ${G}, ${B}, 0)`);
      ctx2d.fillStyle = grad;
      ctx2d.fillRect(0, 0, viewW, viewH);
    }

    function drawFrame(now: number) {
      if (activityPaused || isHidden || disposed) return;

      const dtSec = Math.min(0.08, Math.max(0.001, (now - lastFrameMs) * 0.001));
      lastFrameMs = now;

      if (revealAnimating) {
        const rawT = Math.max(0, Math.min(1, (now - revealStartMs) / Math.max(1, revealDurationMs)));
        const eased =
          revealTo > revealFrom
            ? 1 - Math.pow(1 - rawT, 3.1)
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
      const isSoft = activeMode === 'rays' || activeMode === 'mesh' || activeMode === 'silk';
      const maxDpr = isSoft ? (viewW > 1600 ? 0.85 : 1.0) : 1.25;
      dpr = Math.min(window.devicePixelRatio || 1, maxDpr);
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

<div class="ambient-wallpaper-root" aria-hidden="true">
  <canvas bind:this={canvas} class="ambient-canvas"></canvas>
</div>

<style>
  .ambient-wallpaper-root {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    pointer-events: none;
    overflow: hidden;
  }

  .ambient-canvas {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    display: block;
    pointer-events: none;
  }
</style>