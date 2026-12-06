<script lang="ts">
  import { onMount } from 'svelte';
  import { IS_LINUX } from '../../utils/platform';
  import {
    appearance,
    applyThemeProgress,
    getAdaptiveContext,
    type AppearanceConfig,
    type BgType,
    type EffectBgType,
  } from '../../stores/appearance';

  const isDark = $derived($appearance.theme === 'dark');
  let thumbX = $state(0);
  let isDragging = $state(false);
  let isDeforming = $state(false);
  let hasDragged = false;
  let dragStartX = 0;
  let dragStartThumbX = 0;
  let trackEl = $state<HTMLElement | null>(null);

  const TRACK_PADDING = 3;
  const THUMB_W = 38;
  const TRACK_W = 82;
  const MAX_X = TRACK_W - THUMB_W - TRACK_PADDING * 2;

  $effect(() => {
    if (!isDragging) {
      thumbX = $appearance.theme === 'dark' ? MAX_X : 0;
    }
  });

  function onPointerDown(e: PointerEvent) {
    if (!trackEl) return;
    try {
      trackEl.setPointerCapture(e.pointerId);
    } catch {}
    isDragging = true;
    hasDragged = false;
    isDeforming = true;
    dragStartX = e.clientX;
    dragStartThumbX = thumbX;
  }

  function onPointerMove(e: PointerEvent) {
    if (!isDragging) return;
    const delta = e.clientX - dragStartX;
    if (Math.abs(delta) > 3) {
      hasDragged = true;
    }
    const nextX = Math.max(0, Math.min(MAX_X, dragStartThumbX + delta));
    thumbX = nextX;
    const progress = thumbX / MAX_X;
    applyThemeProgress(
      progress,
      $appearance.bgColor,
      $appearance.sidebarColor,
      $appearance.sidebarTransparent,
      getAdaptiveContext($appearance),
    );
  }

  function onPointerUp(e: PointerEvent) {
    if (!isDragging) return;
    isDragging = false;
    isDeforming = false;
    try {
      trackEl?.releasePointerCapture(e.pointerId);
    } catch {}

    if (hasDragged) {
      const progress = thumbX / MAX_X;
      const targetTheme: 'dark' | 'light' = progress > 0.5 ? 'dark' : 'light';
      setTheme(targetTheme, progress);
    } else {
      if (trackEl) {
        const rect = trackEl.getBoundingClientRect();
        const clickX = e.clientX - rect.left;
        const targetTheme: 'dark' | 'light' = clickX > rect.width / 2 ? 'dark' : 'light';
        setTheme(targetTheme);
      } else {
        toggleTheme();
      }
    }
  }

  let setThemeTimer: ReturnType<typeof setTimeout> | null = null;
  let themeAnimRaf: number | null = null;

  function setTheme(t: 'dark' | 'light', startProgress?: number) {
    if (themeAnimRaf !== null) {
      cancelAnimationFrame(themeAnimRaf);
      themeAnimRaf = null;
    }
    const targetProgress = t === 'dark' ? 1 : 0;
    const fromProgress = startProgress ?? ($appearance.theme === 'dark' ? 1 : 0);

    isDeforming = true;
    thumbX = t === 'dark' ? MAX_X : 0;
    appearance.update(a => ({ ...a, theme: t }));

    const cfg = $appearance;
    const ctx = getAdaptiveContext(cfg);

    if (Math.abs(targetProgress - fromProgress) > 0.01) {
      const duration = 260;
      const startTime = performance.now();
      const step = (now: number) => {
        const raw = Math.min(1, (now - startTime) / duration);
        const eased = 1 - Math.pow(1 - raw, 3);
        const cur = fromProgress + (targetProgress - fromProgress) * eased;
        applyThemeProgress(cur, cfg.bgColor, cfg.sidebarColor, cfg.sidebarTransparent, ctx);
        if (raw < 1) {
          themeAnimRaf = requestAnimationFrame(step);
        } else {
          themeAnimRaf = null;
        }
      };
      themeAnimRaf = requestAnimationFrame(step);
    } else {
      applyThemeProgress(targetProgress, cfg.bgColor, cfg.sidebarColor, cfg.sidebarTransparent, ctx);
    }

    if (setThemeTimer) clearTimeout(setThemeTimer);
    setThemeTimer = setTimeout(() => {
      setThemeTimer = null;
      isDeforming = false;
    }, 450);
  }

  function toggleTheme() {
    setTheme($appearance.theme === 'dark' ? 'light' : 'dark');
  }

  const BG_MODES: { id: BgType; label: string }[] = [
    { id: 'color', label: 'Color' },
    { id: 'photo', label: 'Photo' },
    ...(IS_LINUX ? [] : [{ id: 'transparent' as BgType, label: 'Transparent' }]),
    { id: 'grid', label: 'Grid' },
    { id: 'horizon', label: 'Horizon' },
    { id: 'rays', label: 'Rays' },
    { id: 'mesh', label: 'Mesh' },
    { id: 'topo', label: 'Topo' },
    { id: 'silk', label: 'Silk' },
    { id: 'dust', label: 'Dust' },
  ];

  const EFFECT_META: Record<
    EffectBgType,
    {
      colorKey:
        | 'gridColor'
        | 'horizonColor'
        | 'raysColor'
        | 'meshColor'
        | 'topoColor'
        | 'silkColor'
        | 'dustColor';
      defaultHex: string;
      title: string;
      subtitle: string;
    }
  > = {
    grid: {
      colorKey: 'gridColor',
      defaultHex: '#D97736',
      title: 'Grid Color',
      subtitle: 'Shimmering rounded squares fading smoothly toward center',
    },
    horizon: {
      colorKey: 'horizonColor',
      defaultHex: '#737373',
      title: 'Horizon Color',
      subtitle: 'Smooth arched glow rising from bottom into canvas',
    },
    rays: {
      colorKey: 'raysColor',
      defaultHex: '#6366F1',
      title: 'Rays Color',
      subtitle: 'Soft volumetric light beams streaming gently from top',
    },
    mesh: {
      colorKey: 'meshColor',
      defaultHex: '#8B5CF6',
      title: 'Mesh Color',
      subtitle: 'Living multi-tone aurora clouds drifting softly across edges',
    },
    topo: {
      colorKey: 'topoColor',
      defaultHex: '#14B8A6',
      title: 'Topo Color',
      subtitle: 'Flowing minimalist topographic elevation contours',
    },
    silk: {
      colorKey: 'silkColor',
      defaultHex: '#EC4899',
      title: 'Silk Color',
      subtitle: 'Luminous liquid-silk waves gliding smoothly across canvas',
    },
    dust: {
      colorKey: 'dustColor',
      defaultHex: '#F59E0B',
      title: 'Dust Color',
      subtitle: 'Atmospheric drifting micro-particles with subtle bokeh depth',
    },
  };

  let bgModeDropdownOpen = $state(false);
  let bgModeWrapEl = $state<HTMLElement | null>(null);
  let tabOverflowReady = $state(true);
  let tabOverflowTimer: ReturnType<typeof setTimeout> | null = null;

  let isEffectMode = $derived(
    $appearance.bgType !== 'color' &&
      $appearance.bgType !== 'photo' &&
      $appearance.bgType !== 'transparent',
  );
  let activeEffectType = $derived<EffectBgType>(
    isEffectMode ? ($appearance.bgType as EffectBgType) : 'horizon',
  );
  let activeEffectMeta = $derived(EFFECT_META[activeEffectType]);
  let activeBgModeLabel = $derived(
    BG_MODES.find(m => m.id === $appearance.bgType)?.label ?? 'Color',
  );

  function toggleBgModeDropdown(e: MouseEvent) {
    e.stopPropagation();
    bgPickerOpen = false;
    sbPickerOpen = false;
    effectDropdownOpen = false;
    effectCustomOpen = false;
    bgModeDropdownOpen = !bgModeDropdownOpen;
  }

  function selectBgMode(modeId: BgType) {
    bgModeDropdownOpen = false;
    bgPickerOpen = false;
    effectDropdownOpen = false;
    effectCustomOpen = false;

    if ($appearance.bgType === modeId) return;

    if (effectAnimRaf !== null) {
      cancelAnimationFrame(effectAnimRaf);
      effectAnimRaf = null;
    }

    const prevWasEffect =
      $appearance.bgType !== 'color' &&
      $appearance.bgType !== 'photo' &&
      $appearance.bgType !== 'transparent';
    const nextIsEffect = modeId !== 'color' && modeId !== 'photo' && modeId !== 'transparent';

    if (!(prevWasEffect && nextIsEffect)) {
      if (tabOverflowTimer) {
        clearTimeout(tabOverflowTimer);
        tabOverflowTimer = null;
      }
      tabOverflowReady = false;
      tabOverflowTimer = setTimeout(() => {
        tabOverflowReady = true;
        tabOverflowTimer = null;
      }, 440);
    } else {
      tabOverflowReady = true;
    }

    appearance.update(a => ({ ...a, bgType: modeId }));
  }

  let sbRowOverflowVisible = $state(!($appearance.sidebarTransparent ?? true));
  let sbRowTimer: ReturnType<typeof setTimeout> | null = null;
  let sbStretchTimer: ReturnType<typeof setTimeout> | null = null;
  let sbThumbStretching = $state(false);

  let fwStretchTimer: ReturnType<typeof setTimeout> | null = null;
  let fwThumbStretching = $state(false);

  function toggleBgFullWindow() {
    const next = !($appearance.bgFullWindow ?? false);
    if (fwStretchTimer) {
      clearTimeout(fwStretchTimer);
      fwStretchTimer = null;
    }
    fwThumbStretching = true;
    fwStretchTimer = setTimeout(() => {
      fwThumbStretching = false;
      fwStretchTimer = null;
    }, 360);
    appearance.update(a => ({ ...a, bgFullWindow: next }));
  }

  function toggleSidebarTransparent() {
    const next = !($appearance.sidebarTransparent ?? true);
    if (sbRowTimer) {
      clearTimeout(sbRowTimer);
      sbRowTimer = null;
    }
    if (sbStretchTimer) {
      clearTimeout(sbStretchTimer);
      sbStretchTimer = null;
    }

    sbRowOverflowVisible = false;
    if (next) {
      sbPickerOpen = false;
    } else {
      frameSettingsOpen = false;
    }

    sbThumbStretching = true;
    sbStretchTimer = setTimeout(() => {
      sbThumbStretching = false;
      sbStretchTimer = null;
    }, 360);

    appearance.update(a => ({ ...a, sidebarTransparent: next }));

    if (!next) {
      sbRowTimer = setTimeout(() => {
        if (!($appearance.sidebarTransparent ?? true)) {
          sbRowOverflowVisible = true;
        }
        sbRowTimer = null;
      }, 460);
    }
  }

  function hsvToRgb(h: number, s: number, v: number): [number, number, number] {
    const c = v * s;
    const x = c * (1 - Math.abs(((h / 60) % 2) - 1));
    const m = v - c;
    let [r, g, b] = [0, 0, 0];
    if (h >= 0 && h < 60) [r, g, b] = [c, x, 0];
    else if (h >= 60 && h < 120) [r, g, b] = [x, c, 0];
    else if (h >= 120 && h < 180) [r, g, b] = [0, c, x];
    else if (h >= 180 && h < 240) [r, g, b] = [0, x, c];
    else if (h >= 240 && h < 300) [r, g, b] = [x, 0, c];
    else [r, g, b] = [c, 0, x];
    return [Math.round((r + m) * 255), Math.round((g + m) * 255), Math.round((b + m) * 255)];
  }

  function rgbToHex(r: number, g: number, b: number): string {
    return (
      '#' +
      [r, g, b]
        .map(x => x.toString(16).padStart(2, '0'))
        .join('')
        .toUpperCase()
    );
  }

  function parseHexToHsv(hex: string): { h: number; s: number; v: number } {
    let c = hex.replace('#', '');
    if (c.length === 3) c = c.split('').map(x => x + x).join('');
    if (c.length !== 6) return { h: 0, s: 0, v: 0.08 };
    const num = parseInt(c, 16);
    if (isNaN(num)) return { h: 0, s: 0, v: 0.08 };
    const r = ((num >> 16) & 255) / 255;
    const g = ((num >> 8) & 255) / 255;
    const b = (num & 255) / 255;

    const max = Math.max(r, g, b);
    const min = Math.min(r, g, b);
    const d = max - min;
    const val = max;
    const sat = max === 0 ? 0 : d / max;
    let hue = 0;
    if (max === min) {
      hue = 0;
    } else {
      switch (max) {
        case r:
          hue = (g - b) / d + (g < b ? 6 : 0);
          break;
        case g:
          hue = (b - r) / d + 2;
          break;
        case b:
          hue = (r - g) / d + 4;
          break;
      }
      hue = Math.round(hue * 60) % 360;
    }
    return { h: hue, s: sat, v: val };
  }

  let bgPickerOpen = $state(false);
  let bgPopoverEl = $state<HTMLElement | null>(null);
  let bgHue = $state(0);
  let bgSat = $state(0);
  let bgVal = $state(0.08);
  let bgHexInput = $state($appearance.bgColor || '#161616');
  let bgAnimRaf: number | null = null;

  function syncBgHex(hex: string) {
    if (bgAnimRaf !== null) {
      cancelAnimationFrame(bgAnimRaf);
      bgAnimRaf = null;
    }
    bgHexInput = hex;
    const hsv = parseHexToHsv(hex);
    bgHue = hsv.h;
    bgSat = hsv.s;
    bgVal = hsv.v;
    appearance.update(a => ({ ...a, bgColor: hex, bgType: 'color' }));
    applyThemeProgress($appearance.theme === 'dark' ? 1 : 0, hex, $appearance.sidebarColor, $appearance.sidebarTransparent);
  }

  function smoothSelectBgPreset(targetHex: string) {
    if (bgAnimRaf !== null) {
      cancelAnimationFrame(bgAnimRaf);
      bgAnimRaf = null;
    }
    syncBgHex(targetHex);
  }

  function onBgSatValPointer(e: PointerEvent, areaEl: HTMLElement) {
    const rect = areaEl.getBoundingClientRect();
    const x = Math.max(0, Math.min(rect.width, e.clientX - rect.left));
    const y = Math.max(0, Math.min(rect.height, e.clientY - rect.top));

    bgSat = x / rect.width;
    bgVal = 1 - y / rect.height;

    const [r, g, b] = hsvToRgb(bgHue, bgSat, bgVal);
    const hex = rgbToHex(r, g, b);
    bgHexInput = hex;
    appearance.update(a => ({ ...a, bgColor: hex, bgType: 'color' }));
    applyThemeProgress($appearance.theme === 'dark' ? 1 : 0, hex, $appearance.sidebarColor, $appearance.sidebarTransparent);
  }

  function onBgHuePointer(e: PointerEvent, hueEl: HTMLElement) {
    const rect = hueEl.getBoundingClientRect();
    const x = Math.max(0, Math.min(rect.width, e.clientX - rect.left));
    bgHue = Math.round((x / rect.width) * 360) % 360;

    const [r, g, b] = hsvToRgb(bgHue, bgSat, bgVal);
    const hex = rgbToHex(r, g, b);
    bgHexInput = hex;
    appearance.update(a => ({ ...a, bgColor: hex, bgType: 'color' }));
    applyThemeProgress($appearance.theme === 'dark' ? 1 : 0, hex, $appearance.sidebarColor, $appearance.sidebarTransparent);
  }

  const BG_PRESETS = [
    '#080808',
    '#101010',
    '#141414',
    '#1C1C1C',
    '#242424',
    '#F4F4F4',
    '#FFFFFF',
  ];

  let sbPickerOpen = $state(false);
  let sbPopoverEl = $state<HTMLElement | null>(null);
  let sbHue = $state(0);
  let sbSat = $state(0);
  let sbVal = $state(0.08);
  let sbHexInput = $state($appearance.sidebarColor || '#141414');
  let sbAnimRaf: number | null = null;

  function syncSbHex(hex: string) {
    if (sbAnimRaf !== null) {
      cancelAnimationFrame(sbAnimRaf);
      sbAnimRaf = null;
    }
    const upperHex = hex.toUpperCase();
    sbHexInput = upperHex;
    const hsv = parseHexToHsv(upperHex);
    sbHue = hsv.h;
    sbSat = hsv.s;
    sbVal = hsv.v;
    appearance.update(a => ({ ...a, sidebarColor: upperHex }));
    applyThemeProgress($appearance.theme === 'dark' ? 1 : 0, $appearance.bgColor, upperHex, $appearance.sidebarTransparent);
  }

  function smoothSelectSbPreset(targetHex: string) {
    if (sbAnimRaf !== null) {
      cancelAnimationFrame(sbAnimRaf);
      sbAnimRaf = null;
    }
    syncSbHex(targetHex);
  }

  function onSbSatValPointer(e: PointerEvent, areaEl: HTMLElement) {
    const rect = areaEl.getBoundingClientRect();
    const x = Math.max(0, Math.min(rect.width, e.clientX - rect.left));
    const y = Math.max(0, Math.min(rect.height, e.clientY - rect.top));

    sbSat = x / rect.width;
    sbVal = 1 - y / rect.height;

    const [r, g, b] = hsvToRgb(sbHue, sbSat, sbVal);
    const hex = rgbToHex(r, g, b);
    sbHexInput = hex;
    appearance.update(a => ({ ...a, sidebarColor: hex }));
    applyThemeProgress($appearance.theme === 'dark' ? 1 : 0, $appearance.bgColor, hex, $appearance.sidebarTransparent);
  }

  function onSbHuePointer(e: PointerEvent, hueEl: HTMLElement) {
    const rect = hueEl.getBoundingClientRect();
    const x = Math.max(0, Math.min(rect.width, e.clientX - rect.left));
    sbHue = Math.round((x / rect.width) * 360) % 360;

    const [r, g, b] = hsvToRgb(sbHue, sbSat, sbVal);
    const hex = rgbToHex(r, g, b);
    sbHexInput = hex;
    appearance.update(a => ({ ...a, sidebarColor: hex }));
    applyThemeProgress($appearance.theme === 'dark' ? 1 : 0, $appearance.bgColor, hex, $appearance.sidebarTransparent);
  }

  const SB_PRESETS = [
    '#141414',
    '#080808',
    '#1C1C1C',
    '#242424',
    '#EAEAEA',
    '#FFFFFF',
    '#FF0000',
  ];

  const GRID_DROPDOWN_COLORS = [
    { name: 'Red', hex: '#EF4444' },
    { name: 'Orange', hex: '#F97316' },
    { name: 'Yellow', hex: '#F59E0B' },
    { name: 'Green', hex: '#22C55E' },
    { name: 'Teal', hex: '#14B8A6' },
    { name: 'Blue', hex: '#3B82F6' },
    { name: 'Indigo', hex: '#6366F1' },
    { name: 'Violet', hex: '#8B5CF6' },
    { name: 'Pink', hex: '#EC4899' },
    { name: 'Gray', hex: '#737373' },
  ] as const;

  const EFFECT_PRESETS = [
    '#3B82F6',
    '#14B8A6',
    '#8B5CF6',
    '#EC4899',
    '#F97316',
    '#EF4444',
    '#EAEAEA',
  ];

  let effectDropdownOpen = $state(false);
  let effectCustomOpen = $state(false);
  let effectDropdownWrapEl = $state<HTMLElement | null>(null);

  let effectHue = $state(0);
  let effectSat = $state(0);
  let effectVal = $state(0.45);
  let effectHexInput = $state('#737373');
  let effectAnimRaf: number | null = null;

  let storeEffectHex = $derived(
    ($appearance[activeEffectMeta.colorKey] || activeEffectMeta.defaultHex).toUpperCase(),
  );

  $effect(() => {
    const storeHex = storeEffectHex;
    if (effectAnimRaf === null && effectHexInput.toUpperCase() !== storeHex) {
      effectHexInput = storeHex;
      const hsv = parseHexToHsv(storeHex);
      effectHue = hsv.h;
      effectSat = hsv.s;
      effectVal = hsv.v;
    }
  });

  let activeEffectHex = $derived((effectHexInput || storeEffectHex).toUpperCase());

  let activeEffectColorLabel = $derived.by(() => {
    const match = GRID_DROPDOWN_COLORS.find(c => c.hex.toUpperCase() === activeEffectHex);
    if (match) return match.name;
    if (activeEffectHex === '#D97736') return 'Orange';
    if (activeEffectHex === '#10B981') return 'Green';
    if (activeEffectHex === '#A855F7') return 'Violet';
    if (activeEffectHex === '#FFFFFF' || activeEffectHex === '#EAEAEA') return 'White';
    return 'Custom';
  });

  function selectEffectDropdownColor(hex: string) {
    smoothSelectEffectPreset(hex);
    effectCustomOpen = false;
    effectDropdownOpen = false;
  }

  function toggleEffectDropdown(e: MouseEvent) {
    e.stopPropagation();
    tabOverflowReady = true;
    bgModeDropdownOpen = false;
    bgPickerOpen = false;
    sbPickerOpen = false;
    effectDropdownOpen = !effectDropdownOpen;
    if (!effectDropdownOpen) {
      effectCustomOpen = false;
    }
  }

  function syncEffectHex(hex: string) {
    if (effectAnimRaf !== null) {
      cancelAnimationFrame(effectAnimRaf);
      effectAnimRaf = null;
    }
    const upperHex = hex.toUpperCase();
    const colorKey = activeEffectMeta.colorKey;
    effectHexInput = upperHex;
    const hsv = parseHexToHsv(upperHex);
    effectHue = hsv.h;
    effectSat = hsv.s;
    effectVal = hsv.v;
    appearance.update(a => ({ ...a, [colorKey]: upperHex }));
  }

  function smoothSelectEffectPreset(targetHex: string) {
    if (effectAnimRaf !== null) {
      cancelAnimationFrame(effectAnimRaf);
      effectAnimRaf = null;
    }
    syncEffectHex(targetHex);
  }

  function onEffectSatValPointer(e: PointerEvent, areaEl: HTMLElement) {
    const rect = areaEl.getBoundingClientRect();
    const x = Math.max(0, Math.min(rect.width, e.clientX - rect.left));
    const y = Math.max(0, Math.min(rect.height, e.clientY - rect.top));

    effectSat = x / rect.width;
    effectVal = 1 - y / rect.height;

    const [r, g, b] = hsvToRgb(effectHue, effectSat, effectVal);
    const hex = rgbToHex(r, g, b);
    const colorKey = activeEffectMeta.colorKey;
    effectHexInput = hex;
    appearance.update(a => ({ ...a, [colorKey]: hex }));
  }

  function onEffectHuePointer(e: PointerEvent, hueEl: HTMLElement) {
    const rect = hueEl.getBoundingClientRect();
    const x = Math.max(0, Math.min(rect.width, e.clientX - rect.left));
    effectHue = Math.round((x / rect.width) * 360) % 360;

    const [r, g, b] = hsvToRgb(effectHue, effectSat, effectVal);
    const hex = rgbToHex(r, g, b);
    const colorKey = activeEffectMeta.colorKey;
    effectHexInput = hex;
    appearance.update(a => ({ ...a, [colorKey]: hex }));
  }

  let fileInputEl = $state<HTMLInputElement | null>(null);
  let photoSettingsOpen = $state(false);
  let draggingPhotoSlider = $state<'brightness' | 'pixelation' | null>(null);

  let photoBrightness = $derived($appearance.photoBrightness ?? 50);
  let photoPixelation = $derived($appearance.photoPixelation ?? 50);

  let frameSettingsOpen = $state(false);
  let draggingFrameSlider = $state<'opacity' | 'blur' | null>(null);

  let frameOpacity = $derived($appearance.frameOpacity ?? 30);
  let frameBlur = $derived($appearance.frameBlur ?? 80);

  let transSettingsOpen = $state(false);
  let draggingTransSlider = $state<'opacity' | null>(null);
  let transStretchTimer: ReturnType<typeof setTimeout> | null = null;
  let transThumbStretching = $state(false);

  let transparentOpacity = $derived($appearance.transparentOpacity ?? 30);
  let transparentBlur = $derived($appearance.transparentBlur ?? true);

  function setTransparentOpacity(val: number) {
    const clamped = Math.max(0, Math.min(100, Math.round(val)));
    appearance.update(a => ({ ...a, transparentOpacity: clamped }));
  }

  function toggleTransparentBlur() {
    const next = !($appearance.transparentBlur ?? true);
    if (transStretchTimer) {
      clearTimeout(transStretchTimer);
      transStretchTimer = null;
    }
    transThumbStretching = true;
    transStretchTimer = setTimeout(() => {
      transThumbStretching = false;
      transStretchTimer = null;
    }, 360);
    appearance.update(a => ({ ...a, transparentBlur: next }));
  }

  function setFrameOpacity(val: number) {
    const clamped = Math.max(0, Math.min(100, Math.round(val)));
    appearance.update(a => ({ ...a, frameOpacity: clamped }));
  }

  function setFrameBlur(val: number) {
    const clamped = Math.max(0, Math.min(100, Math.round(val)));
    appearance.update(a => ({ ...a, frameBlur: clamped }));
  }

  function setPhotoBrightness(val: number) {
    const clamped = Math.max(0, Math.min(100, Math.round(val)));
    appearance.update(a => ({ ...a, photoBrightness: clamped }));
  }

  function setPhotoPixelation(val: number) {
    const clamped = Math.max(0, Math.min(100, Math.round(val)));
    appearance.update(a => ({ ...a, photoPixelation: clamped }));
  }

  function updatePhotoSlider(
    e: PointerEvent,
    track: HTMLElement,
    min: number,
    max: number,
    apply: (v: number) => void
  ) {
    const rect = track.getBoundingClientRect();
    const ratio = Math.max(0, Math.min(1, (e.clientX - rect.left) / rect.width));
    apply(min + ratio * (max - min));
  }

  function selectWallpaper() {
    if (fileInputEl) {
      fileInputEl.value = '';
      fileInputEl.click();
    }
  }

  function onFileInputChange(e: Event) {
    const target = e.target as HTMLInputElement;
    const file = target.files?.[0];
    if (!file) return;

    const reader = new FileReader();
    reader.onload = evt => {
      const result = evt.target?.result as string;
      if (!result) return;

      const img = new Image();
      img.onload = () => {
        const MAX_DIM = 2560;
        let w = img.width;
        let h = img.height;
        if (w > MAX_DIM || h > MAX_DIM) {
          if (w > h) {
            h = Math.round((h * MAX_DIM) / w);
            w = MAX_DIM;
          } else {
            w = Math.round((w * MAX_DIM) / h);
            h = MAX_DIM;
          }
          const oc = document.createElement('canvas');
          oc.width = w;
          oc.height = h;
          const octx = oc.getContext('2d');
          if (octx) {
            octx.drawImage(img, 0, 0, w, h);
            const compressed = oc.toDataURL('image/webp', 0.9);
            appearance.update(a => ({ ...a, bgType: 'photo', bgPhoto: compressed }));
            return;
          }
        }
        appearance.update(a => ({ ...a, bgType: 'photo', bgPhoto: result }));
      };
      img.src = result;
    };
    reader.readAsDataURL(file);
  }

  function removeWallpaper() {
    photoSettingsOpen = false;
    selectBgMode('color');
    appearance.update(a => ({ ...a, bgType: 'color', bgPhoto: null }));
  }

  function handleGlobalPointerDown(e: PointerEvent) {
    const target = e.target as Node | null;
    if (bgModeDropdownOpen && bgModeWrapEl && !bgModeWrapEl.contains(target)) {
      bgModeDropdownOpen = false;
    }
    if (effectDropdownOpen && effectDropdownWrapEl && !effectDropdownWrapEl.contains(target)) {
      effectCustomOpen = false;
      effectDropdownOpen = false;
    }
    if (bgPickerOpen && bgPopoverEl && !bgPopoverEl.contains(target)) {
      bgPickerOpen = false;
    }
    if (sbPickerOpen && sbPopoverEl && !sbPopoverEl.contains(target)) {
      sbPickerOpen = false;
    }
  }

  function handleGlobalKeyDown(e: KeyboardEvent) {
    if (e.key === 'Escape') {
      bgModeDropdownOpen = false;
      effectCustomOpen = false;
      effectDropdownOpen = false;
      sbPickerOpen = false;
      bgPickerOpen = false;
    }
  }

  onMount(() => {
    const bgHsv = parseHexToHsv($appearance.bgColor || '#080808');
    bgHue = bgHsv.h;
    bgSat = bgHsv.s;
    bgVal = bgHsv.v;

    const sbHsv = parseHexToHsv($appearance.sidebarColor || '#141414');
    sbHue = sbHsv.h;
    sbSat = sbHsv.s;
    sbVal = sbHsv.v;

    const effectHsv = parseHexToHsv(storeEffectHex);
    effectHexInput = storeEffectHex;
    effectHue = effectHsv.h;
    effectSat = effectHsv.s;
    effectVal = effectHsv.v;

    return () => {
      if (setThemeTimer) clearTimeout(setThemeTimer);
      if (sbRowTimer) clearTimeout(sbRowTimer);
      if (sbStretchTimer) clearTimeout(sbStretchTimer);
      if (fwStretchTimer) clearTimeout(fwStretchTimer);
      if (transStretchTimer) clearTimeout(transStretchTimer);
      if (tabOverflowTimer) clearTimeout(tabOverflowTimer);
      if (bgAnimRaf !== null) cancelAnimationFrame(bgAnimRaf);
      if (sbAnimRaf !== null) cancelAnimationFrame(sbAnimRaf);
      if (effectAnimRaf !== null) cancelAnimationFrame(effectAnimRaf);
    };
  });
</script>

<svelte:window onpointerdown={handleGlobalPointerDown} onkeydown={handleGlobalKeyDown} />

<svg class="goo-svg-defs" aria-hidden="true">
  <defs>
    <filter
      id="grid-color-goo"
      x="-25%"
      y="-25%"
      width="150%"
      height="150%"
      color-interpolation-filters="sRGB"
    >
      <feGaussianBlur in="SourceGraphic" stdDeviation="7.5" result="blur" />
      <feColorMatrix
        in="blur"
        mode="matrix"
        values="1 0 0 0 0  0 1 0 0 0  0 0 1 0 0  0 0 0 24 -10"
        result="goo"
      />
    </filter>
  </defs>
</svg>

<div class="appearance-container">
  <section class="card-panel">
    <div class="card-row">
      <div class="row-info">
        <span class="row-label">Theme</span>
        <span class="row-sublabel">Light or dark interface mode</span>
      </div>

      <div
        class="theme-capsule"
        bind:this={trackEl}
        onpointerdown={onPointerDown}
        onpointermove={onPointerMove}
        onpointerup={onPointerUp}
        role="button"
        tabindex="0"
        aria-label="Toggle light and dark theme"
      >
        <div
          class="capsule-thumb"
          class:deforming={isDeforming}
          class:dragging={isDragging}
          style="transform: translate3d({thumbX}px, 0, 0) scaleX({isDeforming ? 1.15 : 1});"
        ></div>

        <div class="capsule-icon sun-icon" class:active={!isDark && !isDragging}>
          <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
            <circle cx="12" cy="12" r="4"></circle>
            <path d="M12 2v2"></path>
            <path d="M12 20v2"></path>
            <path d="M4.93 4.93l1.41 1.41"></path>
            <path d="M17.66 17.66l1.41 1.41"></path>
            <path d="M2 12h2"></path>
            <path d="M20 12h2"></path>
            <path d="M6.34 17.66l-1.41 1.41"></path>
            <path d="M19.07 4.93l-1.41 1.41"></path>
          </svg>
        </div>

        <div class="capsule-icon moon-icon" class:active={isDark && !isDragging}>
          <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
            <path d="M12 3a6 6 0 0 0 9 9 9 9 0 1 1-9-9Z"></path>
          </svg>
        </div>
      </div>
    </div>
  </section>

  <section
    class="card-panel"
    class:is-elevated={bgModeDropdownOpen || effectDropdownOpen || bgPickerOpen}
  >
    <div class="card-row bg-top-row" class:is-elevated={bgModeDropdownOpen}>
      <div class="row-info">
        <span class="row-label">Background</span>
        <span class="row-sublabel">Choose canvas style: solid color, photo, or live ambient effect</span>
      </div>

      <div class="bg-mode-controls">
        <div
          class="bg-mode-dropdown"
          class:is-open={bgModeDropdownOpen}
          bind:this={bgModeWrapEl}
        >
          <div class="bm-goo-shadow-wrap" aria-hidden="true">
            <div class="bm-goo-layer">
              <div class="bm-pill-bg"></div>
              <div class="bm-panel-bg"></div>
            </div>
          </div>

          <button
            type="button"
            class="bm-pill-btn"
            aria-expanded={bgModeDropdownOpen}
            aria-haspopup="listbox"
            onclick={toggleBgModeDropdown}
          >
            <span class="bm-pill-label">{activeBgModeLabel}</span>
            <svg
              class="bm-pill-chevron"
              width="14"
              height="14"
              viewBox="0 0 24 24"
              fill="none"
              stroke="currentColor"
              stroke-width="2.1"
              stroke-linecap="round"
              stroke-linejoin="round"
            >
              <polyline points="6 9 12 15 18 9"></polyline>
            </svg>
          </button>

          <div
            class="bm-panel"
            role="listbox"
            aria-label="Background styles"
            aria-hidden={!bgModeDropdownOpen}
            inert={!bgModeDropdownOpen}
          >
            <div class="bm-list">
              {#each BG_MODES as modeItem}
                <button
                  type="button"
                  role="option"
                  aria-selected={$appearance.bgType === modeItem.id}
                  class="bm-option"
                  class:selected={$appearance.bgType === modeItem.id}
                  onclick={() => selectBgMode(modeItem.id)}
                >
                  {modeItem.label}
                </button>
              {/each}
            </div>
          </div>
        </div>
      </div>
    </div>

    <div
      class="tab-collapse"
      class:open={$appearance.bgType === 'color'}
      class:allow-overflow={$appearance.bgType === 'color' && tabOverflowReady}
      class:is-elevated={bgPickerOpen}
      inert={$appearance.bgType !== 'color'}
    >
      <div class="tab-collapse-inner">
        <div class="card-row sub-row bg-sub-row">
          <div class="row-info">
            <span class="row-label">Color Tone</span>
            <span class="row-sublabel">Base canvas shade for interface background</span>
          </div>

          <div
            class="color-picker-wrap"
            class:is-open={bgPickerOpen}
            bind:this={bgPopoverEl}
          >
            <div class="cp-goo-shadow-wrap" aria-hidden="true">
              <div class="cp-goo-layer">
                <div class="cp-pill-bg"></div>
                <div class="cp-popover-bg"></div>
              </div>
            </div>

            <button
              type="button"
              class="color-pill-btn cp-pill-trigger"
              aria-expanded={bgPickerOpen}
              onclick={e => {
                e.stopPropagation();
                tabOverflowReady = true;
                sbPickerOpen = false;
                bgModeDropdownOpen = false;
                effectDropdownOpen = false;
                effectCustomOpen = false;
                bgPickerOpen = !bgPickerOpen;
              }}
            >
              <span class="color-swatch-circle" style="background-color: {$appearance.bgColor};"></span>
              <span class="color-hex-text">{$appearance.bgColor}</span>
            </button>

            <div
              class="color-popover cp-hsv-popover"
              class:is-open={bgPickerOpen}
              aria-hidden={!bgPickerOpen}
              inert={!bgPickerOpen}
              onclick={e => e.stopPropagation()}
            >
              <div
                class="sat-val-box"
                style="background-color: hsl({bgHue}, 100%, 50%);"
                onpointerdown={e => {
                  try { (e.target as HTMLElement).setPointerCapture(e.pointerId); } catch {}
                  onBgSatValPointer(e, e.currentTarget);
                }}
                onpointermove={e => {
                  if (e.buttons === 1) onBgSatValPointer(e, e.currentTarget);
                }}
              >
                <div class="sat-val-white"></div>
                <div class="sat-val-black"></div>
                <div
                  class="sat-val-cursor"
                  style="left: {bgSat * 100}%; top: {(1 - bgVal) * 100}%; background-color: {$appearance.bgColor};"
                ></div>
              </div>

              <div
                class="hue-slider-track"
                onpointerdown={e => {
                  try { (e.target as HTMLElement).setPointerCapture(e.pointerId); } catch {}
                  onBgHuePointer(e, e.currentTarget);
                }}
                onpointermove={e => {
                  if (e.buttons === 1) onBgHuePointer(e, e.currentTarget);
                }}
              >
                <div
                  class="hue-knob"
                  style="left: {(bgHue / 360) * 100}%; background-color: hsl({bgHue}, 100%, 50%);"
                ></div>
              </div>

              <div class="preset-row">
                {#each BG_PRESETS as p}
                  <button
                    type="button"
                    class="preset-dot"
                    style="background-color: {p};"
                    class:selected={$appearance.bgColor.toUpperCase() === p}
                    onclick={() => smoothSelectBgPreset(p)}
                    aria-label="Preset color {p}"
                  ></button>
                {/each}
              </div>

              <div class="hex-input-row">
                <span class="hex-prefix">#</span>
                <input
                  type="text"
                  class="hex-text-input"
                  value={bgHexInput.replace('#', '')}
                  maxlength="6"
                  oninput={e => {
                    const val = '#' + (e.target as HTMLInputElement).value;
                    if (/^#[0-9A-Fa-f]{6}$/.test(val)) {
                      syncBgHex(val);
                    }
                  }}
                  spellcheck="false"
                />
              </div>
            </div>
          </div>
        </div>
      </div>
    </div>

    <div
      class="tab-collapse"
      class:open={$appearance.bgType === 'photo'}
      inert={$appearance.bgType !== 'photo'}
    >
      <div class="tab-collapse-inner">
        <div class="card-row sub-row bg-sub-row">
          <div class="row-info">
            <span class="row-label">Wallpaper Photo</span>
            <span class="row-sublabel">Cover image with automatic retro-dither grid & bottom vignette</span>
          </div>

          <div class="wallpaper-actions">
            <input
              type="file"
              accept="image/png, image/jpeg, image/jpg, image/webp"
              bind:this={fileInputEl}
              onchange={onFileInputChange}
              style="display: none;"
            />

            <button type="button" class="select-photo-btn" onclick={selectWallpaper}>
              <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
                <path d="M4 20h16a2 2 0 0 0 2-2V8a2 2 0 0 0-2-2h-7.93a2 2 0 0 1-1.66-.9l-.82-1.2A2 2 0 0 0 7.93 3H4a2 2 0 0 0-2 2v13c0 1.1.9 2 2 2Z"></path>
              </svg>
              <span>{$appearance.bgPhoto ? 'Change Photo' : 'Choose Photo'}</span>
            </button>

            {#if $appearance.bgPhoto}
              <button
                type="button"
                class="remove-photo-icon-btn"
                onclick={removeWallpaper}
                aria-label="Remove photo"
                title="Remove photo"
              >
                <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round">
                  <path d="M18 6L6 18M6 6l12 12" />
                </svg>
              </button>
            {/if}
          </div>
        </div>

        <div class="photo-settings-wrap" class:open={photoSettingsOpen}>
          <button
            type="button"
            class="photo-settings-trigger"
            aria-expanded={photoSettingsOpen}
            onclick={() => (photoSettingsOpen = !photoSettingsOpen)}
          >
            <span class="photo-settings-title">Settings</span>
            <svg
              class="photo-settings-chevron"
              width="15"
              height="15"
              viewBox="0 0 24 24"
              fill="none"
              stroke="currentColor"
              stroke-width="2.1"
              stroke-linecap="round"
              stroke-linejoin="round"
            >
              <polyline points="6 9 12 15 18 9"></polyline>
            </svg>
          </button>

          <div class="photo-settings-collapse" class:open={photoSettingsOpen}>
            <div class="photo-settings-collapse-inner">
              <div class="photo-sliders-panel" inert={!photoSettingsOpen}>
                <div class="photo-slider-group">
                  <div class="photo-slider-header">
                    <span class="photo-slider-name">BRIGHTNESS</span>
                    <span class="photo-slider-value">
                      <span class="val-num">{photoBrightness}</span>
                      <span class="val-unit">%</span>
                    </span>
                  </div>
                  <div
                    class="custom-slider-track"
                    role="slider"
                    tabindex={photoSettingsOpen ? 0 : -1}
                    aria-label="Wallpaper brightness"
                    aria-valuemin={0}
                    aria-valuemax={100}
                    aria-valuenow={photoBrightness}
                    onpointerdown={e => {
                      try { (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId); } catch {}
                      draggingPhotoSlider = 'brightness';
                      updatePhotoSlider(e, e.currentTarget, 0, 100, setPhotoBrightness);
                    }}
                    onpointermove={e => {
                      if (draggingPhotoSlider === 'brightness' || e.buttons === 1) {
                        updatePhotoSlider(e, e.currentTarget, 0, 100, setPhotoBrightness);
                      }
                    }}
                    onpointerup={() => (draggingPhotoSlider = null)}
                    onpointercancel={() => (draggingPhotoSlider = null)}
                    onkeydown={e => {
                      if (e.key === 'ArrowLeft' || e.key === 'ArrowDown') {
                        e.preventDefault();
                        setPhotoBrightness(photoBrightness - 5);
                      } else if (e.key === 'ArrowRight' || e.key === 'ArrowUp') {
                        e.preventDefault();
                        setPhotoBrightness(photoBrightness + 5);
                      }
                    }}
                  >
                    <div class="custom-slider-rail">
                      <div
                        class="custom-slider-fill"
                        class:dragging={draggingPhotoSlider === 'brightness'}
                        style="width: {photoBrightness}%;"
                      ></div>
                    </div>
                    <div
                      class="custom-slider-thumb"
                      class:dragging={draggingPhotoSlider === 'brightness'}
                      style="left: {photoBrightness}%;"
                    ></div>
                  </div>
                </div>

                <div class="photo-slider-group">
                  <div class="photo-slider-header">
                    <span class="photo-slider-name">PIXELATION</span>
                    <span class="photo-slider-value">
                      <span class="val-num">{photoPixelation}</span>
                      <span class="val-unit">%</span>
                    </span>
                  </div>
                  <div
                    class="custom-slider-track"
                    role="slider"
                    tabindex={photoSettingsOpen ? 0 : -1}
                    aria-label="Wallpaper pixelation"
                    aria-valuemin={0}
                    aria-valuemax={100}
                    aria-valuenow={photoPixelation}
                    onpointerdown={e => {
                      try { (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId); } catch {}
                      draggingPhotoSlider = 'pixelation';
                      updatePhotoSlider(e, e.currentTarget, 0, 100, setPhotoPixelation);
                    }}
                    onpointermove={e => {
                      if (draggingPhotoSlider === 'pixelation' || e.buttons === 1) {
                        updatePhotoSlider(e, e.currentTarget, 0, 100, setPhotoPixelation);
                      }
                    }}
                    onpointerup={() => (draggingPhotoSlider = null)}
                    onpointercancel={() => (draggingPhotoSlider = null)}
                    onkeydown={e => {
                      if (e.key === 'ArrowLeft' || e.key === 'ArrowDown') {
                        e.preventDefault();
                        setPhotoPixelation(photoPixelation - 5);
                      } else if (e.key === 'ArrowRight' || e.key === 'ArrowUp') {
                        e.preventDefault();
                        setPhotoPixelation(photoPixelation + 5);
                      }
                    }}
                  >
                    <div class="custom-slider-rail">
                      <div
                        class="custom-slider-fill"
                        class:dragging={draggingPhotoSlider === 'pixelation'}
                        style="width: {photoPixelation}%;"
                      ></div>
                    </div>
                    <div
                      class="custom-slider-thumb"
                      class:dragging={draggingPhotoSlider === 'pixelation'}
                      style="left: {photoPixelation}%;"
                    ></div>
                  </div>
                </div>
              </div>
            </div>
          </div>
        </div>
      </div>
    </div>

    <div
      class="tab-collapse"
      class:open={isEffectMode}
      class:allow-overflow={isEffectMode && tabOverflowReady}
      class:is-elevated={effectDropdownOpen}
      inert={!isEffectMode}
    >
      <div class="tab-collapse-inner">
        <div class="card-row sub-row bg-sub-row grid-color-row">
          <div class="row-info">
            <span class="row-label">{activeEffectMeta.title}</span>
            <span class="row-sublabel">{activeEffectMeta.subtitle}</span>
          </div>

          <div class="grid-color-controls">
            <div
              class="color-dropdown-wrap"
              class:is-open={effectDropdownOpen}
              class:custom-open={effectCustomOpen}
              bind:this={effectDropdownWrapEl}
            >
              <div class="goo-bg-shadow-wrap" aria-hidden="true">
                <div class="goo-bg-layer">
                  <div class="pill-bg"></div>
                  <div class="panel-bg"></div>
                  <div class="custom-pill-bg"></div>
                  <div class="custom-popover-bg"></div>
                </div>
              </div>

              <button
                type="button"
                class="dropdown-pill-btn"
                aria-expanded={effectDropdownOpen}
                aria-haspopup="listbox"
                onclick={toggleEffectDropdown}
              >
                <span class="pill-dot" style="background-color: {activeEffectHex};"></span>
                <span class="pill-label">{activeEffectColorLabel}</span>
                <svg
                  class="pill-chevron"
                  width="14"
                  height="14"
                  viewBox="0 0 24 24"
                  fill="none"
                  stroke="currentColor"
                  stroke-width="2.1"
                  stroke-linecap="round"
                  stroke-linejoin="round"
                >
                  <polyline points="6 9 12 15 18 9"></polyline>
                </svg>
              </button>

              <div
                class="dropdown-palette-panel"
                role="listbox"
                aria-label="Effect color presets"
                aria-hidden={!effectDropdownOpen}
                inert={!effectDropdownOpen}
              >
                <div class="dropdown-palette-grid">
                  {#each GRID_DROPDOWN_COLORS as item}
                    <button
                      type="button"
                      role="option"
                      aria-selected={activeEffectHex === item.hex.toUpperCase()}
                      aria-label={item.name}
                      class="palette-color-dot"
                      class:selected={activeEffectHex === item.hex.toUpperCase()}
                      style="background-color: {item.hex};"
                      onclick={() => selectEffectDropdownColor(item.hex)}
                    ></button>
                  {/each}
                </div>
              </div>

              <div
                class="dropdown-custom-section"
                aria-hidden={!effectDropdownOpen}
                inert={!effectDropdownOpen}
              >
                <button
                  type="button"
                  class="color-pill-btn"
                  class:active={effectCustomOpen}
                  onclick={e => {
                    e.stopPropagation();
                    effectCustomOpen = !effectCustomOpen;
                  }}
                >
                  <span class="color-swatch-circle" style="background-color: {activeEffectHex};"></span>
                  <span class="color-hex-text">{activeEffectHex}</span>
                </button>

                <div
                  class="color-popover dd-hsv-popover"
                  class:is-open={effectCustomOpen}
                  aria-hidden={!effectCustomOpen}
                  inert={!effectCustomOpen}
                  onclick={e => e.stopPropagation()}
                >
                  <div
                    class="sat-val-box"
                    style="background-color: hsl({effectHue}, 100%, 50%);"
                    onpointerdown={e => {
                      try { (e.target as HTMLElement).setPointerCapture(e.pointerId); } catch {}
                      onEffectSatValPointer(e, e.currentTarget);
                    }}
                    onpointermove={e => {
                      if (e.buttons === 1) onEffectSatValPointer(e, e.currentTarget);
                    }}
                  >
                    <div class="sat-val-white"></div>
                    <div class="sat-val-black"></div>
                    <div
                      class="sat-val-cursor"
                      style="left: {effectSat * 100}%; top: {(1 - effectVal) * 100}%; background-color: {activeEffectHex};"
                    ></div>
                  </div>

                  <div
                    class="hue-slider-track"
                    onpointerdown={e => {
                      try { (e.target as HTMLElement).setPointerCapture(e.pointerId); } catch {}
                      onEffectHuePointer(e, e.currentTarget);
                    }}
                    onpointermove={e => {
                      if (e.buttons === 1) onEffectHuePointer(e, e.currentTarget);
                    }}
                  >
                    <div
                      class="hue-knob"
                      style="left: {(effectHue / 360) * 100}%; background-color: hsl({effectHue}, 100%, 50%);"
                    ></div>
                  </div>

                  <div class="preset-row">
                    {#each EFFECT_PRESETS as p}
                      <button
                        type="button"
                        class="preset-dot"
                        style="background-color: {p};"
                        class:selected={activeEffectHex === p.toUpperCase()}
                        onclick={() => smoothSelectEffectPreset(p)}
                        aria-label="Preset effect color {p}"
                      ></button>
                    {/each}
                  </div>

                  <div class="hex-input-row">
                    <span class="hex-prefix">#</span>
                    <input
                      type="text"
                      class="hex-text-input"
                      value={effectHexInput.replace('#', '')}
                      maxlength="6"
                      oninput={e => {
                        const raw = (e.target as HTMLInputElement).value.toUpperCase();
                        const val = '#' + raw;
                        if (/^#[0-9A-Fa-f]{6}$/.test(val)) {
                          syncEffectHex(val);
                        }
                      }}
                      spellcheck="false"
                    />
                  </div>
                </div>
              </div>
            </div>
          </div>
        </div>
      </div>
    </div>

    <div
      class="tab-collapse"
      class:open={$appearance.bgType === 'transparent'}
      inert={$appearance.bgType !== 'transparent'}
    >
      <div class="tab-collapse-inner">
        <div class="photo-settings-wrap" class:open={transSettingsOpen}>
          <button
            type="button"
            class="photo-settings-trigger"
            aria-expanded={transSettingsOpen}
            onclick={() => (transSettingsOpen = !transSettingsOpen)}
          >
            <span class="photo-settings-title">Settings</span>
            <svg
              class="photo-settings-chevron"
              width="15"
              height="15"
              viewBox="0 0 24 24"
              fill="none"
              stroke="currentColor"
              stroke-width="2.1"
              stroke-linecap="round"
              stroke-linejoin="round"
            >
              <polyline points="6 9 12 15 18 9"></polyline>
            </svg>
          </button>

          <div class="photo-settings-collapse" class:open={transSettingsOpen}>
            <div class="photo-settings-collapse-inner">
              <div class="photo-sliders-panel" inert={!transSettingsOpen}>
                <div class="photo-slider-group">
                  <div class="photo-slider-header">
                    <span class="photo-slider-name">OPACITY</span>
                    <span class="photo-slider-value">
                      <span class="val-num">{transparentOpacity}</span>
                      <span class="val-unit">%</span>
                    </span>
                  </div>
                  <div
                    class="custom-slider-track"
                    role="slider"
                    tabindex={transSettingsOpen && $appearance.bgType === 'transparent' ? 0 : -1}
                    aria-label="Transparent window opacity"
                    aria-valuemin={0}
                    aria-valuemax={100}
                    aria-valuenow={transparentOpacity}
                    onpointerdown={e => {
                      try { (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId); } catch {}
                      draggingTransSlider = 'opacity';
                      updatePhotoSlider(e, e.currentTarget, 0, 100, setTransparentOpacity);
                    }}
                    onpointermove={e => {
                      if (draggingTransSlider === 'opacity' || e.buttons === 1) {
                        updatePhotoSlider(e, e.currentTarget, 0, 100, setTransparentOpacity);
                      }
                    }}
                    onpointerup={() => (draggingTransSlider = null)}
                    onpointercancel={() => (draggingTransSlider = null)}
                    onkeydown={e => {
                      if (e.key === 'ArrowLeft' || e.key === 'ArrowDown') {
                        e.preventDefault();
                        setTransparentOpacity(transparentOpacity - 5);
                      } else if (e.key === 'ArrowRight' || e.key === 'ArrowUp') {
                        e.preventDefault();
                        setTransparentOpacity(transparentOpacity + 5);
                      }
                    }}
                  >
                    <div class="custom-slider-rail">
                      <div
                        class="custom-slider-fill"
                        class:dragging={draggingTransSlider === 'opacity'}
                        style="width: {transparentOpacity}%;"
                      ></div>
                    </div>
                    <div
                      class="custom-slider-thumb"
                      class:dragging={draggingTransSlider === 'opacity'}
                      style="left: {transparentOpacity}%;"
                    ></div>
                  </div>
                </div>

                <div class="trans-blur-row">
                  <span class="photo-slider-name">BLUR</span>

                  <button
                    type="button"
                    class="liquid-switch"
                    class:on={transparentBlur}
                    class:stretching={transThumbStretching}
                    role="switch"
                    tabindex={transSettingsOpen && $appearance.bgType === 'transparent' ? 0 : -1}
                    aria-checked={transparentBlur}
                    aria-label="Toggle blur behind transparent window"
                    onclick={toggleTransparentBlur}
                  >
                    <span class="liquid-switch-fill" aria-hidden="true"></span>
                    <span class="liquid-switch-thumb" aria-hidden="true"></span>
                  </button>
                </div>
              </div>
            </div>
          </div>
        </div>
      </div>
    </div>

    <div
      class="tab-collapse"
      class:open={$appearance.bgType !== 'color'}
      inert={$appearance.bgType === 'color'}
    >
      <div class="tab-collapse-inner">
        <div class="card-row sub-row full-win-sub-row">
          <div class="row-info">
            <span class="row-label">Full-Window Wallpaper</span>
            <span class="row-sublabel">Extend background behind sidebar and outer frame</span>
          </div>

          <button
            type="button"
            class="liquid-switch"
            class:on={$appearance.bgFullWindow}
            class:stretching={fwThumbStretching}
            role="switch"
            aria-checked={$appearance.bgFullWindow}
            aria-label="Toggle full-window wallpaper behind frame"
            onclick={toggleBgFullWindow}
          >
            <span class="liquid-switch-fill" aria-hidden="true"></span>
            <span class="liquid-switch-thumb" aria-hidden="true"></span>
          </button>
        </div>
      </div>
    </div>
  </section>

  <section class="card-panel" class:is-elevated={sbPickerOpen}>
    <div class="card-row sb-top-row">
      <div class="row-info">
        <span class="row-label">Transparent Frame</span>
        <span class="row-sublabel">
          {$appearance.sidebarTransparent
            ? 'Frosted liquid glass sidebar and outer frame'
            : 'Solid colored sidebar and outer frame'}
        </span>
      </div>

      <button
        type="button"
        class="liquid-switch"
        class:on={$appearance.sidebarTransparent}
        class:stretching={sbThumbStretching}
        role="switch"
        aria-checked={$appearance.sidebarTransparent}
        aria-label="Toggle transparent liquid glass sidebar"
        onclick={toggleSidebarTransparent}
      >
        <span class="liquid-switch-fill" aria-hidden="true"></span>
        <span class="liquid-switch-thumb" aria-hidden="true"></span>
      </button>
    </div>

    <div
      class="sb-settings-collapse"
      class:open={$appearance.sidebarTransparent}
      inert={!$appearance.sidebarTransparent}
    >
      <div class="sb-settings-collapse-inner">
        <div class="photo-settings-wrap frame-settings-wrap" class:open={frameSettingsOpen}>
          <button
            type="button"
            class="photo-settings-trigger"
            aria-expanded={frameSettingsOpen}
            onclick={() => (frameSettingsOpen = !frameSettingsOpen)}
          >
            <span class="photo-settings-title">Settings</span>
            <svg
              class="photo-settings-chevron"
              width="15"
              height="15"
              viewBox="0 0 24 24"
              fill="none"
              stroke="currentColor"
              stroke-width="2.1"
              stroke-linecap="round"
              stroke-linejoin="round"
            >
              <polyline points="6 9 12 15 18 9"></polyline>
            </svg>
          </button>

          <div class="photo-settings-collapse" class:open={frameSettingsOpen}>
            <div class="photo-settings-collapse-inner">
              <div class="photo-sliders-panel" inert={!frameSettingsOpen}>
                <div class="photo-slider-group">
                  <div class="photo-slider-header">
                    <span class="photo-slider-name">OPACITY</span>
                    <span class="photo-slider-value">
                      <span class="val-num">{frameOpacity}</span>
                      <span class="val-unit">%</span>
                    </span>
                  </div>
                  <div
                    class="custom-slider-track"
                    role="slider"
                    tabindex={frameSettingsOpen && $appearance.sidebarTransparent ? 0 : -1}
                    aria-label="Frame opacity"
                    aria-valuemin={0}
                    aria-valuemax={100}
                    aria-valuenow={frameOpacity}
                    onpointerdown={e => {
                      try { (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId); } catch {}
                      draggingFrameSlider = 'opacity';
                      updatePhotoSlider(e, e.currentTarget, 0, 100, setFrameOpacity);
                    }}
                    onpointermove={e => {
                      if (draggingFrameSlider === 'opacity' || e.buttons === 1) {
                        updatePhotoSlider(e, e.currentTarget, 0, 100, setFrameOpacity);
                      }
                    }}
                    onpointerup={() => (draggingFrameSlider = null)}
                    onpointercancel={() => (draggingFrameSlider = null)}
                    onkeydown={e => {
                      if (e.key === 'ArrowLeft' || e.key === 'ArrowDown') {
                        e.preventDefault();
                        setFrameOpacity(frameOpacity - 5);
                      } else if (e.key === 'ArrowRight' || e.key === 'ArrowUp') {
                        e.preventDefault();
                        setFrameOpacity(frameOpacity + 5);
                      }
                    }}
                  >
                    <div class="custom-slider-rail">
                      <div
                        class="custom-slider-fill"
                        class:dragging={draggingFrameSlider === 'opacity'}
                        style="width: {frameOpacity}%;"
                      ></div>
                    </div>
                    <div
                      class="custom-slider-thumb"
                      class:dragging={draggingFrameSlider === 'opacity'}
                      style="left: {frameOpacity}%;"
                    ></div>
                  </div>
                </div>

                <div class="photo-slider-group">
                  <div class="photo-slider-header">
                    <span class="photo-slider-name">BLUR</span>
                    <span class="photo-slider-value">
                      <span class="val-num">{frameBlur}</span>
                      <span class="val-unit">px</span>
                    </span>
                  </div>
                  <div
                    class="custom-slider-track"
                    role="slider"
                    tabindex={frameSettingsOpen && $appearance.sidebarTransparent ? 0 : -1}
                    aria-label="Frame blur"
                    aria-valuemin={0}
                    aria-valuemax={100}
                    aria-valuenow={frameBlur}
                    onpointerdown={e => {
                      try { (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId); } catch {}
                      draggingFrameSlider = 'blur';
                      updatePhotoSlider(e, e.currentTarget, 0, 100, setFrameBlur);
                    }}
                    onpointermove={e => {
                      if (draggingFrameSlider === 'blur' || e.buttons === 1) {
                        updatePhotoSlider(e, e.currentTarget, 0, 100, setFrameBlur);
                      }
                    }}
                    onpointerup={() => (draggingFrameSlider = null)}
                    onpointercancel={() => (draggingFrameSlider = null)}
                    onkeydown={e => {
                      if (e.key === 'ArrowLeft' || e.key === 'ArrowDown') {
                        e.preventDefault();
                        setFrameBlur(frameBlur - 5);
                      } else if (e.key === 'ArrowRight' || e.key === 'ArrowUp') {
                        e.preventDefault();
                        setFrameBlur(frameBlur + 5);
                      }
                    }}
                  >
                    <div class="custom-slider-rail">
                      <div
                        class="custom-slider-fill"
                        class:dragging={draggingFrameSlider === 'blur'}
                        style="width: {frameBlur}%;"
                      ></div>
                    </div>
                    <div
                      class="custom-slider-thumb"
                      class:dragging={draggingFrameSlider === 'blur'}
                      style="left: {frameBlur}%;"
                    ></div>
                  </div>
                </div>
              </div>
            </div>
          </div>
        </div>
      </div>
    </div>

    <div
      class="sb-color-collapse"
      class:open={!$appearance.sidebarTransparent}
      class:allow-overflow={sbRowOverflowVisible}
    >
      <div class="sb-color-collapse-inner">
        <div class="card-row sub-row sb-sub-row">
          <div class="row-info">
            <span class="row-label">Frame Color</span>
            <span class="row-sublabel">Solid accent shade for outer frame, island &amp; sidebar</span>
          </div>

          <div
            class="color-picker-wrap"
            class:is-open={sbPickerOpen}
            bind:this={sbPopoverEl}
          >
            <div class="cp-goo-shadow-wrap" aria-hidden="true">
              <div class="cp-goo-layer">
                <div class="cp-pill-bg"></div>
                <div class="cp-popover-bg"></div>
              </div>
            </div>

            <button
              type="button"
              class="color-pill-btn cp-pill-trigger"
              aria-expanded={sbPickerOpen}
              onclick={e => {
                e.stopPropagation();
                bgPickerOpen = false;
                bgModeDropdownOpen = false;
                effectCustomOpen = false;
                effectDropdownOpen = false;
                sbPickerOpen = !sbPickerOpen;
              }}
            >
              <span class="color-swatch-circle" style="background-color: {$appearance.sidebarColor};"></span>
              <span class="color-hex-text">{$appearance.sidebarColor}</span>
            </button>

            <div
              class="color-popover cp-hsv-popover"
              class:is-open={sbPickerOpen}
              aria-hidden={!sbPickerOpen}
              inert={!sbPickerOpen}
              onclick={e => e.stopPropagation()}
            >
              <div
                class="sat-val-box"
                style="background-color: hsl({sbHue}, 100%, 50%);"
                onpointerdown={e => {
                  try { (e.target as HTMLElement).setPointerCapture(e.pointerId); } catch {}
                  onSbSatValPointer(e, e.currentTarget);
                }}
                onpointermove={e => {
                  if (e.buttons === 1) onSbSatValPointer(e, e.currentTarget);
                }}
              >
                <div class="sat-val-white"></div>
                <div class="sat-val-black"></div>
                <div
                  class="sat-val-cursor"
                  style="left: {sbSat * 100}%; top: {(1 - sbVal) * 100}%; background-color: {$appearance.sidebarColor};"
                ></div>
              </div>

              <div
                class="hue-slider-track"
                onpointerdown={e => {
                  try { (e.target as HTMLElement).setPointerCapture(e.pointerId); } catch {}
                  onSbHuePointer(e, e.currentTarget);
                }}
                onpointermove={e => {
                  if (e.buttons === 1) onSbHuePointer(e, e.currentTarget);
                }}
              >
                <div
                  class="hue-knob"
                  style="left: {(sbHue / 360) * 100}%; background-color: hsl({sbHue}, 100%, 50%);"
                ></div>
              </div>

              <div class="preset-row">
                {#each SB_PRESETS as p}
                  <button
                    type="button"
                    class="preset-dot"
                    style="background-color: {p};"
                    class:selected={$appearance.sidebarColor.toUpperCase() === p}
                    onclick={() => smoothSelectSbPreset(p)}
                    aria-label="Preset sidebar color {p}"
                  ></button>
                {/each}
              </div>

              <div class="hex-input-row">
                <span class="hex-prefix">#</span>
                <input
                  type="text"
                  class="hex-text-input"
                  value={sbHexInput.replace('#', '')}
                  maxlength="6"
                  oninput={e => {
                    const raw = (e.target as HTMLInputElement).value.toUpperCase();
                    const val = '#' + raw;
                    if (/^#[0-9A-Fa-f]{6}$/.test(val)) {
                      syncSbHex(val);
                    }
                  }}
                  spellcheck="false"
                />
              </div>
            </div>
          </div>
        </div>
      </div>
    </div>
  </section>
</div>

<style>
  .full-win-sub-row,
  .sb-sub-row {
    border-top: none;
    border-bottom: none !important;
  }

  .appearance-container {
    display: flex;
    flex-direction: column;
    gap: 7px;
    width: 100%;
    max-width: 600px;
    margin-top: 0;
    padding-top: 0;
    animation: appearFade 0.3s cubic-bezier(0.22, 1, 0.36, 1) both;
  }

  @keyframes appearFade {
    from {
      opacity: 0;
      transform: translateY(6px);
    }
    to {
      opacity: 1;
      transform: translateY(0);
    }
  }

  .card-panel {
    background: var(--glass-card-bg);
    backdrop-filter: blur(22px);
    -webkit-backdrop-filter: blur(22px);
    border: none !important;
    outline: none !important;
    border-radius: 20px !important;
    overflow: visible;
    position: relative;
    z-index: 1;
    box-shadow: none !important;
    transition: background 0.2s ease;
  }

  .card-panel.is-elevated,
  .card-panel:has(.bg-mode-dropdown.is-open),
  .card-panel:has(.color-dropdown-wrap.is-open),
  .card-panel:has(.color-popover.is-open) {
    z-index: 200 !important;
  }

  .card-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 10px 16px;
    gap: 10px;
  }

  .bg-top-row {
    position: relative;
    z-index: 2;
    border-bottom: none;
  }

  .bg-top-row.is-elevated {
    z-index: 220 !important;
  }

  .bg-sub-row {
    border-top: none !important;
    border-bottom: none !important;
  }

  .sub-row {
    background: transparent;
  }

  .row-info {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .row-label {
    font-size: 13.5px;
    font-weight: 600;
    color: var(--glass-text);
    letter-spacing: -0.15px;
  }

  .row-sublabel {
    font-size: 11.5px;
    color: var(--glass-text-dim);
  }

  .tab-collapse {
    position: relative;
    z-index: 1;
    display: grid;
    grid-template-rows: 0fr;
    opacity: 0;
    transform: translateY(-6px) scale(0.99);
    filter: blur(4px);
    pointer-events: none;
    transition:
      grid-template-rows 0.42s cubic-bezier(0.22, 1, 0.36, 1),
      opacity 0.28s cubic-bezier(0.22, 1, 0.36, 1),
      transform 0.38s cubic-bezier(0.22, 1, 0.36, 1),
      filter 0.3s cubic-bezier(0.22, 1, 0.36, 1);
  }

  .tab-collapse.is-elevated {
    z-index: 210 !important;
  }

  .tab-collapse.open {
    grid-template-rows: 1fr;
    opacity: 1;
    transform: translateY(0) scale(1);
    filter: blur(0px);
    pointer-events: auto;
    transition:
      grid-template-rows 0.46s cubic-bezier(0.22, 1, 0.36, 1),
      opacity 0.32s cubic-bezier(0.22, 1, 0.36, 1) 0.04s,
      transform 0.44s cubic-bezier(0.22, 1, 0.36, 1),
      filter 0.34s cubic-bezier(0.22, 1, 0.36, 1) 0.04s;
  }

  .tab-collapse-inner {
    min-height: 0;
    overflow: hidden;
  }

  .tab-collapse.allow-overflow,
  .tab-collapse.allow-overflow .tab-collapse-inner {
    overflow: visible;
  }

  .theme-capsule {
    position: relative;
    width: 82px;
    height: 36px;
    border-radius: 999px !important;
    background: var(--bg-input, #2a2a2a);
    border: none !important;
    outline: none !important;
    display: flex;
    align-items: center;
    padding: 3px;
    cursor: pointer;
    user-select: none;
    touch-action: none;
    transition: background 0.2s ease;
    box-shadow: none !important;
  }

  .theme-capsule:hover {
    background: var(--bg-hover, #333333);
  }

  .capsule-thumb {
    position: absolute;
    left: 3px;
    top: 3px;
    width: 38px;
    height: 28px;
    border-radius: 999px !important;
    background: var(--text, #ffffff);
    border: none !important;
    box-shadow: 0 2px 8px rgba(0, 0, 0, 0.25);
    pointer-events: none;
    will-change: transform;
    transform-origin: center center;
    transition: transform 0.45s cubic-bezier(0.34, 1.56, 0.64, 1);
  }

  .capsule-thumb.dragging {
    transition: none;
  }

  .capsule-icon {
    flex: 1;
    display: flex;
    align-items: center;
    justify-content: center;
    z-index: 2;
    color: var(--text-faint, #666666);
    transition: color 0.25s ease;
  }

  .capsule-icon.active {
    color: var(--bg, #161616);
  }

  .bg-mode-controls {
    display: flex;
    align-items: center;
    justify-content: flex-end;
    flex-shrink: 0;
  }

  .bg-mode-dropdown {
    --bm-surface: #0e0e0e;
    --bm-surface-hover: #161616;
    --bm-pill-w: 156px;
    --bm-pill-h: 42px;
    --bm-panel-w: 164px;

    --bm-panel-h: 314px;
    --bm-gap: 9px;
    --bm-pad: 28px;
    --bm-spring: cubic-bezier(0.32, 1.32, 0.56, 1);
    --bm-spring: linear(
      0,
      0.055 5%,
      0.183 10%,
      0.342 15%,
      0.505 20%,
      0.731 28%,
      0.921 38%,
      1.015 48%,
      1.046 61%,
      1.032 75%,
      1.014 88%,
      1
    );
    --bm-close: cubic-bezier(0.4, 0, 0.2, 1);

    position: relative;
    width: var(--bm-pill-w);
    height: var(--bm-pill-h);
    z-index: 230;
  }

  .bm-goo-shadow-wrap {
    position: absolute;
    top: calc(-1 * var(--bm-pad));
    right: calc(-1 * var(--bm-pad));
    width: calc(var(--bm-panel-w) + var(--bm-pad) * 2);
    height: calc(var(--bm-pill-h) + var(--bm-gap) + var(--bm-panel-h) + var(--bm-pad) * 2);
    pointer-events: none;
    z-index: 1;
    filter: drop-shadow(0 0 0 rgba(0, 0, 0, 0));
    transition: filter 0.26s ease;
  }

  .bg-mode-dropdown.is-open .bm-goo-shadow-wrap {
    filter: drop-shadow(0 8px 14px rgba(0, 0, 0, 0.48));
  }

  :global(.light-theme) .bg-mode-dropdown.is-open .bm-goo-shadow-wrap {
    filter: drop-shadow(0 10px 20px rgba(0, 0, 0, 0.14));
  }

  .bm-goo-layer {
    position: relative;
    width: 100%;
    height: 100%;
    filter: url(#grid-color-goo);
  }

  .bm-pill-bg {
    position: absolute;
    top: var(--bm-pad);
    right: var(--bm-pad);
    width: var(--bm-pill-w);
    height: var(--bm-pill-h);
    border-radius: 999px;
    background: var(--bm-surface);
    transition: background-color 0.18s ease, transform 0.16s ease;
  }

  .bg-mode-dropdown:has(.bm-pill-btn:hover) .bm-pill-bg {
    background: var(--bm-surface-hover);
  }

  .bg-mode-dropdown:has(.bm-pill-btn:active) .bm-pill-bg {
    transform: scale(0.975);
  }

  .bm-panel-bg {
    position: absolute;
    top: calc(var(--bm-pad) + var(--bm-pill-h) + var(--bm-gap));
    right: var(--bm-pad);
    width: var(--bm-panel-w);
    height: var(--bm-panel-h);
    border-radius: 26px;
    background: var(--bm-surface);
    transform-origin: top right;
    transform: translate3d(-4px, -48px, 0) scale(0.74, 0.2);
    opacity: 0;
    will-change: transform, opacity;
    transition:
      transform 0.28s var(--bm-close),
      opacity 0.08s ease 0.2s;
  }

  .bg-mode-dropdown.is-open .bm-panel-bg {
    transform: translate3d(0, 0, 0) scale(1);
    opacity: 1;
    transition:
      transform 0.44s var(--bm-spring),
      opacity 0.04s linear 0s;
  }

  .bm-pill-btn {
    position: relative;
    z-index: 2;
    width: var(--bm-pill-w);
    height: var(--bm-pill-h);
    padding: 0 14px 0 16px;
    border-radius: 999px;
    border: none !important;
    outline: none !important;
    background: transparent;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    cursor: pointer;
    color: #f4f4f5;
    transition: transform 0.16s ease;
    box-shadow: none !important;
  }

  .bm-pill-btn:active {
    transform: scale(0.975);
  }

  .bm-pill-label {
    font-size: 14px;
    font-weight: 500;
    letter-spacing: -0.01em;
    color: #f4f4f5;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .bm-pill-chevron {
    margin-left: auto;
    flex-shrink: 0;
    color: #9e9ea6;
    transform: rotate(0deg);
    transition: transform 0.38s var(--bm-spring), color 0.18s ease;
  }

  .bg-mode-dropdown.is-open .bm-pill-chevron {
    transform: rotate(180deg);
    color: #e4e4e7;
  }

  .bm-panel {
    position: absolute;
    top: calc(var(--bm-pill-h) + var(--bm-gap));
    right: 0;
    width: var(--bm-panel-w);
    height: var(--bm-panel-h);
    padding: 8px;
    box-sizing: border-box;
    border-radius: 26px;
    z-index: 3;
    background: var(--bm-surface);
    pointer-events: none;
    visibility: hidden;
    transform-origin: top right;
    transform: translate3d(-4px, -48px, 0) scale(0.74, 0.2);
    opacity: 0;
    filter: blur(8px);
    transition:
      transform 0.28s var(--bm-close),
      opacity 0.15s ease-in,
      filter 0.18s ease-in,
      visibility 0s linear 0.28s;
  }

  .bg-mode-dropdown.is-open .bm-panel {
    pointer-events: auto;
    visibility: visible;
    transform: translate3d(0, 0, 0) scale(1);
    opacity: 1;
    filter: blur(0px);
    will-change: transform, opacity, filter;
    transition:
      transform 0.44s var(--bm-spring),
      opacity 0.2s ease-out 0.04s,
      filter 0.24s ease-out 0.04s,
      visibility 0s linear 0s;
  }

  .bm-list {
    display: flex;
    flex-direction: column;
    gap: 2px;
    width: 100%;
  }

  .bm-option {
    width: 100%;
    height: 28px;
    padding: 0 13px;
    border: none !important;
    outline: none !important;
    border-radius: 999px;
    background: transparent;
    color: rgba(255, 255, 255, 0.68);
    font-size: 13px;
    font-weight: 500;
    letter-spacing: -0.01em;
    display: flex;
    align-items: center;
    justify-content: flex-start;
    cursor: pointer;
    transition:
      background-color 0.16s ease,
      color 0.16s ease,
      transform 0.14s ease;
  }

  .bm-option:hover {
    background: rgba(255, 255, 255, 0.09);
    color: #ffffff;
  }

  .bm-option:active {
    transform: scale(0.96);
  }

  .bm-option.selected {
    background: rgba(255, 255, 255, 0.16);
    color: #ffffff;
    font-weight: 600;
  }

  .bm-option.selected:hover {
    background: rgba(255, 255, 255, 0.22);
    color: #ffffff;
  }

  :global(.light-theme) .bg-mode-dropdown {
    --bm-surface: #e5e5e5;
    --bm-surface-hover: #d4d4d4;
  }

  :global(.light-theme) .bm-pill-btn,
  :global(.light-theme) .bm-pill-label {
    color: #181818;
  }

  :global(.light-theme) .bm-pill-chevron {
    color: #666666;
  }

  :global(.light-theme) .bg-mode-dropdown.is-open .bm-pill-chevron {
    color: #181818;
  }

  :global(.light-theme) .bm-option {
    color: rgba(18, 18, 18, 0.68);
  }

  :global(.light-theme) .bm-option:hover {
    background: rgba(0, 0, 0, 0.06);
    color: #121212;
  }

  :global(.light-theme) .bm-option.selected {
    background: rgba(0, 0, 0, 0.12);
    color: #121212;
  }

  :global(.light-theme) .bm-option.selected:hover {
    background: rgba(0, 0, 0, 0.16);
    color: #121212;
  }

  .color-picker-wrap {
    --cp-surface: #0e0e0e;
    --cp-surface-hover: #161616;
    --cp-pill-w: 112px;
    --cp-pill-h: 34px;
    --cp-panel-w: 240px;
    --cp-panel-h: 244px;
    --cp-gap: 9px;
    --cp-pad: 28px;
    --cp-spring: cubic-bezier(0.32, 1.32, 0.56, 1);
    --cp-spring: linear(
      0,
      0.055 5%,
      0.183 10%,
      0.342 15%,
      0.505 20%,
      0.731 28%,
      0.921 38%,
      1.015 48%,
      1.046 61%,
      1.032 75%,
      1.014 88%,
      1
    );
    --cp-close: cubic-bezier(0.4, 0, 0.2, 1);

    position: relative;
    width: var(--cp-pill-w);
    height: var(--cp-pill-h);
    z-index: 230;
  }

  .cp-goo-shadow-wrap {
    position: absolute;
    top: calc(-1 * var(--cp-pad));
    right: calc(-1 * var(--cp-pad));
    width: calc(var(--cp-panel-w) + var(--cp-pad) * 2);
    height: calc(var(--cp-pill-h) + var(--cp-gap) + var(--cp-panel-h) + var(--cp-pad) * 2);
    pointer-events: none;
    z-index: 1;
    filter: drop-shadow(0 0 0 rgba(0, 0, 0, 0));
    transition: filter 0.26s ease;
  }

  .color-picker-wrap.is-open .cp-goo-shadow-wrap {
    filter: drop-shadow(0 8px 14px rgba(0, 0, 0, 0.48));
  }

  :global(.light-theme) .color-picker-wrap {
    --cp-surface: #e5e5e5;
    --cp-surface-hover: #d4d4d4;
  }

  :global(.light-theme) .color-picker-wrap.is-open .cp-goo-shadow-wrap {
    filter: drop-shadow(0 10px 20px rgba(0, 0, 0, 0.14));
  }

  .cp-goo-layer {
    position: relative;
    width: 100%;
    height: 100%;
    filter: url(#grid-color-goo);
  }

  .cp-pill-bg {
    position: absolute;
    top: var(--cp-pad);
    right: var(--cp-pad);
    width: var(--cp-pill-w);
    height: var(--cp-pill-h);
    border-radius: 999px;
    background: var(--cp-surface);
    transition: background-color 0.18s ease, transform 0.16s ease;
  }

  .color-picker-wrap:has(.cp-pill-trigger:hover) .cp-pill-bg {
    background: var(--cp-surface-hover);
  }

  .color-picker-wrap:has(.cp-pill-trigger:active) .cp-pill-bg {
    transform: scale(0.97);
  }

  .cp-popover-bg {
    position: absolute;
    top: calc(var(--cp-pad) + var(--cp-pill-h) + var(--cp-gap));
    right: var(--cp-pad);
    width: var(--cp-panel-w);
    height: var(--cp-panel-h);
    border-radius: 22px;
    background: var(--cp-surface);
    transform-origin: top right;
    transform: translate3d(-4px, -38px, 0) scale(0.56, 0.26);
    opacity: 0;
    will-change: transform, opacity;
    transition:
      transform 0.26s var(--cp-close),
      opacity 0.08s ease 0.18s;
  }

  .color-picker-wrap.is-open .cp-popover-bg {
    transform: translate3d(0, 0, 0) scale(1);
    opacity: 1;
    transition:
      transform 0.44s var(--cp-spring),
      opacity 0.04s linear 0s;
  }

  .cp-pill-trigger {
    position: relative;
    z-index: 2;
    width: var(--cp-pill-w);
    height: var(--cp-pill-h);
    padding: 0 12px 0 8px;
    background: transparent !important;
    box-shadow: none !important;
  }

  .cp-pill-trigger:hover {
    background: transparent !important;
  }

  .cp-hsv-popover {
    top: calc(var(--cp-pill-h) + var(--cp-gap));
    right: 0;
    width: var(--cp-panel-w);
    height: var(--cp-panel-h);
    background: var(--cp-surface) !important;
    box-shadow: none !important;
    animation: none !important;
    z-index: 3;
    pointer-events: none;
    visibility: hidden;
    transform-origin: top right;
    transform: translate3d(-4px, -38px, 0) scale(0.56, 0.26);
    opacity: 0;
    filter: blur(8px);
    transition:
      transform 0.26s var(--cp-close),
      opacity 0.15s ease-in,
      filter 0.18s ease-in,
      visibility 0s linear 0.26s;
  }

  .cp-hsv-popover.is-open {
    pointer-events: auto;
    visibility: visible;
    transform: translate3d(0, 0, 0) scale(1);
    opacity: 1;
    filter: blur(0px);
    transition:
      transform 0.44s var(--cp-spring),
      opacity 0.2s ease-out 0.04s,
      filter 0.24s ease-out 0.04s,
      visibility 0s linear 0s;
  }

  .color-pill-btn {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 5px 14px 5px 8px;
    border-radius: 999px !important;
    background: #0e0e0e !important;
    border: none !important;
    outline: none !important;
    cursor: pointer;
    transition: background 0.18s ease, transform 0.15s ease;
    box-shadow: none !important;
  }

  .color-pill-btn:focus,
  .color-pill-btn:focus-visible {
    border: none !important;
    outline: none !important;
    box-shadow: none !important;
  }

  .color-pill-btn:hover {
    background: #161616 !important;
  }

  .color-swatch-circle {
    width: 20px;
    height: 20px;
    border-radius: 50%;
    border: none !important;
    box-shadow: inset 0 0 1px rgba(0, 0, 0, 0.6);
    transition: background-color 0.2s ease;
  }

  .color-hex-text {
    font-family: monospace;
    font-size: 12px;
    font-weight: 600;
    color: var(--text, #ffffff);
    letter-spacing: 0.3px;
  }

  .color-popover {
    position: absolute;
    top: calc(100% + 10px);
    right: 0;
    width: 240px;
    padding: 12px;
    box-sizing: border-box;
    background: #0e0e0e !important;
    border: none !important;
    outline: none !important;
    border-radius: 22px !important;
    box-shadow: 0 18px 50px rgba(0, 0, 0, 0.7);
    z-index: 1000;
    display: flex;
    flex-direction: column;
    gap: 10px;
    animation: popoverIn 0.22s cubic-bezier(0.32, 1.28, 0.56, 1) both;
  }

  @keyframes popoverIn {
    from {
      opacity: 0;
      transform: translateY(-8px) scale(0.94);
      filter: blur(4px);
    }
    to {
      opacity: 1;
      transform: translateY(0) scale(1);
      filter: blur(0px);
    }
  }

  .sat-val-box {
    position: relative;
    width: 100%;
    height: 125px;
    border-radius: 14px;
    overflow: hidden;
    cursor: crosshair;
    touch-action: none;
  }

  .sat-val-white {
    position: absolute;
    inset: 0;
    background: linear-gradient(to right, #fff, transparent);
  }

  .sat-val-black {
    position: absolute;
    inset: 0;
    background: linear-gradient(to top, #000, transparent);
  }

  .sat-val-cursor {
    position: absolute;
    width: 13px;
    height: 13px;
    margin-left: -6.5px;
    margin-top: -6.5px;
    border-radius: 50%;
    border: 2px solid #ffffff;
    box-shadow: 0 0 4px rgba(0, 0, 0, 0.7);
    pointer-events: none;
  }

  .hue-slider-track {
    position: relative;
    width: 100%;
    height: 12px;
    border-radius: 999px;
    background: linear-gradient(
      to right,
      #f00 0%,
      #ff0 17%,
      #0f0 33%,
      #0ff 50%,
      #00f 67%,
      #f0f 83%,
      #f00 100%
    );
    cursor: pointer;
    touch-action: none;
  }

  .hue-knob {
    position: absolute;
    top: 50%;
    width: 14px;
    height: 14px;
    margin-top: -7px;
    margin-left: -7px;
    border-radius: 50%;
    border: 2px solid #ffffff;
    box-shadow: 0 1px 4px rgba(0, 0, 0, 0.6);
    pointer-events: none;
  }

  .preset-row {
    display: flex;
    align-items: center;
    gap: 6px;
    flex-wrap: wrap;
  }

  .preset-dot {
    width: 22px;
    height: 22px;
    border-radius: 50%;
    border: none !important;
    cursor: pointer;
    transition: transform 0.15s ease;
  }

  .preset-dot:hover {
    transform: scale(1.18);
  }

  .preset-dot.selected {
    box-shadow: 0 0 0 2px #0e0e0e, 0 0 0 4px var(--text, #ffffff);
  }

  .hex-input-row {
    height: 31px;
    box-sizing: border-box;
    display: flex;
    align-items: center;
    background: #161616 !important;
    border: none !important;
    outline: none !important;
    border-radius: 12px !important;
    padding: 6px 10px;
    gap: 4px;
  }

  .hex-prefix {
    color: var(--text-faint, #666666);
    font-size: 12px;
    font-family: monospace;
  }

  .hex-text-input {
    flex: 1;
    background: none;
    border: none;
    outline: none;
    color: var(--text, #fff);
    font-family: monospace;
    font-size: 12px;
    text-transform: uppercase;
  }

  .wallpaper-actions {
    display: flex;
    align-items: center;
    gap: 10px;
  }

  .select-photo-btn {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 8px 20px;
    border-radius: 999px !important;
    background: var(--glass-card-sub-bg);
    border: none !important;
    outline: none !important;
    color: var(--glass-text);
    font-size: 12.5px;
    font-weight: 600;
    cursor: pointer;
    transition: all 0.2s ease;
    box-shadow: none !important;
  }

  .select-photo-btn:hover {
    background: rgba(255, 255, 255, 0.16);
    color: var(--glass-text);
  }

  :global(.light-theme) .select-photo-btn:hover {
    background: rgba(0, 0, 0, 0.12);
  }

  .select-photo-btn:active {
    transform: translateY(0);
  }

  .remove-photo-icon-btn {
    width: 34px;
    height: 34px;
    border-radius: 999px;
    background: rgba(255, 255, 255, 0.08);
    border: none;
    outline: none;
    color: var(--text-dim, #a0a0a0);
    display: inline-flex;
    align-items: center;
    justify-content: center;
    cursor: pointer;
    flex-shrink: 0;
    transition: all 0.18s ease;
  }

  .remove-photo-icon-btn:hover {
    color: #ffffff;
    background: rgba(255, 85, 102, 0.25);
    transform: scale(1.05);
  }

  :global(.light-theme) .remove-photo-icon-btn {
    background: rgba(0, 0, 0, 0.07);
    color: #666666;
  }

  :global(.light-theme) .remove-photo-icon-btn:hover {
    color: #ff3344;
    background: rgba(255, 51, 68, 0.15);
  }

  .photo-settings-wrap {
    border-top: none;
  }

  :global(.light-theme) .photo-settings-wrap {
    border-top: none;
  }

  .photo-settings-trigger {
    width: 100%;
    padding: 11px 18px;
    border: none !important;
    outline: none !important;
    background: transparent;
    display: flex;
    align-items: center;
    justify-content: space-between;
    cursor: pointer;
    color: var(--text, #f2f2f2);
    transition: background-color 0.2s ease;
  }

  .photo-settings-trigger:hover {
    background: rgba(255, 255, 255, 0.025);
  }

  :global(.light-theme) .photo-settings-trigger:hover {
    background: rgba(0, 0, 0, 0.025);
  }

  .photo-settings-title {
    font-size: 13.5px;
    font-weight: 600;
    letter-spacing: -0.15px;
    color: var(--text, #f2f2f2);
  }

  .photo-settings-chevron {
    color: var(--text-dim, #9e9ea6);
    transform: rotate(0deg);
    transition: transform 0.42s cubic-bezier(0.32, 1.28, 0.56, 1), color 0.2s ease;
  }

  .photo-settings-wrap.open .photo-settings-chevron {
    transform: rotate(180deg);
    color: var(--text, #ffffff);
  }

  .photo-settings-collapse {
    display: grid;
    grid-template-rows: 0fr;
    opacity: 0;
    transform: translateY(-6px);
    pointer-events: none;
    transition:
      grid-template-rows 0.46s cubic-bezier(0.22, 1, 0.36, 1),
      opacity 0.3s cubic-bezier(0.22, 1, 0.36, 1),
      transform 0.42s cubic-bezier(0.22, 1, 0.36, 1);
  }

  .photo-settings-collapse.open {
    grid-template-rows: 1fr;
    opacity: 1;
    transform: translateY(0);
    pointer-events: auto;
  }

  .photo-settings-collapse-inner {
    min-height: 0;
    overflow: hidden;
  }

  .photo-sliders-panel {
    margin: 2px 18px 14px;
    padding: 12px 16px;
    border-radius: 20px;
    background: rgba(28, 28, 28, 0.48);
    display: flex;
    flex-direction: column;
    gap: 12px;
    filter: blur(5px);
    transition: filter 0.34s cubic-bezier(0.22, 1, 0.36, 1);
  }

  .photo-settings-collapse.open .photo-sliders-panel {
    filter: blur(0px);
  }

  .trans-blur-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    padding-top: 2px;
  }

  :global(.light-theme) .photo-sliders-panel {
    background: rgba(232, 232, 232, 0.58);
  }

  .photo-slider-group {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .photo-slider-header {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: 12px;
  }

  .photo-slider-name {
    font-size: 11.5px;
    font-weight: 700;
    letter-spacing: 0.05em;
    color: var(--text, #f2f2f2);
    text-transform: uppercase;
  }

  .photo-slider-value {
    display: inline-flex;
    align-items: baseline;
    gap: 4px;
    font-family: monospace;
  }

  .val-num {
    font-size: 13.5px;
    font-weight: 700;
    color: var(--text, #ffffff);
  }

  .val-unit {
    font-size: 11px;
    color: var(--text-dim, #7c7c84);
  }

  .custom-slider-track {
    position: relative;
    width: 100%;
    height: 18px;
    display: flex;
    align-items: center;
    cursor: pointer;
    touch-action: none;
    outline: none;
  }

  .custom-slider-rail {
    position: relative;
    width: 100%;
    height: 4px;
    border-radius: 999px;
    background: rgba(255, 255, 255, 0.16);
    overflow: hidden;
  }

  :global(.light-theme) .custom-slider-rail {
    background: rgba(0, 0, 0, 0.14);
  }

  .custom-slider-fill {
    height: 100%;
    border-radius: 999px;
    background: #ffffff;
    transition: width 0.14s ease-out;
  }

  .custom-slider-fill.dragging {
    transition: none;
  }

  :global(.light-theme) .custom-slider-fill {
    background: #181818;
  }

  .custom-slider-thumb {
    position: absolute;
    top: 50%;
    width: 14px;
    height: 14px;
    margin-left: -7px;
    border-radius: 50%;
    background: #ffffff;
    box-shadow: 0 1px 5px rgba(0, 0, 0, 0.45);
    transform: translateY(-50%) scale(1);
    pointer-events: none;
    transition:
      left 0.14s ease-out,
      transform 0.18s cubic-bezier(0.32, 1.28, 0.56, 1);
  }

  .custom-slider-thumb.dragging {
    transition: transform 0.18s cubic-bezier(0.32, 1.28, 0.56, 1);
    transform: translateY(-50%) scale(1.22);
  }

  .custom-slider-track:hover .custom-slider-thumb,
  .custom-slider-track:focus-visible .custom-slider-thumb {
    transform: translateY(-50%) scale(1.16);
  }

  :global(.light-theme) .custom-slider-thumb {
    background: #181818;
  }

  .grid-color-row {
    overflow: visible;
  }

  .grid-color-row:has(.color-dropdown-wrap.is-open) {
    position: relative;
    z-index: 60;
  }

  .goo-svg-defs {
    position: fixed;
    width: 0;
    height: 0;
    opacity: 0;
    pointer-events: none;
  }

  .grid-color-controls {
    display: flex;
    align-items: center;
    justify-content: flex-end;
  }

  .color-dropdown-wrap {
    --dd-surface: #0e0e0e;
    --dd-surface-hover: #161616;
    --dd-ring-gap: #0e0e0e;
    --dd-pill-w: 156px;
    --dd-pill-h: 42px;
    --dd-panel-w: 224px;
    --dd-panel-h: 100px;
    --dd-gap: 9px;
    --dd-custom-w: 112px;
    --dd-custom-h: 34px;
    --dd-custom-gap: 9px;
    --dd-popover-h: 244px;
    --dd-pad: 28px;
    --spring-open: cubic-bezier(0.32, 1.32, 0.56, 1);
    --spring-open: linear(
      0,
      0.055 5%,
      0.183 10%,
      0.342 15%,
      0.505 20%,
      0.731 28%,
      0.921 38%,
      1.015 48%,
      1.046 61%,
      1.032 75%,
      1.014 88%,
      1
    );
    --ease-close: cubic-bezier(0.4, 0, 0.2, 1);

    position: relative;
    width: var(--dd-pill-w);
    height: var(--dd-pill-h);
    z-index: 230;
  }

  .goo-bg-shadow-wrap {
    position: absolute;
    top: calc(-1 * var(--dd-pad));
    right: calc(-1 * var(--dd-pad));
    width: calc(var(--dd-panel-w) + var(--dd-pad) * 2);
    height: calc(
      var(--dd-pill-h) + var(--dd-gap) + var(--dd-panel-h) + var(--dd-custom-gap) +
      var(--dd-custom-h) + var(--dd-custom-gap) + var(--dd-popover-h) + var(--dd-pad) * 2
    );
    pointer-events: none;
    z-index: 1;
    filter: drop-shadow(0 0 0 rgba(0, 0, 0, 0));
    transition: filter 0.26s ease;
  }

  .color-dropdown-wrap.is-open .goo-bg-shadow-wrap {
    filter: drop-shadow(0 8px 14px rgba(0, 0, 0, 0.48));
  }

  :global(.light-theme) .color-dropdown-wrap.is-open .goo-bg-shadow-wrap {
    filter: drop-shadow(0 10px 20px rgba(0, 0, 0, 0.14));
  }

  .goo-bg-layer {
    position: relative;
    width: 100%;
    height: 100%;
    filter: url(#grid-color-goo);
  }

  .pill-bg {
    position: absolute;
    top: var(--dd-pad);
    right: var(--dd-pad);
    width: var(--dd-pill-w);
    height: var(--dd-pill-h);
    border-radius: 999px;
    background: var(--dd-surface);
    transition: background-color 0.18s ease, transform 0.16s ease;
  }

  .color-dropdown-wrap:has(.dropdown-pill-btn:hover) .pill-bg {
    background: var(--dd-surface-hover);
  }

  .color-dropdown-wrap:has(.dropdown-pill-btn:active) .pill-bg {
    transform: scale(0.975);
  }

  .panel-bg {
    position: absolute;
    top: calc(var(--dd-pad) + var(--dd-pill-h) + var(--dd-gap));
    right: var(--dd-pad);
    width: var(--dd-panel-w);
    height: var(--dd-panel-h);
    border-radius: 26px;
    background: var(--dd-surface);
    transform-origin: top right;
    transform: translate3d(-4px, -50px, 0) scale(0.56, 0.34);
    opacity: 0;
    will-change: transform, opacity;
    transition:
      transform 0.28s var(--ease-close),
      opacity 0.08s ease 0.2s;
  }

  .color-dropdown-wrap.is-open .panel-bg {
    transform: translate3d(0, 0, 0) scale(1);
    opacity: 1;
    transition:
      transform 0.44s var(--spring-open),
      opacity 0.04s linear 0s;
  }

  .custom-pill-bg {
    position: absolute;
    top: calc(var(--dd-pad) + var(--dd-pill-h) + var(--dd-gap) + var(--dd-panel-h) + var(--dd-custom-gap));
    right: var(--dd-pad);
    width: var(--dd-custom-w);
    height: var(--dd-custom-h);
    border-radius: 999px;
    background: var(--dd-surface);
    transform-origin: top right;
    transform: translate3d(0, -42px, 0) scale(0.72, 0.4);
    opacity: 0;
    will-change: transform, opacity;
    transition:
      transform 0.24s var(--ease-close),
      opacity 0.08s ease 0.16s,
      background-color 0.18s ease;
  }

  .color-dropdown-wrap.is-open .custom-pill-bg {
    transform: translate3d(0, 0, 0) scale(1);
    opacity: 1;
    transition:
      transform 0.44s var(--spring-open) 0.03s,
      opacity 0.04s linear 0.02s,
      background-color 0.18s ease;
  }

  .color-dropdown-wrap:has(.dropdown-custom-section .color-pill-btn:hover) .custom-pill-bg {
    background: var(--dd-surface-hover);
  }

  .custom-popover-bg {
    position: absolute;
    top: calc(
      var(--dd-pad) + var(--dd-pill-h) + var(--dd-gap) + var(--dd-panel-h) +
      var(--dd-custom-gap) + var(--dd-custom-h) + var(--dd-custom-gap)
    );
    right: var(--dd-pad);
    width: var(--dd-panel-w);
    height: var(--dd-popover-h);
    border-radius: 22px;
    background: var(--dd-surface);
    transform-origin: top right;
    transform: translate3d(0, -34px, 0) scale(0.72, 0.3);
    opacity: 0;
    will-change: transform, opacity;
    transition:
      transform 0.24s var(--ease-close),
      opacity 0.08s ease 0.16s;
  }

  .color-dropdown-wrap.is-open.custom-open .custom-popover-bg {
    transform: translate3d(0, 0, 0) scale(1);
    opacity: 1;
    transition:
      transform 0.42s var(--spring-open),
      opacity 0.04s linear 0s;
  }

  .dropdown-pill-btn {
    position: relative;
    z-index: 2;
    width: var(--dd-pill-w);
    height: var(--dd-pill-h);
    padding: 0 14px 0 13px;
    border-radius: 999px;
    border: none !important;
    outline: none !important;
    background: transparent;
    display: flex;
    align-items: center;
    gap: 10px;
    cursor: pointer;
    color: #f4f4f5;
    transition: transform 0.16s ease;
    box-shadow: none !important;
  }

  .dropdown-pill-btn:active {
    transform: scale(0.975);
  }

  .pill-dot {
    width: 14px;
    height: 14px;
    border-radius: 50%;
    flex-shrink: 0;
    transition: background-color 0.22s ease;
    box-shadow: inset 0 0 0 1px rgba(255, 255, 255, 0.08);
  }

  .pill-label {
    font-size: 14px;
    font-weight: 500;
    letter-spacing: -0.01em;
    color: #f4f4f5;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .pill-chevron {
    margin-left: auto;
    flex-shrink: 0;
    color: #9e9ea6;
    transform: rotate(0deg);
    transition: transform 0.38s var(--spring-open), color 0.18s ease;
  }

  .color-dropdown-wrap.is-open .pill-chevron {
    transform: rotate(180deg);
    color: #e4e4e7;
  }

  .dropdown-palette-panel {
    position: absolute;
    top: calc(var(--dd-pill-h) + var(--dd-gap));
    right: 0;
    width: var(--dd-panel-w);
    height: var(--dd-panel-h);
    padding: 15px;
    box-sizing: border-box;
    border-radius: 26px;
    z-index: 2;
    background: transparent;
    pointer-events: none;
    visibility: hidden;
    transform-origin: top right;
    transform: translate3d(-4px, -50px, 0) scale(0.56, 0.34);
    opacity: 0;
    filter: blur(8px);
    transition:
      transform 0.28s var(--ease-close),
      opacity 0.15s ease-in,
      filter 0.18s ease-in,
      visibility 0s linear 0.28s;
  }

  .color-dropdown-wrap.is-open .dropdown-palette-panel {
    pointer-events: auto;
    visibility: visible;
    transform: translate3d(0, 0, 0) scale(1);
    opacity: 1;
    filter: blur(0px);
    will-change: transform, opacity, filter;
    transition:
      transform 0.44s var(--spring-open),
      opacity 0.2s ease-out 0.04s,
      filter 0.24s ease-out 0.04s,
      visibility 0s linear 0s;
  }

  .dropdown-palette-grid {
    display: grid;
    grid-template-columns: repeat(5, 28px);
    gap: 14px 13.5px;
    justify-content: space-between;
  }

  .palette-color-dot {
    width: 28px;
    height: 28px;
    padding: 0;
    border-radius: 50%;
    border: none !important;
    outline: none !important;
    cursor: pointer;
    transition: transform 0.18s var(--spring-open), box-shadow 0.18s ease;
  }

  .palette-color-dot:hover {
    transform: scale(1.13);
  }

  .palette-color-dot:active {
    transform: scale(0.92);
  }

  .palette-color-dot.selected {
    box-shadow: 0 0 0 2.5px var(--dd-ring-gap), 0 0 0 4.5px #ffffff;
  }

  .dropdown-custom-section {
    position: absolute;
    top: calc(var(--dd-pill-h) + var(--dd-gap) + var(--dd-panel-h) + var(--dd-custom-gap));
    right: 0;
    z-index: 3;
    display: flex;
    flex-direction: column;
    align-items: flex-end;
    pointer-events: none;
    visibility: hidden;
    transform-origin: top right;
    transform: translate3d(0, -18px, 0) scale(0.86);
    opacity: 0;
    filter: blur(6px);
    transition:
      transform 0.22s var(--ease-close),
      opacity 0.14s ease-in,
      filter 0.16s ease-in,
      visibility 0s linear 0.22s;
  }

  .color-dropdown-wrap.is-open .dropdown-custom-section {
    pointer-events: auto;
    visibility: visible;
    transform: translate3d(0, 0, 0) scale(1);
    opacity: 1;
    filter: blur(0px);
    transition:
      transform 0.42s var(--spring-open) 0.04s,
      opacity 0.2s ease-out 0.05s,
      filter 0.22s ease-out 0.05s,
      visibility 0s linear 0s;
  }

  .dropdown-custom-section .color-pill-btn {
    width: var(--dd-custom-w);
    height: var(--dd-custom-h);
    padding: 0 12px 0 8px;
    justify-content: flex-start;
    background: transparent !important;
    border: none !important;
    outline: none !important;
    box-shadow: none !important;
  }

  .dropdown-custom-section .color-pill-btn:hover,
  .dropdown-custom-section .color-pill-btn.active {
    background: transparent !important;
  }

  .dropdown-custom-section .dd-hsv-popover {
    top: calc(var(--dd-custom-h) + var(--dd-custom-gap));
    right: 0;
    width: var(--dd-panel-w);
    height: var(--dd-popover-h);
    background: var(--dd-surface) !important;
    box-shadow: none !important;
    animation: none !important;
    pointer-events: none;
    visibility: hidden;
    transform-origin: top right;
    transform: translate3d(0, -34px, 0) scale(0.72, 0.3);
    opacity: 0;
    filter: blur(8px);
    transition:
      transform 0.24s var(--ease-close),
      opacity 0.14s ease-in,
      filter 0.16s ease-in,
      visibility 0s linear 0.24s;
  }

  .dropdown-custom-section .dd-hsv-popover.is-open {
    pointer-events: auto;
    visibility: visible;
    transform: translate3d(0, 0, 0) scale(1);
    opacity: 1;
    filter: blur(0px);
    transition:
      transform 0.42s var(--spring-open),
      opacity 0.18s ease-out 0.04s,
      filter 0.22s ease-out 0.04s,
      visibility 0s linear 0s;
  }

  .dropdown-custom-section .preset-row {
    justify-content: space-between;
    gap: 4px;
  }

  .dropdown-custom-section .preset-dot {
    width: 21px;
    height: 21px;
  }

  .dropdown-custom-section .preset-dot.selected {
    box-shadow: 0 0 0 2px var(--dd-ring-gap), 0 0 0 3.5px #ffffff;
  }

  :global(.light-theme) .color-dropdown-wrap {
    --dd-surface: #e5e5e5;
    --dd-surface-hover: #d4d4d4;
    --dd-ring-gap: #e5e5e5;
  }

  :global(.light-theme) .dropdown-pill-btn,
  :global(.light-theme) .pill-label {
    color: #181818;
  }

  :global(.light-theme) .pill-chevron {
    color: #71717a;
  }

  :global(.light-theme) .color-dropdown-wrap.is-open .pill-chevron {
    color: #181818;
  }

  :global(.light-theme) .palette-color-dot.selected {
    box-shadow: 0 0 0 2.5px var(--dd-ring-gap), 0 0 0 4.5px #181818;
  }

  :global(.light-theme) .hex-input-row {
    background: #e5e5e5 !important;
  }

  :global(.light-theme) .dropdown-custom-section .color-hex-text {
    color: #181818;
  }

  .liquid-switch {
    position: relative;
    width: 60px;
    height: 32px;
    padding: 3px;
    border-radius: 999px !important;
    border: none !important;
    outline: none !important;
    background: var(--bg-input, #242424);
    cursor: pointer;
    overflow: hidden;
    flex-shrink: 0;
    box-shadow: inset 0 1px 2px rgba(0, 0, 0, 0.28);
    transition:
      background 0.3s ease,
      transform 0.25s cubic-bezier(0.22, 1, 0.36, 1);
  }

  .liquid-switch:hover {
    background: var(--bg-hover, #2d2d2d);
  }

  .liquid-switch:active {
    transform: scale(0.96);
  }

  .liquid-switch-fill {
    position: absolute;
    inset: 0;
    border-radius: 999px !important;
    background: linear-gradient(
      135deg,
      rgba(255, 255, 255, 0.32) 0%,
      rgba(220, 220, 220, 0.24) 52%,
      rgba(255, 255, 255, 0.38) 100%
    );
    box-shadow: inset 0 1px 1px rgba(255, 255, 255, 0.42);
    opacity: 0;
    transform: translateX(-44px);
    transition:
      transform 0.48s cubic-bezier(0.22, 1, 0.36, 1),
      opacity 0.24s ease;
    pointer-events: none;
  }

  .liquid-switch.on .liquid-switch-fill {
    opacity: 1;
    transform: translateX(0);
    transition:
      transform 0.48s cubic-bezier(0.22, 1, 0.36, 1),
      opacity 0.16s ease;
  }

  :global(.light-theme) .liquid-switch-fill {
    background: linear-gradient(
      135deg,
      rgba(32, 32, 32, 0.88) 0%,
      rgba(54, 54, 54, 0.82) 100%
    );
    box-shadow: inset 0 1px 1px rgba(255, 255, 255, 0.22);
  }

  .liquid-switch-thumb {
    position: relative;
    z-index: 2;
    display: block;
    width: 26px;
    height: 26px;
    border-radius: 999px !important;
    background: #ffffff;
    box-shadow: 0 2px 8px rgba(0, 0, 0, 0.32), 0 0 1px rgba(0, 0, 0, 0.2);
    transform: translate3d(0, 0, 0) scaleX(1);
    transform-origin: center center;
    transition: transform 0.48s cubic-bezier(0.32, 1.28, 0.52, 1);
    pointer-events: none;
  }

  .liquid-switch.on .liquid-switch-thumb {
    transform: translate3d(28px, 0, 0) scaleX(1);
  }

  .liquid-switch.stretching .liquid-switch-thumb {
    transform: translate3d(0, 0, 0) scaleX(1.16) scaleY(0.94);
  }

  .liquid-switch.on.stretching .liquid-switch-thumb {
    transform: translate3d(28px, 0, 0) scaleX(1.16) scaleY(0.94);
  }

  .sb-settings-collapse {
    display: grid;
    grid-template-rows: 0fr;
    opacity: 0;
    transform: translateY(-6px);
    pointer-events: none;
    transition:
      grid-template-rows 0.46s cubic-bezier(0.22, 1, 0.36, 1),
      opacity 0.32s cubic-bezier(0.22, 1, 0.36, 1),
      transform 0.42s cubic-bezier(0.22, 1, 0.36, 1);
  }

  .sb-settings-collapse.open {
    grid-template-rows: 1fr;
    opacity: 1;
    transform: translateY(0);
    pointer-events: auto;
  }

  .sb-settings-collapse-inner {
    min-height: 0;
    overflow: hidden;
  }

  .frame-settings-wrap.open .photo-settings-chevron {
    transform: rotate(180deg);
    color: var(--text, #ffffff);
  }

  .sb-color-collapse {
    display: grid;
    grid-template-rows: 0fr;
    opacity: 0;
    transform: translateY(-6px);
    pointer-events: none;
    transition:
      grid-template-rows 0.46s cubic-bezier(0.22, 1, 0.36, 1),
      opacity 0.32s cubic-bezier(0.22, 1, 0.36, 1),
      transform 0.42s cubic-bezier(0.22, 1, 0.36, 1);
  }

  .sb-color-collapse.open {
    grid-template-rows: 1fr;
    opacity: 1;
    transform: translateY(0);
    pointer-events: auto;
  }

  .sb-color-collapse-inner {
    min-height: 0;
    overflow: hidden;
  }

  .sb-color-collapse.allow-overflow,
  .sb-color-collapse.allow-overflow .sb-color-collapse-inner {
    overflow: visible;
  }

  .sb-top-row {
    border-bottom: none !important;
  }

  .bm-goo-shadow-wrap,
  .cp-goo-shadow-wrap,
  .goo-bg-shadow-wrap {
    display: none !important;
  }

  .bg-mode-dropdown {
    --bm-pill-h: 36px;
    --bm-surface: rgba(44, 44, 44, 0.58);
    --bm-surface-hover: rgba(58, 58, 58, 0.68);
  }

  .color-dropdown-wrap {
    --dd-pill-h: 36px;
    --dd-surface: rgba(44, 44, 44, 0.58);
    --dd-surface-hover: rgba(58, 58, 58, 0.68);
    --dd-ring-gap: rgba(40, 40, 40, 0.9);
  }

  .color-picker-wrap {
    --cp-surface: rgba(44, 44, 44, 0.58);
    --cp-surface-hover: rgba(58, 58, 58, 0.68);
  }

  .bm-pill-btn,
  .dropdown-pill-btn,
  .cp-pill-trigger,
  .dropdown-custom-section .color-pill-btn {
    background: rgba(52, 52, 52, 0.48) !important;
    backdrop-filter: blur(16px);
    -webkit-backdrop-filter: blur(16px);
  }

  .bm-pill-btn:hover,
  .dropdown-pill-btn:hover,
  .cp-pill-trigger:hover,
  .dropdown-custom-section .color-pill-btn:hover {
    background: rgba(68, 68, 68, 0.62) !important;
  }

  .bm-panel,
  .dropdown-palette-panel,
  .cp-hsv-popover,
  .dropdown-custom-section .dd-hsv-popover {
    background: rgba(38, 38, 38, 0.68) !important;
    box-shadow: 0 14px 36px rgba(0, 0, 0, 0.42) !important;
  }

  .bg-mode-dropdown.is-open .bm-panel,
  .color-dropdown-wrap.is-open .dropdown-palette-panel,
  .cp-hsv-popover.is-open,
  .dropdown-custom-section .dd-hsv-popover.is-open {
    backdrop-filter: blur(26px);
    -webkit-backdrop-filter: blur(26px);
  }

  .bm-panel,
  .bg-mode-dropdown.is-open .bm-panel {
    background: rgba(24, 24, 24, 0.95) !important;
    backdrop-filter: blur(28px);
    -webkit-backdrop-filter: blur(28px);
    box-shadow: 0 16px 40px rgba(0, 0, 0, 0.52) !important;
  }

  .hex-input-row {
    background: rgba(255, 255, 255, 0.08) !important;
  }

  :global(.light-theme) .bg-mode-dropdown,
  :global(.light-theme) .color-dropdown-wrap,
  :global(.light-theme) .color-picker-wrap {
    --bm-surface: rgba(238, 238, 238, 0.74);
    --bm-surface-hover: rgba(250, 250, 250, 0.86);
    --dd-surface: rgba(238, 238, 238, 0.74);
    --dd-surface-hover: rgba(250, 250, 250, 0.86);
    --cp-surface: rgba(238, 238, 238, 0.74);
    --cp-surface-hover: rgba(250, 250, 250, 0.86);
    --dd-ring-gap: rgba(238, 238, 238, 0.9);
  }

  :global(.light-theme) .bm-pill-btn,
  :global(.light-theme) .dropdown-pill-btn,
  :global(.light-theme) .cp-pill-trigger,
  :global(.light-theme) .dropdown-custom-section .color-pill-btn {
    background: rgba(235, 235, 235, 0.68) !important;
  }

  :global(.light-theme) .bm-pill-btn:hover,
  :global(.light-theme) .dropdown-pill-btn:hover,
  :global(.light-theme) .cp-pill-trigger:hover,
  :global(.light-theme) .dropdown-custom-section .color-pill-btn:hover {
    background: rgba(248, 248, 248, 0.84) !important;
  }

  :global(.light-theme) .bm-panel,
  :global(.light-theme) .dropdown-palette-panel,
  :global(.light-theme) .cp-hsv-popover,
  :global(.light-theme) .dropdown-custom-section .dd-hsv-popover {
    background: rgba(238, 238, 238, 0.78) !important;
    box-shadow: 0 12px 28px rgba(0, 0, 0, 0.12) !important;
  }

  :global(.light-theme) .bm-panel,
  :global(.light-theme) .bg-mode-dropdown.is-open .bm-panel {
    background: rgba(244, 244, 244, 0.96) !important;
    box-shadow: 0 14px 32px rgba(0, 0, 0, 0.14) !important;
  }

  :global(.light-theme) .hex-input-row {
    background: rgba(0, 0, 0, 0.06) !important;
  }
</style>