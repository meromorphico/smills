<script lang="ts">
  import { onMount, onDestroy } from 'svelte';

  let {
    visible = false,
    exiting = false,
  }: {
    visible?: boolean;
    exiting?: boolean;
  } = $props();

  let canvas = $state<HTMLCanvasElement | null>(null);
  let raf: number | null = null;
  let t0: number | null = null;
  let w = 0;
  let h = 0;
  let dpr = 1;
  let ctx: CanvasRenderingContext2D | null = null;

  const N = 1260;
  const GLYPHS = [
    '.', ':', '-', '=', '+', '*', '#', '%', '@', '0', '1',
    'x', 'y', 'z', 'k', 'q', 'v', 'fn', 'np', '0x', '::',
    '->', '[]', '()', '==', '**', 'pi', 'dz', 'dx', 'df',
    'sin', 'cos', 'exp', 'log', 'sum', 'def', 'for', 'dim',
  ];

  let seed = 133742;
  function rand(): number {
    seed = (seed * 1664525 + 1013904223) >>> 0;
    return seed / 4294967296;
  }

  function rotXYZ(x: number, y: number, z: number, ax: number, ay: number, az: number): [number, number, number] {
    const y1 = y * Math.cos(ax) - z * Math.sin(ax);
    const z1 = y * Math.sin(ax) + z * Math.cos(ax);
    const x2 = x * Math.cos(ay) + z1 * Math.sin(ay);
    const z2 = -x * Math.sin(ay) + z1 * Math.cos(ay);
    const x3 = x2 * Math.cos(az) - y1 * Math.sin(az);
    const y3 = x2 * Math.sin(az) + y1 * Math.cos(az);
    return [x3, y3, z2];
  }

  function buildSaturn(): Float32Array {
    const pts = new Float32Array(N * 4);
    const golden = Math.PI * (3 - Math.sqrt(5));
    for (let i = 0; i < N; i++) {
      let x = 0, y = 0, z = 0, b = 0.6;
      if (i < 520) {
        const t = 1 - (i / 519) * 2;
        const rad = Math.sqrt(Math.max(0, 1 - t * t));
        const th = golden * i;
        const r = 0.46;
        x = Math.cos(th) * rad * r;
        y = t * r;
        z = Math.sin(th) * rad * r;
        b = 0.45 + 0.48 * Math.pow(Math.sin(t * 9.5) * 0.5 + 0.5, 1.3);
      } else if (i < 1190) {
        const k = (i - 520) / 670;
        const r = k < 0.55 ? 0.64 + (k / 0.55) * 0.29 : 0.99 + ((k - 0.55) / 0.45) * 0.34;
        const th = rand() * Math.PI * 2;
        x = Math.cos(th) * r;
        y = (rand() - 0.5) * 0.018;
        z = Math.sin(th) * r;
        b = k < 0.55 ? 0.78 : 0.52;
      } else {
        const th = rand() * Math.PI * 2;
        const r = 1.42 + rand() * 0.35;
        x = Math.cos(th) * r;
        y = (rand() - 0.5) * 0.65;
        z = Math.sin(th) * r;
        b = 0.25 + rand() * 0.45;
      }
      const p = rotXYZ(x, y, z, 0.44, 0, -0.30);
      pts[i * 4] = p[0];
      pts[i * 4 + 1] = p[1];
      pts[i * 4 + 2] = p[2];
      pts[i * 4 + 3] = b;
    }
    return pts;
  }

  function buildGalaxy(): Float32Array {
    const pts = new Float32Array(N * 4);
    for (let i = 0; i < N; i++) {
      let x = 0, y = 0, z = 0, b = 0.5;
      if (i < 240) {
        const u = rand() * Math.PI * 2;
        const v = Math.acos(2 * rand() - 1);
        const r = Math.pow(rand(), 1.8) * 0.26;
        x = r * Math.sin(v) * Math.cos(u);
        y = r * Math.cos(v) * 0.55;
        z = r * Math.sin(v) * Math.sin(u);
        b = 0.85 + rand() * 0.15;
      } else if (i < 1150) {
        const arm = i % 4;
        const t = Math.pow(rand(), 0.78);
        const r = 0.16 + t * 1.24;
        const spread = (rand() - 0.5) * (0.28 + t * 0.34);
        const ang = arm * (Math.PI * 0.5) + r * 3.95 + spread;
        x = Math.cos(ang) * r;
        y = (rand() - 0.5) * (0.14 * (1 - t * 0.75));
        z = Math.sin(ang) * r;
        b = Math.max(0.2, 0.94 - t * 0.62);
      } else {
        const th = rand() * Math.PI * 2;
        const ph = Math.acos(2 * rand() - 1);
        const r = 0.7 + rand() * 0.9;
        x = r * Math.sin(ph) * Math.cos(th);
        y = r * Math.cos(ph) * 0.45;
        z = r * Math.sin(ph) * Math.sin(th);
        b = 0.22 + rand() * 0.35;
      }
      const p = rotXYZ(x, y, z, 0.78, 0, 0.24);
      pts[i * 4] = p[0];
      pts[i * 4 + 1] = p[1];
      pts[i * 4 + 2] = p[2];
      pts[i * 4 + 3] = b;
    }
    return pts;
  }

  function buildBlackHole(): Float32Array {
    const pts = new Float32Array(N * 4);
    for (let i = 0; i < N; i++) {
      let x = 0, y = 0, z = 0, b = 0.5;
      if (i < 180) {
        const th = (i / 180) * Math.PI * 2;
        const r = 0.36 + (rand() - 0.5) * 0.025;
        x = Math.cos(th) * r;
        y = Math.sin(th) * r;
        z = (rand() - 0.5) * 0.04;
        b = 0.98;
      } else if (i < 860) {
        const t = Math.pow(rand(), 1.25);
        const r = 0.40 + t * 0.96;
        const th = rand() * Math.PI * 2;
        x = Math.cos(th) * r;
        y = (rand() - 0.5) * 0.032;
        z = Math.sin(th) * r;
        b = Math.max(0.2, 0.96 - t * 0.65);
      } else {
        const top = i % 2 === 0 ? 1 : -1;
        const u = rand() * Math.PI;
        const t = rand();
        const r = 0.38 + t * 0.54;
        x = Math.cos(u) * r;
        y = top * Math.sin(u) * r * (0.85 + 0.15 * Math.sin(u));
        z = -Math.sin(u) * 0.18 + (rand() - 0.5) * 0.05;
        b = Math.max(0.24, 0.9 - t * 0.55);
      }
      const p = rotXYZ(x, y, z, 0.24, 0, -0.14);
      pts[i * 4] = p[0];
      pts[i * 4 + 1] = p[1];
      pts[i * 4 + 2] = p[2];
      pts[i * 4 + 3] = b;
    }
    return pts;
  }

  function buildCathedral(): Float32Array {
    const pts = new Float32Array(N * 4);
    const spires = [
      { cx: -0.50, baseY: -0.05, tipY: -0.96, w: 0.22 },
      { cx: 0.0, baseY: -0.12, tipY: -1.16, w: 0.26 },
      { cx: 0.52, baseY: -0.02, tipY: -0.92, w: 0.22 },
    ];
    for (let i = 0; i < N; i++) {
      let x = 0, y = 0, z = 0, b = 0.6;
      if (i < 420) {
        const sp = spires[i % 3];
        const hRel = Math.pow(rand(), 0.72);
        const side = i % 4;
        const rad = (1 - hRel) * sp.w;
        const u = (rand() - 0.5) * 2 * rad;
        if (side === 0) { x = sp.cx + u; z = rad; }
        else if (side === 1) { x = sp.cx + u; z = -rad; }
        else if (side === 2) { x = sp.cx + rad; z = u; }
        else { x = sp.cx - rad; z = u; }
        y = sp.baseY + (sp.tipY - sp.baseY) * hRel;
        b = 0.42 + hRel * 0.55;
      } else if (i < 920) {
        const row = Math.floor(rand() * 26) / 26;
        const col = rand();
        const face = rand() < 0.72 ? 0 : 1;
        if (face === 0) {
          x = (col - 0.5) * 1.44;
          y = -0.08 + row * 0.96;
          z = 0.24 + (rand() - 0.5) * 0.02;
        } else {
          x = rand() < 0.5 ? -0.72 : 0.72;
          y = -0.08 + row * 0.96;
          z = 0.24 - col * 0.56;
        }
        b = 0.34 + 0.44 * (1 - row * 0.4);
      } else if (i < 1090) {
        const ring = (i - 920) % 4;
        const r = 0.06 + ring * 0.055;
        const th = rand() * Math.PI * 2;
        x = Math.cos(th) * r;
        y = 0.16 + Math.sin(th) * r;
        z = 0.27;
        b = 0.96;
      } else {
        const t = rand();
        const arch = t < 0.55;
        if (arch) {
          const ang = rand() * Math.PI;
          const r = 0.19 + (rand() - 0.5) * 0.05;
          x = Math.cos(ang) * r;
          y = 0.62 - Math.sin(ang) * r * 1.35;
          z = 0.28;
        } else {
          const side = rand() < 0.5 ? -1 : 1;
          x = side * (0.18 + (rand() - 0.5) * 0.04);
          y = 0.60 + rand() * 0.28;
          z = 0.28;
        }
        b = 0.92;
      }
      const p = rotXYZ(x, y, z, -0.08, -0.34, 0);
      pts[i * 4] = p[0];
      pts[i * 4 + 1] = p[1] + 0.06;
      pts[i * 4 + 2] = p[2];
      pts[i * 4 + 3] = b;
    }
    return pts;
  }

  function buildHelix(): Float32Array {
    const pts = new Float32Array(N * 4);
    for (let i = 0; i < N; i++) {
      let x = 0, y = 0, z = 0, b = 0.6;
      if (i < 760) {
        const strand = i % 2;
        const t = (i / 760) * 2 - 1;
        const ang = t * Math.PI * 3.1 + strand * Math.PI;
        const r = 0.36 + (rand() - 0.5) * 0.05;
        x = Math.cos(ang) * r;
        y = t * 1.08;
        z = Math.sin(ang) * r;
        b = 0.72 + 0.24 * Math.sin(ang * 2);
      } else if (i < 1080) {
        const rung = Math.floor((i - 760) / 16);
        const t = (rung / 19) * 2 - 1;
        const ang = t * Math.PI * 3.1;
        const u = (((i - 760) % 16) / 15) * 2 - 1;
        x = Math.cos(ang) * u * 0.34;
        y = t * 1.04;
        z = Math.sin(ang) * u * 0.34;
        b = 0.55 + (1 - Math.abs(u)) * 0.35;
      } else {
        const th = rand() * Math.PI * 2;
        const r = 0.58 + rand() * 0.65;
        x = Math.cos(th) * r;
        y = (rand() - 0.5) * 2.1;
        z = Math.sin(th) * r;
        b = 0.22 + rand() * 0.3;
      }
      const p = rotXYZ(x, y, z, 0.14, 0, 0.52);
      pts[i * 4] = p[0];
      pts[i * 4 + 1] = p[1];
      pts[i * 4 + 2] = p[2];
      pts[i * 4 + 3] = b;
    }
    return pts;
  }

  function buildAstrolabe(): Float32Array {
    const pts = new Float32Array(N * 4);
    const golden = Math.PI * (3 - Math.sqrt(5));
    for (let i = 0; i < N; i++) {
      let x = 0, y = 0, z = 0, b = 0.5;
      if (i < 660) {
        const t = 1 - (i / 659) * 2;
        const rad = Math.sqrt(Math.max(0, 1 - t * t));
        const th = golden * i;
        const r = 0.56;
        x = Math.cos(th) * rad * r;
        y = t * r;
        z = Math.sin(th) * rad * r;
        const land = Math.sin(x * 7.2 + z * 4.5) * Math.cos(y * 6.8 - x * 3.1);
        b = land > 0.08 ? 0.88 : 0.26;
      } else if (i < 820) {
        const k = i - 660;
        const t = 1 - (k / 159) * 2;
        const rad = Math.sqrt(Math.max(0, 1 - t * t));
        const th = golden * k;
        const r = 0.14;
        x = 0.92 + Math.cos(th) * rad * r;
        y = -0.34 + t * r;
        z = 0.25 + Math.sin(th) * rad * r;
        b = 0.78;
      } else {
        const ring = (i - 820) % 3;
        const th = rand() * Math.PI * 2;
        const r = 0.82 + ring * 0.17;
        const rx = Math.cos(th) * r;
        const ry = (rand() - 0.5) * 0.014;
        const rz = Math.sin(th) * r;
        const p = rotXYZ(rx, ry, rz, ring * 0.85 + 0.35, ring * 0.6, ring * 0.55);
        x = p[0]; y = p[1]; z = p[2];
        b = 0.64;
      }
      pts[i * 4] = x;
      pts[i * 4 + 1] = y;
      pts[i * 4 + 2] = z;
      pts[i * 4 + 3] = b;
    }
    return pts;
  }

  function buildTorusKnot(): Float32Array {
    const pts = new Float32Array(N * 4);
    for (let i = 0; i < N; i++) {
      let x = 0, y = 0, z = 0, b = 0.6;
      if (i < 1080) {
        const u = (i / 1080) * Math.PI * 2;
        const v = rand() * Math.PI * 2;
        const p = 3;
        const q = 2;
        const R = 0.58 + 0.24 * Math.cos(q * u);
        const cx = R * Math.cos(p * u);
        const cy = R * Math.sin(p * u);
        const cz = 0.28 * Math.sin(q * u);
        const tube = 0.15;
        const nx = Math.cos(p * u);
        const ny = Math.sin(p * u);
        x = cx + Math.cos(v) * nx * tube;
        y = cy + Math.cos(v) * ny * tube;
        z = cz + Math.sin(v) * tube;
        b = 0.45 + 0.5 * (Math.cos(v) * 0.5 + 0.5);
      } else {
        const th = rand() * Math.PI * 2;
        const ph = Math.acos(2 * rand() - 1);
        const r = 0.95 + rand() * 0.5;
        x = r * Math.sin(ph) * Math.cos(th);
        y = r * Math.cos(ph);
        z = r * Math.sin(ph) * Math.sin(th);
        b = 0.24 + rand() * 0.3;
      }
      const rot = rotXYZ(x, y, z, 0.55, 0.2, 0.18);
      pts[i * 4] = rot[0];
      pts[i * 4 + 1] = rot[1];
      pts[i * 4 + 2] = rot[2];
      pts[i * 4 + 3] = b;
    }
    return pts;
  }

  function buildSupernova(): Float32Array {
    const pts = new Float32Array(N * 4);
    const golden = Math.PI * (3 - Math.sqrt(5));
    const rays = 20;
    const rayDirs: [number, number, number][] = [];
    for (let r = 0; r < rays; r++) {
      const t = 1 - (r / (rays - 1)) * 2;
      const rad = Math.sqrt(Math.max(0, 1 - t * t));
      const th = golden * r;
      rayDirs.push([Math.cos(th) * rad, t, Math.sin(th) * rad]);
    }
    for (let i = 0; i < N; i++) {
      let x = 0, y = 0, z = 0, b = 0.5;
      if (i < 220) {
        const u = rand() * Math.PI * 2;
        const v = Math.acos(2 * rand() - 1);
        const r = Math.pow(rand(), 1.6) * 0.22;
        x = r * Math.sin(v) * Math.cos(u);
        y = r * Math.cos(v);
        z = r * Math.sin(v) * Math.sin(u);
        b = 0.96;
      } else if (i < 820) {
        const d = rayDirs[i % rays];
        const dist = 0.20 + Math.pow(rand(), 0.72) * 1.12;
        const jitter = 0.055 * dist;
        x = d[0] * dist + (rand() - 0.5) * jitter;
        y = d[1] * dist + (rand() - 0.5) * jitter;
        z = d[2] * dist + (rand() - 0.5) * jitter;
        b = Math.max(0.22, 0.94 - dist * 0.52);
      } else {
        const k = i - 820;
        const t = 1 - (k / (N - 821)) * 2;
        const rad = Math.sqrt(Math.max(0, 1 - t * t));
        const th = golden * k;
        const ripple = 0.80 + 0.14 * Math.sin(th * 5) * Math.cos(t * 7);
        x = Math.cos(th) * rad * ripple;
        y = t * ripple;
        z = Math.sin(th) * rad * ripple;
        b = 0.42 + 0.35 * Math.abs(Math.sin(th * 3 + t * 5));
      }
      pts[i * 4] = x;
      pts[i * 4 + 1] = y;
      pts[i * 4 + 2] = z;
      pts[i * 4 + 3] = b;
    }
    return pts;
  }

  function buildIntroScatter(): Float32Array {
    const pts = new Float32Array(N * 3);
    for (let i = 0; i < N; i++) {
      const u = rand() * Math.PI * 2;
      const v = Math.acos(2 * rand() - 1);
      const r = 1.65 + rand() * 1.35;
      pts[i * 3] = r * Math.sin(v) * Math.cos(u);
      pts[i * 3 + 1] = r * Math.cos(v) * 0.72;
      pts[i * 3 + 2] = r * Math.sin(v) * Math.sin(u);
    }
    return pts;
  }

  const SCENES = [
    buildSaturn(),
    buildGalaxy(),
    buildBlackHole(),
    buildCathedral(),
    buildHelix(),
    buildAstrolabe(),
    buildTorusKnot(),
    buildSupernova(),
  ];
  const INTRO_PTS = buildIntroScatter();

  const glyphIds = new Uint8Array(N);
  const phases = new Float32Array(N);
  for (let i = 0; i < N; i++) {
    glyphIds[i] = Math.floor(rand() * GLYPHS.length);
    phases[i] = rand();
  }

  const INTRO_MS = 1450;
  const HOLD_MS = 7600;
  const MORPH_MS = 2800;
  const SEG_MS = HOLD_MS + MORPH_MS;
  const BUCKETS = 5;
  const bucketX: number[][] = Array.from({ length: BUCKETS }, () => []);
  const bucketY: number[][] = Array.from({ length: BUCKETS }, () => []);
  const bucketG: string[][] = Array.from({ length: BUCKETS }, () => []);

  const ALPHAS = [0.075, 0.16, 0.27, 0.40, 0.58];
  const FONTS = [
    '500 7px "JetBrains Mono", "Geist Mono", monospace',
    '500 8px "JetBrains Mono", "Geist Mono", monospace',
    '500 9px "JetBrains Mono", "Geist Mono", monospace',
    '600 10px "JetBrains Mono", "Geist Mono", monospace',
    '600 11px "JetBrains Mono", "Geist Mono", monospace',
  ];

  function easeInOut(t: number): number {
    return t < 0.5 ? 4 * t * t * t : 1 - Math.pow(-2 * t + 2, 3) / 2;
  }

  function easeOut(t: number): number {
    return 1 - Math.pow(1 - t, 3);
  }

  function resize() {
    if (!canvas || !ctx || typeof window === 'undefined') return;
    dpr = Math.min(window.devicePixelRatio || 1, 2);
    w = window.innerWidth;
    h = window.innerHeight;
    if (!w || !h) return;
    canvas.width = Math.floor(w * dpr);
    canvas.height = Math.floor(h * dpr);
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
  }

  function render(elapsed: number) {
    if (!w || !h || !ctx) return;
    ctx.clearRect(0, 0, w, h);

    const safeElapsed = Math.max(0, elapsed);
    const inIntro = safeElapsed < INTRO_MS;
    const introGlobal = inIntro ? safeElapsed / INTRO_MS : 1;
    const sceneElapsed = inIntro ? 0 : Math.max(0, safeElapsed - INTRO_MS);

    const totalLen = SCENES.length * SEG_MS;
    const cycle = sceneElapsed % totalLen;
    const sIdx = Math.floor(cycle / SEG_MS) % SCENES.length;
    const nextIdx = (sIdx + 1) % SCENES.length;
    const inSeg = cycle - sIdx * SEG_MS;
    const rawM = inSeg > HOLD_MS ? (inSeg - HOLD_MS) / MORPH_MS : 0;

    const A = SCENES[sIdx];
    const B = SCENES[nextIdx];

    const rotY = safeElapsed * 0.00024;
    const rotX = Math.sin(safeElapsed * 0.00013) * 0.16;
    const cosY = Math.cos(rotY);
    const sinY = Math.sin(rotY);
    const cosX = Math.cos(rotX);
    const sinX = Math.sin(rotX);

    const scale = Math.min(w, h) * 0.44;
    const cx = w * 0.5;
    const cy = h * 0.49;
    const fov = 2.75;
    const tickShift = Math.floor(safeElapsed / 250);

    for (let b = 0; b < BUCKETS; b++) {
      bucketX[b].length = 0;
      bucketY[b].length = 0;
      bucketG[b].length = 0;
    }

    for (let i = 0; i < N; i++) {
      const o = i * 4;
      let x = A[o];
      let y = A[o + 1];
      let z = A[o + 2];
      let br = A[o + 3];

      if (inIntro) {
        const stagger = phases[i] * 0.34;
        const localT = Math.max(0, Math.min(1, (introGlobal - stagger) / (1 - 0.34)));
        const e = easeOut(localT);
        const io = i * 3;
        const sx0 = INTRO_PTS[io];
        const sy0 = INTRO_PTS[io + 1];
        const sz0 = INTRO_PTS[io + 2];
        const swirl = (1 - e) * 1.15;
        const nx = sx0 + (x - sx0) * e;
        const ny = sy0 + (y - sy0) * e;
        const nz = sz0 + (z - sz0) * e;
        const cs = Math.cos(swirl);
        const sn = Math.sin(swirl);
        x = nx * cs - nz * sn;
        z = nx * sn + nz * cs;
        y = ny;
        br *= Math.min(1, localT * 1.5);
      } else if (rawM > 0) {
        const stagger = phases[i] * 0.28;
        const localT = Math.max(0, Math.min(1, (rawM - stagger) / (1 - 0.28)));
        const e = easeInOut(localT);
        const swirl = Math.sin(e * Math.PI) * 0.42;
        const nx = x + (B[o] - x) * e;
        const ny = y + (B[o + 1] - y) * e;
        const nz = z + (B[o + 2] - z) * e;
        const cs = Math.cos(swirl);
        const sn = Math.sin(swirl);
        x = nx * cs - nz * sn;
        z = nx * sn + nz * cs;
        y = ny + Math.sin(e * Math.PI + phases[i] * 6.28) * 0.12 * Math.sin(e * Math.PI);
        br = br + (B[o + 3] - br) * e;
      }

      const rx = x * cosY + z * sinY;
      const rz1 = -x * sinY + z * cosY;
      const ry = y * cosX - rz1 * sinX;
      const rz = y * sinX + rz1 * cosX;

      const persp = fov / (fov + rz + 1.15);
      if (persp <= 0.1) continue;

      const sx = cx + rx * scale * persp;
      const sy = cy + ry * scale * persp;
      if (sx < -30 || sx > w + 30 || sy < -30 || sy > h + 30) continue;

      const depthFactor = Math.max(0, Math.min(1, (1.4 - rz) / 2.6));
      const lum = br * (0.35 + depthFactor * 0.65);
      const bIdx = Math.min(BUCKETS - 1, Math.max(0, Math.floor(lum * BUCKETS)));

      let gIdx = glyphIds[i];
      if ((i + tickShift) % 19 === 0) {
        gIdx = (gIdx + tickShift) % GLYPHS.length;
      }

      bucketX[bIdx].push(sx);
      bucketY[bIdx].push(sy);
      bucketG[bIdx].push(GLYPHS[gIdx]);
    }

    ctx.textAlign = 'center';
    ctx.textBaseline = 'middle';

    for (let b = 0; b < BUCKETS; b++) {
      const xs = bucketX[b];
      const len = xs.length;
      if (!len) continue;
      const ys = bucketY[b];
      const gs = bucketG[b];
      ctx.font = FONTS[b];
      ctx.fillStyle = `rgba(255,255,255,${ALPHAS[b]})`;
      for (let j = 0; j < len; j++) {
        ctx.fillText(gs[j], xs[j], ys[j]);
      }
    }
  }

  function loop(now: number) {
    if (typeof document !== 'undefined' && document.hidden) {
      raf = null;
      return;
    }
    if (t0 === null) t0 = now;
    render(now - t0);
    raf = requestAnimationFrame(loop);
  }

  function kick() {
    if (!visible || raf !== null || (typeof document !== 'undefined' && document.hidden)) return;
    raf = requestAnimationFrame(loop);
  }

  $effect(() => {
    if (visible) {
      if (t0 === null) t0 = performance.now();
      kick();
    }
  });

  function onVisChange() {
    if (typeof document !== 'undefined' && !document.hidden) kick();
  }

  onMount(() => {
    ctx = canvas?.getContext('2d') ?? null;
    resize();
    window.addEventListener('resize', resize);
    document.addEventListener('visibilitychange', onVisChange);
    if (visible) kick();
  });

  onDestroy(() => {
    if (raf !== null) {
      cancelAnimationFrame(raf);
      raf = null;
    }
    if (typeof window !== 'undefined') {
      window.removeEventListener('resize', resize);
    }
    if (typeof document !== 'undefined') {
      document.removeEventListener('visibilitychange', onVisChange);
    }
  });
</script>

<div class="space-ascii-host" class:visible class:exiting aria-hidden="true">
  <canvas class="bg-ascii" bind:this={canvas}></canvas>
  <div class="space-vignette-outer"></div>
  <div class="space-vignette-center"></div>
</div>

<style>
  .space-ascii-host {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    border-radius: inherit;
    overflow: hidden;
    z-index: 0;
    pointer-events: none;
    opacity: 0;
    filter: blur(8px);
    transition:
      opacity 1.15s cubic-bezier(0.22, 1, 0.36, 1),
      filter 1.15s cubic-bezier(0.22, 1, 0.36, 1);
  }

  .space-ascii-host.visible {
    opacity: 1;
    filter: blur(0px);
  }

  .space-ascii-host.exiting {
    opacity: 0;
    filter: blur(12px);
    transition:
      opacity 0.55s cubic-bezier(0.4, 0, 0.2, 1),
      filter 0.55s cubic-bezier(0.4, 0, 0.2, 1);
  }

  .bg-ascii {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    display: block;
  }

  .space-vignette-outer {
    position: absolute;
    inset: 0;
    background: radial-gradient(
      ellipse 70% 66% at 50% 49%,
      transparent 16%,
      rgba(0, 0, 0, 0.46) 54%,
      rgba(0, 0, 0, 0.92) 84%,
      #000000 100%
    );
  }

  .space-vignette-center {
    position: absolute;
    inset: 0;
    background: radial-gradient(
      ellipse 44% 34% at 50% 52%,
      rgba(0, 0, 0, 0.34) 0%,
      transparent 100%
    );
  }
</style>
