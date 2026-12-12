import { writable, get } from 'svelte/store';
import { IS_LINUX } from '../utils/platform';

export type EffectBgType = 'grid' | 'horizon' | 'rays' | 'mesh' | 'topo' | 'silk' | 'dust';
export type BgType = 'color' | 'photo' | 'transparent' | EffectBgType;

export interface AppearanceConfig {
  theme: 'dark' | 'light';
  bgType: BgType;
  bgColor: string;
  bgFullWindow: boolean;
  sidebarColor: string;
  sidebarTransparent: boolean;
  frameOpacity: number;
  frameBlur: number;
  transparentOpacity: number;
  transparentBlur: boolean;
  bgPhoto: string | null;
  gridColor: string;
  horizonColor: string;
  raysColor: string;
  meshColor: string;
  topoColor: string;
  silkColor: string;
  dustColor: string;
  photoBrightness: number;
  photoPixelation: number;
}

const STORAGE_KEY = 'smills_appearance';

const VALID_BG_TYPES = new Set<string>([
  'color',
  'photo',
  'transparent',
  'grid',
  'horizon',
  'rays',
  'mesh',
  'topo',
  'silk',
  'dust',
]);

const DEFAULT_APPEARANCE: AppearanceConfig = {
  theme: 'dark',
  bgType: 'color',
  bgColor: '#080808',
  bgFullWindow: false,
  sidebarColor: '#141414',
  sidebarTransparent: true,
  frameOpacity: 30,
  frameBlur: 80,
  transparentOpacity: 30,
  transparentBlur: true,
  bgPhoto: null,
  gridColor: '#D97736',
  horizonColor: '#737373',
  raysColor: '#6366F1',
  meshColor: '#8B5CF6',
  topoColor: '#14B8A6',
  silkColor: '#EC4899',
  dustColor: '#F59E0B',
  photoBrightness: 50,
  photoPixelation: 50,
};

function sanitizeHex(val: unknown, fallback: string): string {
  return typeof val === 'string' && /^#[0-9A-Fa-f]{6}$/.test(val) ? val.toUpperCase() : fallback;
}

function parseStoredAppearance(raw: string): AppearanceConfig | null {
  try {
    const parsed = JSON.parse(raw);
    if (parsed.bgColor === '#161616' || parsed.bgColor === '#2b2727' || parsed.bgColor === '#181818') {
      parsed.bgColor = '#080808';
    }
    if (parsed.sidebarColor === '#1c1c1c' || parsed.sidebarColor === '#222222') {
      parsed.sidebarColor = '#141414';
    }
    if (parsed.horizonColor === '#3B82F6' || parsed.horizonColor === '#52525B') {
      parsed.horizonColor = '#737373';
    }
    if (!VALID_BG_TYPES.has(parsed.bgType) || (IS_LINUX && parsed.bgType === 'transparent')) {
      parsed.bgType = DEFAULT_APPEARANCE.bgType;
    }

    parsed.gridColor = sanitizeHex(parsed.gridColor, DEFAULT_APPEARANCE.gridColor);
    parsed.horizonColor = sanitizeHex(parsed.horizonColor, DEFAULT_APPEARANCE.horizonColor);
    parsed.raysColor = sanitizeHex(parsed.raysColor, DEFAULT_APPEARANCE.raysColor);
    parsed.meshColor = sanitizeHex(parsed.meshColor, DEFAULT_APPEARANCE.meshColor);
    parsed.topoColor = sanitizeHex(parsed.topoColor, DEFAULT_APPEARANCE.topoColor);
    parsed.silkColor = sanitizeHex(parsed.silkColor, DEFAULT_APPEARANCE.silkColor);
    parsed.dustColor = sanitizeHex(parsed.dustColor, DEFAULT_APPEARANCE.dustColor);

    if (typeof parsed.photoBrightness !== 'number' || Number.isNaN(parsed.photoBrightness)) {
      parsed.photoBrightness = DEFAULT_APPEARANCE.photoBrightness;
    } else if (parsed.photoBrightness > 100) {
      parsed.photoBrightness = Math.max(0, Math.min(100, Math.round((parsed.photoBrightness - 20) / 1.6)));
    } else {
      parsed.photoBrightness = Math.max(0, Math.min(100, Math.round(parsed.photoBrightness)));
    }
    if (typeof parsed.photoPixelation !== 'number' || Number.isNaN(parsed.photoPixelation)) {
      parsed.photoPixelation = DEFAULT_APPEARANCE.photoPixelation;
    } else {
      parsed.photoPixelation = Math.max(0, Math.min(100, Math.round(parsed.photoPixelation)));
    }
    if (typeof parsed.bgFullWindow !== 'boolean') {
      parsed.bgFullWindow = DEFAULT_APPEARANCE.bgFullWindow;
    }
    if (typeof parsed.frameOpacity !== 'number' || Number.isNaN(parsed.frameOpacity)) {
      parsed.frameOpacity = DEFAULT_APPEARANCE.frameOpacity;
    } else {
      parsed.frameOpacity = Math.max(0, Math.min(100, Math.round(parsed.frameOpacity)));
    }
    if (typeof parsed.frameBlur !== 'number' || Number.isNaN(parsed.frameBlur)) {
      parsed.frameBlur = DEFAULT_APPEARANCE.frameBlur;
    } else {
      parsed.frameBlur = Math.max(0, Math.min(100, Math.round(parsed.frameBlur)));
    }
    if (typeof parsed.transparentOpacity !== 'number' || Number.isNaN(parsed.transparentOpacity)) {
      parsed.transparentOpacity = DEFAULT_APPEARANCE.transparentOpacity;
    } else {
      parsed.transparentOpacity = Math.max(0, Math.min(100, Math.round(parsed.transparentOpacity)));
    }
    if (typeof parsed.transparentBlur !== 'boolean') {
      parsed.transparentBlur = DEFAULT_APPEARANCE.transparentBlur;
    }
    return { ...DEFAULT_APPEARANCE, ...parsed };
  } catch {
    return null;
  }
}

function loadStoredAppearance(): AppearanceConfig {
  if (typeof localStorage === 'undefined') return DEFAULT_APPEARANCE;
  try {
    const RESET_KEY = 'smills_fresh_start_v1';
    if (!localStorage.getItem(RESET_KEY)) {
      localStorage.setItem(RESET_KEY, '1');
      try {
        localStorage.removeItem('smills_splash_done');
        localStorage.removeItem('smills_welcome_tour_done');
        localStorage.removeItem('smills_appearance');
        localStorage.removeItem('smills_chats');
        localStorage.removeItem('smills_dep_onboarding_done');
      } catch {}
      return DEFAULT_APPEARANCE;
    }
    const raw = localStorage.getItem(STORAGE_KEY);
    if (!raw) return DEFAULT_APPEARANCE;
    return parseStoredAppearance(raw) ?? DEFAULT_APPEARANCE;
  } catch {
    return DEFAULT_APPEARANCE;
  }
}

export const appearance = writable<AppearanceConfig>(loadStoredAppearance());

function hexToRgb(hex: string): [number, number, number] {
  let c = hex.replace('#', '');
  if (c.length === 3) {
    c = c.split('').map(x => x + x).join('');
  }
  if (c.length !== 6) return [22, 22, 22];
  const num = parseInt(c, 16);
  if (isNaN(num)) return [22, 22, 22];
  return [(num >> 16) & 255, (num >> 8) & 255, num & 255];
}

function parseRgb(color: string): [number, number, number] {
  if (color.startsWith('#')) {
    return hexToRgb(color);
  }
  const match = color.match(/rgb\s*\(\s*(\d+)\s*,\s*(\d+)\s*,\s*(\d+)\s*\)/i);
  if (match) {
    return [parseInt(match[1], 10), parseInt(match[2], 10), parseInt(match[3], 10)];
  }
  return [22, 22, 22];
}

function lerpColor(c1: string, c2: string, t: number): string {
  const [r1, g1, b1] = parseRgb(c1);
  const [r2, g2, b2] = parseRgb(c2);
  const r = Math.round(r1 + (r2 - r1) * t);
  const g = Math.round(g1 + (g2 - g1) * t);
  const b = Math.round(b1 + (b2 - b1) * t);
  return `rgb(${r}, ${g}, ${b})`;
}

function srgbToLinear(c: number): number {
  const s = Math.max(0, Math.min(255, c)) / 255;
  return s <= 0.04045 ? s / 12.92 : Math.pow((s + 0.055) / 1.055, 2.4);
}

export function getPerceptualLightness(r: number, g: number, b: number): number {
  const y = 0.2126 * srgbToLinear(r) + 0.7152 * srgbToLinear(g) + 0.0722 * srgbToLinear(b);
  return y > 0.008856 ? 116 * Math.cbrt(y) - 16 : 903.3 * y;
}

export function getPerceivedLuminance(r: number, g: number, b: number): number {
  return 0.299 * r + 0.587 * g + 0.114 * b;
}

interface PhotoLumSample {

  navZone50: number;

  chatZone50: number;

  perimeter50: number;
}

const photoLumCache = new Map<string, PhotoLumSample>();
const photoLumPending = new Set<string>();

function percentile(sorted: number[], p: number): number {
  if (sorted.length === 0) return 28;
  const idx = Math.min(sorted.length - 1, Math.max(0, Math.floor((sorted.length - 1) * p)));
  return sorted[idx];
}

function sampleExposedLightness(
  r: number,
  g: number,
  b: number,
  brightness: number,
  vignetteFactor = 1,
): number {
  const exposure = 0.78 * ((brightness ?? 50) / 50) * vignetteFactor;
  return getPerceptualLightness(
    Math.min(255, r * exposure),
    Math.min(255, g * exposure),
    Math.min(255, b * exposure),
  );
}

interface RawPhotoPixels {
  size: number;
  data: Uint8ClampedArray;
}

const photoPixelCache = new Map<string, RawPhotoPixels>();

function computePhotoSampleForBrightness(pixels: RawPhotoPixels, brightness: number): PhotoLumSample {
  const { size, data } = pixels;
  const navLums: number[] = [];
  const chatLums: number[] = [];
  let perimSum = 0;
  let perimCount = 0;

  for (let y = 0; y < size; y++) {

    const ny = y / (size - 1);
    const vignette = ny > 0.55 ? 1 - 0.28 * ((ny - 0.55) / 0.45) : 1;

    for (let x = 0; x < size; x++) {
      const i = (y * size + x) * 4;
      const lum = sampleExposedLightness(data[i], data[i + 1], data[i + 2], brightness, vignette);

      if (y >= 2 && y < Math.floor(size * 0.48) && x < Math.floor(size * 0.42)) {
        navLums.push(lum);
      }

      if (y >= Math.floor(size * 0.14) && y < Math.floor(size * 0.88) && x >= Math.floor(size * 0.18) && x < Math.floor(size * 0.84)) {
        chatLums.push(lum);
      }

      if (x < Math.floor(size * 0.22) || y < Math.floor(size * 0.12) || (y < Math.floor(size * 0.18) && x > Math.floor(size * 0.65))) {
        perimSum += lum;
        perimCount++;
      }
    }
  }

  navLums.sort((a, b) => a - b);
  chatLums.sort((a, b) => a - b);

  return {

    navZone50: percentile(navLums, 0.38),
    chatZone50: percentile(chatLums, 0.42),
    perimeter50: perimCount > 0 ? perimSum / perimCount : 28,
  };
}

function requestPhotoLuminance(
  photoUrl: string,
  brightness: number,
  onReady: () => void,
): PhotoLumSample | null {
  const cachedPixels = photoPixelCache.get(photoUrl);
  if (cachedPixels) {
    return computePhotoSampleForBrightness(cachedPixels, brightness);
  }
  const cached = photoLumCache.get(`${photoUrl}|${brightness}`);
  if (cached) return cached;
  if (typeof window === 'undefined' || typeof Image === 'undefined') return null;
  if (photoLumPending.has(photoUrl)) return null;

  photoLumPending.add(photoUrl);
  const img = new Image();
  img.crossOrigin = 'anonymous';
  img.onload = () => {
    photoLumPending.delete(photoUrl);
    try {
      const size = 48;
      const canvas = document.createElement('canvas');
      canvas.width = size;
      canvas.height = size;
      const ctx = canvas.getContext('2d', { willReadFrequently: true });
      if (!ctx) return;
      ctx.drawImage(img, 0, 0, size, size);
      const data = ctx.getImageData(0, 0, size, size).data;
      if (photoPixelCache.size > 12) photoPixelCache.clear();
      photoPixelCache.set(photoUrl, { size, data });
      onReady();
    } catch {
      if (photoLumCache.size > 16) photoLumCache.clear();
      photoLumCache.set(`${photoUrl}|${brightness}`, { navZone50: 28, chatZone50: 28, perimeter50: 28 });
      onReady();
    }
  };
  img.onerror = () => {
    photoLumPending.delete(photoUrl);
  };
  img.src = photoUrl;
  return null;
}

export interface AdaptiveSurfaceContext {
  bgType?: BgType;
  bgPhoto?: string | null;
  photoBrightness?: number;
  bgFullWindow?: boolean;
  frameOpacity?: number;
  frameBlur?: number;
  transparentOpacity?: number;
  transparentBlur?: boolean;
}

const DARK_THEME = {
  bg: '#080808',
  sidebar: '#141414',
  bgRaised: '#101010',
  bgCard: '#141414',
  bgInput: '#1c1c1c',
  bgHover: '#222222',
  text: '#f2f2f2',
  textDim: '#a0a0a0',
  textFaint: '#666666',
};

const LIGHT_THEME = {
  bg: '#f4f4f4',
  sidebar: '#eaeaea',
  bgRaised: '#ffffff',
  bgCard: '#e4e4e4',
  bgInput: '#dedede',
  bgHover: '#d4d4d4',
  text: '#121212',
  textDim: '#555555',
  textFaint: '#888888',
};

const DARK_AUTO_SHELL = '#111111';
const LIGHT_AUTO_SHELL = '#e4e4e4';

let lastAppliedCtx: AdaptiveSurfaceContext = {};
let applyRafId = 0;
let pendingThemeArgs: [number, string | undefined, string | undefined, boolean, AdaptiveSurfaceContext | undefined] | null = null;
let initialThemeApplied = false;

function applyThemeProgressNow(
  t: number,
  customBgColor?: string,
  customSidebarColor?: string,
  sidebarTransparent = true,
  ctx?: AdaptiveSurfaceContext,
) {
  if (typeof document === 'undefined') return;
  const root = document.documentElement;
  if (ctx) lastAppliedCtx = ctx;
  const activeCtx = ctx ?? lastAppliedCtx;

  const clamped = Math.max(0, Math.min(1, t));

  const darkBg = customBgColor || DARK_THEME.bg;
  const bg = clamped === 1 ? darkBg : (clamped === 0 ? LIGHT_THEME.bg : lerpColor(LIGHT_THEME.bg, darkBg, clamped));

  const sidebarSolid = customSidebarColor || (clamped > 0.5 ? DARK_THEME.sidebar : LIGHT_THEME.sidebar);

  const bgRaised = lerpColor(LIGHT_THEME.bgRaised, DARK_THEME.bgRaised, clamped);
  const bgCard = lerpColor(LIGHT_THEME.bgCard, DARK_THEME.bgCard, clamped);
  const bgInput = lerpColor(LIGHT_THEME.bgInput, DARK_THEME.bgInput, clamped);
  const bgHover = lerpColor(LIGHT_THEME.bgHover, DARK_THEME.bgHover, clamped);
  const text = lerpColor(LIGHT_THEME.text, DARK_THEME.text, clamped);
  const textDim = lerpColor(LIGHT_THEME.textDim, DARK_THEME.textDim, clamped);
  const textFaint = lerpColor(LIGHT_THEME.textFaint, DARK_THEME.textFaint, clamped);

  const [bgR, bgG, bgB] = parseRgb(bg);
  const bgL = getPerceptualLightness(bgR, bgG, bgB);

  const isLight = clamped < 0.5 || bgL > 60;

  const bgType = activeCtx.bgType ?? 'color';
  const bgPhoto = activeCtx.bgPhoto ?? null;
  const photoBrightness = activeCtx.photoBrightness ?? 50;
  const bgFullWindow = activeCtx.bgFullWindow ?? false;
  const transparentOpacity = Math.max(0, Math.min(100, activeCtx.transparentOpacity ?? 30));
  const transparentBlur = activeCtx.transparentBlur ?? true;

  let navSurfaceL = bgL;
  let chatSurfaceL = bgL;
  let frameBehindL = bgL;

  if (bgType === 'photo' && bgPhoto) {
    const sample = requestPhotoLuminance(bgPhoto, photoBrightness, () => {
      applyThemeProgress(t, customBgColor, customSidebarColor, sidebarTransparent, activeCtx);
    });
    navSurfaceL = sample ? sample.navZone50 : 28;
    chatSurfaceL = sample ? sample.chatZone50 : 28;
    frameBehindL = bgFullWindow ? (sample ? sample.perimeter50 : 28) : bgL;
  } else if (bgType === 'transparent') {

    navSurfaceL = isLight ? 72 : 18;
    chatSurfaceL = isLight ? 72 : 18;
    frameBehindL = isLight ? 72 : 18;
  } else {

    navSurfaceL = bgL;
    chatSurfaceL = bgL;
    frameBehindL = bgL;
  }

  const surfaceIsLight = navSurfaceL > 62;
  const surfaceText = surfaceIsLight ? '#121212' : '#ffffff';
  const surfaceTextDim = surfaceIsLight ? 'rgba(18, 18, 18, 0.78)' : 'rgba(255, 255, 255, 0.86)';
  const surfaceTextFaint = surfaceIsLight ? 'rgba(18, 18, 18, 0.58)' : 'rgba(255, 255, 255, 0.68)';
  const surfaceTextShadow = surfaceIsLight
    ? '0 1px 6px rgba(255, 255, 255, 0.55)'
    : '0 1px 8px rgba(0, 0, 0, 0.72)';
  const surfaceIconShadow = surfaceIsLight
    ? 'none'
    : 'drop-shadow(0 1px 2px rgba(0, 0, 0, 0.75))';

  const chatSurfaceIsLight = chatSurfaceL > 62;
  const chatText = chatSurfaceIsLight ? '#121212' : '#f4f4f4';
  const chatTextDim = chatSurfaceIsLight ? 'rgba(18, 18, 18, 0.74)' : 'rgba(255, 255, 255, 0.80)';
  const chatTextFaint = chatSurfaceIsLight ? 'rgba(18, 18, 18, 0.56)' : 'rgba(255, 255, 255, 0.62)';
  const chatTextShadow = chatSurfaceIsLight
    ? 'none'
    : '0 1px 3px rgba(0, 0, 0, 0.85), 0 0 12px rgba(0, 0, 0, 0.45)';
  const chatIconShadow = chatSurfaceIsLight
    ? 'none'
    : 'drop-shadow(0 1px 2px rgba(0, 0, 0, 0.75))';
  const chatCodeBg = chatSurfaceIsLight ? 'rgba(0, 0, 0, 0.06)' : 'rgba(255, 255, 255, 0.08)';
  const chatQuoteBg = chatSurfaceIsLight ? 'rgba(0, 0, 0, 0.04)' : 'rgba(255, 255, 255, 0.05)';
  const chatQuoteBorder = chatSurfaceIsLight ? 'rgba(0, 0, 0, 0.28)' : 'rgba(255, 255, 255, 0.35)';
  const chatActionHoverBg = chatSurfaceIsLight ? 'rgba(0, 0, 0, 0.07)' : 'rgba(255, 255, 255, 0.10)';

  const glassCardBg = isLight ? 'rgba(240, 240, 240, 0.76)' : 'rgba(32, 32, 32, 0.56)';
  const glassCardHover = isLight ? 'rgba(248, 248, 248, 0.88)' : 'rgba(46, 46, 46, 0.66)';
  const glassCardBorder = 'transparent';
  const glassCardSubBg = isLight ? 'rgba(0, 0, 0, 0.06)' : 'rgba(255, 255, 255, 0.08)';
  const glassDivider = 'transparent';
  const glassText = isLight ? '#121212' : '#f5f5f5';
  const glassTextDim = isLight ? 'rgba(18, 18, 18, 0.68)' : 'rgba(255, 255, 255, 0.72)';
  const glassTextFaint = isLight ? 'rgba(18, 18, 18, 0.56)' : 'rgba(255, 255, 255, 0.58)';

  const [sbR, sbG, sbB] = parseRgb(sidebarSolid);
  const sbL = getPerceptualLightness(sbR, sbG, sbB);

  const frameOpacity = activeCtx.frameOpacity ?? 30;
  const frameBlur = activeCtx.frameBlur ?? 80;
  const glassR = Math.round(244 + (24 - 244) * clamped);
  const glassG = Math.round(244 + (24 - 244) * clamped);
  const glassB = Math.round(244 + (24 - 244) * clamped);
  const glassAlphaNum = Math.max(0, Math.min(1, frameOpacity / 100));
  const glassA = glassAlphaNum.toFixed(2);
  const shellGlassBg = `rgba(${glassR}, ${glassG}, ${glassB}, ${glassA})`;
  const clampedBlurPx = Math.round(Math.max(0, Math.min(100, frameBlur)) * 0.20);
  root.style.setProperty('--shell-glass-blur', `${clampedBlurPx}px`);
  const shellSolidBg = `rgb(${sbR}, ${sbG}, ${sbB})`;

  const autoShellBg = clamped === 1
    ? DARK_AUTO_SHELL
    : (clamped === 0 ? LIGHT_AUTO_SHELL : lerpColor(LIGHT_AUTO_SHELL, DARK_AUTO_SHELL, clamped));
  const shellBg = sidebarTransparent ? autoShellBg : shellSolidBg;

  const glassOwnL = getPerceptualLightness(glassR, glassG, glassB);
  const compositedShellL = glassOwnL * glassAlphaNum + frameBehindL * (1 - glassAlphaNum);
  const shellIsLight = sidebarTransparent ? compositedShellL > 58 : sbL > 58;

  const shellText = shellIsLight ? '#121212' : '#f5f5f5';
  const shellTextDim = shellIsLight ? 'rgba(18, 18, 18, 0.78)' : 'rgba(255, 255, 255, 0.82)';
  const shellTextFaint = shellIsLight ? 'rgba(18, 18, 18, 0.62)' : 'rgba(255, 255, 255, 0.66)';
  const shellHover = shellIsLight ? 'rgba(0, 0, 0, 0.09)' : 'rgba(255, 255, 255, 0.12)';
  const shellActive = shellIsLight ? 'rgba(0, 0, 0, 0.14)' : 'rgba(255, 255, 255, 0.18)';

  root.style.setProperty('--bg', bg);
  root.style.setProperty('--surface-text', surfaceText);
  root.style.setProperty('--surface-text-dim', surfaceTextDim);
  root.style.setProperty('--surface-text-faint', surfaceTextFaint);
  root.style.setProperty('--surface-text-shadow', surfaceTextShadow);
  root.style.setProperty('--surface-icon-shadow', surfaceIconShadow);

  root.style.setProperty('--chat-text', chatText);
  root.style.setProperty('--chat-text-dim', chatTextDim);
  root.style.setProperty('--chat-text-faint', chatTextFaint);
  root.style.setProperty('--chat-text-shadow', chatTextShadow);
  root.style.setProperty('--chat-icon-shadow', chatIconShadow);
  root.style.setProperty('--chat-code-bg', chatCodeBg);
  root.style.setProperty('--chat-quote-bg', chatQuoteBg);
  root.style.setProperty('--chat-quote-border', chatQuoteBorder);
  root.style.setProperty('--chat-action-hover-bg', chatActionHoverBg);

  root.style.setProperty('--glass-card-bg', glassCardBg);
  root.style.setProperty('--glass-card-hover', glassCardHover);
  root.style.setProperty('--glass-card-border', glassCardBorder);
  root.style.setProperty('--glass-card-sub-bg', glassCardSubBg);
  root.style.setProperty('--glass-divider', glassDivider);
  root.style.setProperty('--glass-text', glassText);
  root.style.setProperty('--glass-text-dim', glassTextDim);
  root.style.setProperty('--glass-text-faint', glassTextFaint);

  root.style.setProperty('--shell-bg', shellBg);
  root.style.setProperty('--shell-glass-bg', shellGlassBg);
  root.style.setProperty('--shell-solid-bg', shellSolidBg);
  root.style.setProperty('--shell-text', shellText);
  root.style.setProperty('--shell-text-dim', shellTextDim);
  root.style.setProperty('--shell-text-faint', shellTextFaint);
  root.style.setProperty('--shell-hover', shellHover);
  root.style.setProperty('--shell-active', shellActive);

  root.style.setProperty('--sidebar-bg', shellBg);
  root.style.setProperty('--sidebar-glass-bg', shellGlassBg);
  root.style.setProperty('--sidebar-solid-bg', shellSolidBg);
  root.style.setProperty('--sidebar-text', shellText);
  root.style.setProperty('--sidebar-text-dim', shellTextDim);
  root.style.setProperty('--sidebar-text-faint', shellTextFaint);
  root.style.setProperty('--sidebar-hover', shellHover);
  root.style.setProperty('--sidebar-active', shellActive);

  root.style.setProperty('--bg-raised', bgRaised);
  root.style.setProperty('--bg-card', bgCard);
  root.style.setProperty('--bg-input', bgInput);
  root.style.setProperty('--bg-hover', bgHover);
  root.style.setProperty('--text', text);
  root.style.setProperty('--text-dim', textDim);
  root.style.setProperty('--text-faint', textFaint);

  const [smokeR, smokeG, smokeB] = sidebarTransparent ? [glassR, glassG, glassB] : [sbR, sbG, sbB];
  const smokeA = sidebarTransparent ? '0' : '0.96';
  root.style.setProperty('--smoke-col', `rgba(${smokeR}, ${smokeG}, ${smokeB}, ${smokeA})`);

  const lineCol = isLight ? '0, 0, 0' : '255, 255, 255';
  root.style.setProperty('--line', `rgba(${lineCol}, 0.05)`);
  root.style.setProperty('--line-strong', `rgba(${lineCol}, 0.10)`);

  const transR = Math.round(244 + (8 - 244) * clamped);
  const transG = Math.round(244 + (8 - 244) * clamped);
  const transB = Math.round(244 + (8 - 244) * clamped);
  const transA = (transparentOpacity / 100).toFixed(2);
  root.style.setProperty('--transparent-bg-tint', `rgba(${transR}, ${transG}, ${transB}, ${transA})`);

  root.style.colorScheme = isLight ? 'light' : 'dark';
  root.classList.toggle('light-theme', isLight);
  root.classList.toggle('dark-theme', !isLight);
  root.classList.toggle('sidebar-transparent', sidebarTransparent);
  root.classList.toggle('surface-light', surfaceIsLight);
  root.classList.toggle('surface-dark', !surfaceIsLight);
  root.classList.toggle('chat-surface-light', chatSurfaceIsLight);
  root.classList.toggle('chat-surface-dark', !chatSurfaceIsLight);
  root.classList.toggle('bg-transparent-mode', bgType === 'transparent');
  root.classList.toggle('native-os-blur', bgType === 'transparent' && transparentBlur);
}

export function getAdaptiveContext(cfg: AppearanceConfig): AdaptiveSurfaceContext {
  return {
    bgType: cfg.bgType,
    bgPhoto: cfg.bgPhoto,
    photoBrightness: cfg.photoBrightness ?? 50,
    bgFullWindow: cfg.bgFullWindow ?? false,
    frameOpacity: cfg.frameOpacity ?? 30,
    frameBlur: cfg.frameBlur ?? 80,
    transparentOpacity: cfg.transparentOpacity ?? 30,
    transparentBlur: cfg.transparentBlur ?? true,
  };
}

export function applyThemeProgress(
  t: number,
  customBgColor?: string,
  customSidebarColor?: string,
  sidebarTransparent = true,
  ctx?: AdaptiveSurfaceContext,
) {
  if (typeof document === 'undefined') return;
  const resolvedCtx = ctx ?? lastAppliedCtx;
  if (!initialThemeApplied) {
    initialThemeApplied = true;
    applyThemeProgressNow(t, customBgColor, customSidebarColor, sidebarTransparent, resolvedCtx);
    return;
  }
  pendingThemeArgs = [t, customBgColor, customSidebarColor, sidebarTransparent, resolvedCtx];
  if (!applyRafId) {
    applyRafId = requestAnimationFrame(() => {
      applyRafId = 0;
      if (pendingThemeArgs) {
        applyThemeProgressNow(...pendingThemeArgs);
        pendingThemeArgs = null;
      }
    });
  }
}

let saveTimer: ReturnType<typeof setTimeout> | null = null;
let lastThemeKey = '';
let suppressNextPersist = false;
let initialSubFired = false;

export function reloadAppearanceFromStorage(): void {
  if (typeof localStorage === 'undefined') return;
  try {
    const raw = localStorage.getItem(STORAGE_KEY);
    if (!raw) return;
    const next = parseStoredAppearance(raw);
    if (!next) return;
    const cur = get(appearance);
    if (JSON.stringify(cur) === JSON.stringify(next)) return;
    if (saveTimer) {
      clearTimeout(saveTimer);
      saveTimer = null;
    }
    suppressNextPersist = true;
    appearance.set(next);
    suppressNextPersist = false;
  } catch {}
}

if (typeof window !== 'undefined') {
  window.addEventListener('storage', e => {
    if (e.key === STORAGE_KEY) {
      reloadAppearanceFromStorage();
    }
  });
}

appearance.subscribe(cfg => {
  if (!initialSubFired) {
    initialSubFired = true;
  } else if (!suppressNextPersist && typeof localStorage !== 'undefined') {
    if (saveTimer) clearTimeout(saveTimer);
    saveTimer = setTimeout(() => {
      try {
        const serialized = JSON.stringify(cfg);
        if (serialized.length < 2 * 1024 * 1024) {
          localStorage.setItem(STORAGE_KEY, serialized);
        } else {
          const safeCfg = { ...cfg, bgPhoto: null };
          localStorage.setItem(STORAGE_KEY, JSON.stringify(safeCfg));
        }
      } catch (e) {
        console.warn('Failed to save appearance to localStorage', e);
      }
      saveTimer = null;
    }, 120);
  }

  const photoSig = cfg.bgPhoto ? `${cfg.bgPhoto.length}:${cfg.bgPhoto.slice(-24)}` : 'none';
  const themeKey = `${cfg.theme}|${cfg.bgColor}|${cfg.sidebarColor}|${cfg.sidebarTransparent ?? true}|${cfg.bgType}|${photoSig}|${cfg.photoBrightness ?? 50}|${cfg.bgFullWindow ?? false}|${cfg.frameOpacity ?? 30}|${cfg.frameBlur ?? 80}|${cfg.transparentOpacity ?? 30}|${cfg.transparentBlur ?? true}`;
  if (themeKey !== lastThemeKey) {
    lastThemeKey = themeKey;
    const isDark = cfg.theme === 'dark';
    applyThemeProgress(
      isDark ? 1 : 0,
      cfg.bgColor,
      cfg.sidebarColor,
      cfg.sidebarTransparent ?? true,
      {
        bgType: cfg.bgType,
        bgPhoto: cfg.bgPhoto,
        photoBrightness: cfg.photoBrightness ?? 50,
        bgFullWindow: cfg.bgFullWindow ?? false,
        frameOpacity: cfg.frameOpacity ?? 30,
        frameBlur: cfg.frameBlur ?? 80,
        transparentOpacity: cfg.transparentOpacity ?? 30,
        transparentBlur: cfg.transparentBlur ?? true,
      },
    );
  }
});