<script lang="ts">
  import { onMount } from 'svelte';

  interface Props {
    imageUrl: string;
    pixelSize?: number;
    colorLevels?: number;
    shadowNoise?: number;
    contrast?: number;
    saturation?: number;
    exposure?: number;
    gridStrength?: number;
    tintStrength?: number;
    ditherMix?: number;
    onready?: () => void;
  }

  let {
    imageUrl,
    pixelSize = 2.0,
    colorLevels = 12.0,
    shadowNoise = 0.015,
    contrast = 1.16,
    saturation = 0.85,
    exposure = 0.78,
    gridStrength = 0.12,
    tintStrength = 0.0,
    ditherMix = 1.0,
    onready,
  }: Props = $props();

  let canvas = $state<HTMLCanvasElement | null>(null);
  let gl: WebGL2RenderingContext | null = null;
  let program: WebGLProgram | null = null;
  let texture: WebGLTexture | null = null;
  let vao: WebGLVertexArrayObject | null = null;
  let imgAspect = 16 / 9;
  let isTextureLoaded = $state(false);
  let glReady = $state(false);
  let disposed = false;
  let currentLoadToken = 0;
  let renderRafId = 0;

  let locImage: WebGLUniformLocation | null = null;
  let locResolution: WebGLUniformLocation | null = null;
  let locImgAspect: WebGLUniformLocation | null = null;
  let locPixelSize: WebGLUniformLocation | null = null;
  let locColorLevels: WebGLUniformLocation | null = null;
  let locShadowNoise: WebGLUniformLocation | null = null;
  let locContrast: WebGLUniformLocation | null = null;
  let locSaturation: WebGLUniformLocation | null = null;
  let locExposure: WebGLUniformLocation | null = null;
  let locGridStrength: WebGLUniformLocation | null = null;
  let locTintStrength: WebGLUniformLocation | null = null;
  let locDitherMix: WebGLUniformLocation | null = null;

  const VERTEX_SHADER = `#version 300 es
  out vec2 v_uv;
  void main() {
    vec2 vertices[3] = vec2[3](
      vec2(-1.0, -1.0),
      vec2( 3.0, -1.0),
      vec2(-1.0,  3.0)
    );
    gl_Position = vec4(vertices[gl_VertexID], 0.0, 1.0);
    v_uv = vertices[gl_VertexID] * 0.5 + 0.5;
    v_uv.y = 1.0 - v_uv.y;
  }`;

  const FRAGMENT_SHADER = `#version 300 es
  precision highp float;

  in vec2 v_uv;
  out vec4 outColor;

  uniform sampler2D u_image;
  uniform vec2 u_resolution;
  uniform float u_imgAspect;
  uniform float u_pixelSize;
  uniform float u_colorLevels;
  uniform float u_shadowNoise;
  uniform float u_contrast;
  uniform float u_saturation;
  uniform float u_exposure;
  uniform float u_gridStrength;
  uniform float u_tintStrength;
  uniform float u_ditherMix;

  const int bayer8x8[64] = int[64](
     0, 32,  8, 40,  2, 34, 10, 42,
    48, 16, 56, 24, 50, 18, 58, 26,
    12, 44,  4, 36, 14, 46,  6, 38,
    60, 28, 52, 20, 62, 30, 54, 22,
     3, 35, 11, 43,  1, 33,  9, 41,
    51, 19, 59, 27, 49, 17, 57, 25,
    15, 47,  7, 39, 13, 45,  5, 37,
    63, 31, 55, 23, 61, 29, 53, 21
  );

  float getBayer(ivec2 pos) {
    int x = pos.x & 7;
    int y = pos.y & 7;
    return (float(bayer8x8[y * 8 + x]) + 0.5) / 64.0;
  }

  float hash12(vec2 p) {
    vec3 p3 = fract(vec3(p.xyx) * 0.1031);
    p3 += dot(p3, p3.yzx + 33.33);
    return fract((p3.x + p3.y) * p3.z);
  }

  vec2 getCoverUV(vec2 uv, float screenAspect, float imageAspect) {
    vec2 scale = vec2(1.0);
    if (screenAspect > imageAspect) {
      scale.y = imageAspect / screenAspect;
    } else {
      scale.x = screenAspect / imageAspect;
    }
    return (uv - 0.5) * scale + 0.5;
  }

  vec3 sampleSoftBlur(sampler2D tex, vec2 uv, vec2 r) {
    vec3 c = texture(tex, clamp(uv, 0.0, 1.0)).rgb * 0.18;
    vec2 d1 = vec2(r.x, 0.0);
    vec2 d2 = vec2(0.0, r.y);
    vec2 d3 = vec2(r.x * 0.7071, r.y * 0.7071);
    vec2 d4 = vec2(-r.x * 0.7071, r.y * 0.7071);
    vec2 d5 = d1 * 1.8;
    vec2 d6 = d2 * 1.8;

    c += (texture(tex, clamp(uv + d1, 0.0, 1.0)).rgb + texture(tex, clamp(uv - d1, 0.0, 1.0)).rgb) * 0.11;
    c += (texture(tex, clamp(uv + d2, 0.0, 1.0)).rgb + texture(tex, clamp(uv - d2, 0.0, 1.0)).rgb) * 0.11;
    c += (texture(tex, clamp(uv + d3, 0.0, 1.0)).rgb + texture(tex, clamp(uv - d3, 0.0, 1.0)).rgb) * 0.065;
    c += (texture(tex, clamp(uv + d4, 0.0, 1.0)).rgb + texture(tex, clamp(uv - d4, 0.0, 1.0)).rgb) * 0.065;
    c += (texture(tex, clamp(uv + d5, 0.0, 1.0)).rgb + texture(tex, clamp(uv - d5, 0.0, 1.0)).rgb) * 0.03;
    c += (texture(tex, clamp(uv + d6, 0.0, 1.0)).rgb + texture(tex, clamp(uv - d6, 0.0, 1.0)).rgb) * 0.03;
    return c;
  }

  void main() {
    float safePixel = max(u_pixelSize, 1.0);
    vec2 cellCoord = floor(gl_FragCoord.xy / safePixel);
    vec2 localCoord = mod(gl_FragCoord.xy, safePixel);

    vec2 snappedScreenUV = (cellCoord * safePixel + safePixel * 0.5) / u_resolution;
    snappedScreenUV.y = 1.0 - snappedScreenUV.y;

    float screenAspect = u_resolution.x / max(u_resolution.y, 1.0);
    vec2 sampleUV = clamp(getCoverUV(snappedScreenUV, screenAspect, u_imgAspect), 0.001, 0.999);

    float boundaryY = mix(1.02, 0.65, smoothstep(0.0, 1.0, snappedScreenUV.x));
    float distBelow = snappedScreenUV.y - boundaryY;
    float fade = smoothstep(-0.14, 0.22, distBelow);

    vec3 rawSample = texture(u_image, sampleUV).rgb;
    if (fade > 0.002) {
      float blurRadius = fade * 0.007;
      vec2 r = vec2(blurRadius, blurRadius * (screenAspect / max(u_imgAspect, 0.01)));
      vec3 blurredSample = sampleSoftBlur(u_image, sampleUV, r);
      rawSample = mix(rawSample, blurredSample, fade);
    }
    vec3 color = rawSample;

    float luma = dot(color, vec3(0.2126, 0.7152, 0.0722));
    color = mix(vec3(luma), color, u_saturation);
    color = pow(max(color, vec3(0.0)), vec3(u_contrast)) * u_exposure;

    if (u_tintStrength > 0.001) {
      float gradedLuma = pow(max(luma, 0.0), u_contrast) * u_exposure;
      vec3 zephiumTint = mix(
        mix(vec3(0.043, 0.082, 0.157), vec3(0.337, 0.427, 0.569), smoothstep(0.0, 0.55, gradedLuma)),
        vec3(0.863, 0.902, 0.961),
        smoothstep(0.45, 1.0, gradedLuma)
      );
      color = mix(color, zephiumTint, u_tintStrength);
    }

    vec2 vigCenter = (snappedScreenUV - 0.5) * vec2(mix(1.0, screenAspect, 0.45), 1.0);
    float vigDist = length(vigCenter);
    float vigCurve = smoothstep(0.78, 0.20, vigDist);
    float vig = mix(0.35, 1.0, vigCurve);
    color *= vig;

    float threshold = getBayer(ivec2(cellCoord));
    float steps = max(u_colorLevels - 1.0, 1.0);
    vec3 scaled = clamp(color, 0.0, 1.0) * steps;
    vec3 baseLevel = floor(scaled);
    vec3 fraction = scaled - baseLevel;
    vec3 dithered = (baseLevel + step(threshold, fraction)) / steps;
    vec3 mixedTone = mix(clamp(color, 0.0, 1.0), dithered, clamp(u_ditherMix, 0.0, 1.0));

    float ditheredLuma = dot(mixedTone, vec3(0.2126, 0.7152, 0.0722));
    float shadowMask = 1.0 - smoothstep(0.0, 0.28, ditheredLuma);
    float n = (hash12(cellCoord) - 0.5) * u_shadowNoise * shadowMask;
    vec3 finalColor = clamp(mixedTone + n, 0.0, 1.0);

    vec2 cellEdge = min(localCoord, vec2(safePixel) - localCoord);
    float edgeDist = min(cellEdge.x, cellEdge.y);
    float edgeThreshold = mix(0.35, 0.85, clamp((safePixel - 2.0) / 4.0, 0.0, 1.0));
    float edgeFactor = smoothstep(0.0, edgeThreshold, edgeDist);
    float mask = mix(1.0 - u_gridStrength, 1.0, edgeFactor);

    outColor = vec4(finalColor * mask, 1.0);
  }`;

  function compileShader(ctx: WebGL2RenderingContext, type: number, source: string) {
    const shader = ctx.createShader(type)!;
    ctx.shaderSource(shader, source);
    ctx.compileShader(shader);
    if (!ctx.getShaderParameter(shader, ctx.COMPILE_STATUS)) {
      console.error('Shader compile error:', ctx.getShaderInfoLog(shader));
      ctx.deleteShader(shader);
      return null;
    }
    return shader;
  }

  function scheduleRender() {
    if (renderRafId || disposed) return;
    renderRafId = requestAnimationFrame(() => {
      renderRafId = 0;
      render();
    });
  }

  function render() {
    if (!gl || !program || !texture || !isTextureLoaded || !canvas || disposed) return;

    const dpr = Math.min(typeof window !== 'undefined' ? window.devicePixelRatio || 1 : 1, 1.5);
    const width = Math.floor(canvas.clientWidth * dpr);
    const height = Math.floor(canvas.clientHeight * dpr);

    if (width <= 0 || height <= 0) return;

    if (Math.abs(canvas.width - width) >= 2 || Math.abs(canvas.height - height) >= 2) {
      canvas.width = width;
      canvas.height = height;
    }

    gl.viewport(0, 0, canvas.width, canvas.height);
    gl.clearColor(0, 0, 0, 0);
    gl.clear(gl.COLOR_BUFFER_BIT);
    gl.useProgram(program);

    gl.activeTexture(gl.TEXTURE0);
    gl.bindTexture(gl.TEXTURE_2D, texture);
    if (locImage) gl.uniform1i(locImage, 0);

    if (locResolution) gl.uniform2f(locResolution, canvas.width, canvas.height);
    if (locImgAspect) gl.uniform1f(locImgAspect, imgAspect);
    if (locPixelSize) gl.uniform1f(locPixelSize, pixelSize);
    if (locColorLevels) gl.uniform1f(locColorLevels, colorLevels);
    if (locShadowNoise) gl.uniform1f(locShadowNoise, shadowNoise);
    if (locContrast) gl.uniform1f(locContrast, contrast);
    if (locSaturation) gl.uniform1f(locSaturation, saturation);
    if (locExposure) gl.uniform1f(locExposure, exposure);
    if (locGridStrength) gl.uniform1f(locGridStrength, gridStrength);
    if (locTintStrength) gl.uniform1f(locTintStrength, tintStrength);
    if (locDitherMix) gl.uniform1f(locDitherMix, ditherMix);

    gl.drawArrays(gl.TRIANGLES, 0, 3);
  }

  function loadTexture(url: string) {
    if (!gl) return;
    const token = ++currentLoadToken;
    const img = new Image();
    img.crossOrigin = 'anonymous';
    img.onload = () => {
      if (!gl || !program || token !== currentLoadToken || disposed) return;
      imgAspect = (img.naturalWidth || img.width) / Math.max(img.naturalHeight || img.height, 1);

      if (!texture) texture = gl.createTexture();
      gl.bindTexture(gl.TEXTURE_2D, texture);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.LINEAR);
      gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, img);

      isTextureLoaded = true;
      render();
      onready?.();
    };
    img.src = url;
  }

  onMount(() => {
    if (!canvas) return;
    gl = canvas.getContext('webgl2', {
      alpha: true,
      antialias: false,
      depth: false,
      stencil: false,
      preserveDrawingBuffer: false,
      powerPreference: 'low-power',
    });
    if (!gl) {
      console.error('WebGL2 is not supported');
      return;
    }

    const vs = compileShader(gl, gl.VERTEX_SHADER, VERTEX_SHADER);
    const fs = compileShader(gl, gl.FRAGMENT_SHADER, FRAGMENT_SHADER);
    if (!vs || !fs) return;

    program = gl.createProgram()!;
    gl.attachShader(program, vs);
    gl.attachShader(program, fs);
    gl.linkProgram(program);
    gl.deleteShader(vs);
    gl.deleteShader(fs);

    vao = gl.createVertexArray();
    gl.bindVertexArray(vao);

    locImage = gl.getUniformLocation(program, 'u_image');
    locResolution = gl.getUniformLocation(program, 'u_resolution');
    locImgAspect = gl.getUniformLocation(program, 'u_imgAspect');
    locPixelSize = gl.getUniformLocation(program, 'u_pixelSize');
    locColorLevels = gl.getUniformLocation(program, 'u_colorLevels');
    locShadowNoise = gl.getUniformLocation(program, 'u_shadowNoise');
    locContrast = gl.getUniformLocation(program, 'u_contrast');
    locSaturation = gl.getUniformLocation(program, 'u_saturation');
    locExposure = gl.getUniformLocation(program, 'u_exposure');
    locGridStrength = gl.getUniformLocation(program, 'u_gridStrength');
    locTintStrength = gl.getUniformLocation(program, 'u_tintStrength');
    locDitherMix = gl.getUniformLocation(program, 'u_ditherMix');

    glReady = true;

    const ro = new ResizeObserver(() => {
      scheduleRender();
    });
    ro.observe(canvas);

    return () => {
      disposed = true;
      if (renderRafId) {
        cancelAnimationFrame(renderRafId);
        renderRafId = 0;
      }
      ro.disconnect();
      if (gl) {
        if (vao) gl.deleteVertexArray(vao);
        if (texture) gl.deleteTexture(texture);
        if (program) gl.deleteProgram(program);
        gl.getExtension('WEBGL_lose_context')?.loseContext();
        gl = null;
      }
    };
  });

  $effect(() => {
    if (imageUrl && glReady) {
      loadTexture(imageUrl);
    }
  });

  $effect(() => {
    void [pixelSize, colorLevels, shadowNoise, contrast, saturation, exposure, gridStrength, tintStrength, ditherMix];
    if (isTextureLoaded) {
      scheduleRender();
    }
  });
</script>

<canvas bind:this={canvas} class="smills-dither-canvas"></canvas>

<style>
  .smills-dither-canvas {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    z-index: 0;
    pointer-events: none;
    display: block;
    background: transparent;
  }
</style>