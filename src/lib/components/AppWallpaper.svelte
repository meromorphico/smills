<script lang="ts">
  import { onDestroy, untrack } from 'svelte';
  import { appearance } from '../stores/appearance';
  import SmillsDitherBg from './SmillsDitherBg.svelte';
  import FlickeringGrid from './FlickeringGrid.svelte';
  import HorizonGlow from './HorizonGlow.svelte';
  import AmbientWallpaper, { type AmbientMode } from './AmbientWallpaper.svelte';

  let {
    photoTransitionHidden = false,
    dimmed = false,
    revealReady = true,
  }: {
    photoTransitionHidden?: boolean;
    dimmed?: boolean;
    revealReady?: boolean;
  } = $props();

  const AMBIENT_MODES = new Set<string>(['rays', 'mesh', 'topo', 'silk', 'dust']);

  const bgType = $derived($appearance.bgType);
  const bgPhoto = $derived($appearance.bgPhoto);

  interface AmbientSlot {
    id: number;
    mode: AmbientMode;
    visible: boolean;
  }

  interface SlotTimers {
    raf1: number | null;
    raf2: number | null;
    revealTimer: ReturnType<typeof setTimeout> | null;
    hideTimer: ReturnType<typeof setTimeout> | null;
  }

  let activePhoto = $state<string | null>(untrack(() => $appearance.bgType) === 'photo' ? untrack(() => $appearance.bgPhoto) : null);
  let isPhotoVisible = $state(false);
  let hideTimer: ReturnType<typeof setTimeout> | null = null;
  let revealTimer: ReturnType<typeof setTimeout> | null = null;
  let raf1: number | null = null;
  let raf2: number | null = null;

  let gridMounted = $state(untrack(() => $appearance.bgType) === 'grid');
  let isGridVisible = $state(false);
  let gridHideTimer: ReturnType<typeof setTimeout> | null = null;
  let gridRevealTimer: ReturnType<typeof setTimeout> | null = null;
  let gridRaf1: number | null = null;
  let gridRaf2: number | null = null;

  let horizonMounted = $state(untrack(() => $appearance.bgType) === 'horizon');
  let isHorizonVisible = $state(false);
  let horizonHideTimer: ReturnType<typeof setTimeout> | null = null;
  let horizonRevealTimer: ReturnType<typeof setTimeout> | null = null;
  let horizonRaf1: number | null = null;
  let horizonRaf2: number | null = null;

  let ambientSlots = $state<AmbientSlot[]>([]);
  let nextSlotId = 1;
  const slotTimers = new Map<number, SlotTimers>();

  const photoBrightness = $derived($appearance.photoBrightness ?? 50);
  const photoPixelation = $derived($appearance.photoPixelation ?? 50);

  const photoExposure = $derived(0.78 * (photoBrightness / 50));

  const photoPixelSize = $derived.by(() => {
    if (photoPixelation <= 10) return 1.0;
    if (photoPixelation <= 50) return 2.0;
    const t = (photoPixelation - 50) / 50;
    return Math.round(2 + t * 6);
  });

  const photoColorLevels = $derived.by(() => {
    if (photoPixelation <= 50) {
      const t = photoPixelation / 50;
      return 24.0 - t * 12.0;
    }
    const t = (photoPixelation - 50) / 50;
    return 12.0 - t * 6.0;
  });

  const photoShadowNoise = $derived.by(() => {
    if (photoPixelation <= 50) {
      return 0.015 * (photoPixelation / 50);
    }
    const t = (photoPixelation - 50) / 50;
    return 0.015 + t * 0.015;
  });

  const photoGridStrength = $derived.by(() => {
    if (photoPixelation <= 50) {
      return 0.12 * (photoPixelation / 50);
    }
    const t = (photoPixelation - 50) / 50;
    return 0.12 + t * 0.18;
  });

  const photoDitherMix = $derived.by(() => {
    if (photoPixelation >= 35) return 1.0;
    return Math.max(0, photoPixelation / 35);
  });

  function clearPhotoTimers() {
    if (hideTimer) {
      clearTimeout(hideTimer);
      hideTimer = null;
    }
    if (revealTimer) {
      clearTimeout(revealTimer);
      revealTimer = null;
    }
    if (raf1 !== null) {
      cancelAnimationFrame(raf1);
      raf1 = null;
    }
    if (raf2 !== null) {
      cancelAnimationFrame(raf2);
      raf2 = null;
    }
  }

  function clearGridTimers() {
    if (gridHideTimer) {
      clearTimeout(gridHideTimer);
      gridHideTimer = null;
    }
    if (gridRevealTimer) {
      clearTimeout(gridRevealTimer);
      gridRevealTimer = null;
    }
    if (gridRaf1 !== null) {
      cancelAnimationFrame(gridRaf1);
      gridRaf1 = null;
    }
    if (gridRaf2 !== null) {
      cancelAnimationFrame(gridRaf2);
      gridRaf2 = null;
    }
  }

  function clearHorizonTimers() {
    if (horizonHideTimer) {
      clearTimeout(horizonHideTimer);
      horizonHideTimer = null;
    }
    if (horizonRevealTimer) {
      clearTimeout(horizonRevealTimer);
      horizonRevealTimer = null;
    }
    if (horizonRaf1 !== null) {
      cancelAnimationFrame(horizonRaf1);
      horizonRaf1 = null;
    }
    if (horizonRaf2 !== null) {
      cancelAnimationFrame(horizonRaf2);
      horizonRaf2 = null;
    }
  }

  function getOrCreateSlotTimers(id: number): SlotTimers {
    let t = slotTimers.get(id);
    if (!t) {
      t = { raf1: null, raf2: null, revealTimer: null, hideTimer: null };
      slotTimers.set(id, t);
    }
    return t;
  }

  function clearSlotTimers(id: number) {
    const t = slotTimers.get(id);
    if (!t) return;
    if (t.raf1 !== null) {
      cancelAnimationFrame(t.raf1);
      t.raf1 = null;
    }
    if (t.raf2 !== null) {
      cancelAnimationFrame(t.raf2);
      t.raf2 = null;
    }
    if (t.revealTimer) {
      clearTimeout(t.revealTimer);
      t.revealTimer = null;
    }
    if (t.hideTimer) {
      clearTimeout(t.hideTimer);
      t.hideTimer = null;
    }
  }

  function scheduleSlotReveal(id: number, mode: AmbientMode) {
    clearSlotTimers(id);
    if (!revealReady) return;
    const t = getOrCreateSlotTimers(id);
    t.raf1 = requestAnimationFrame(() => {
      t.raf1 = null;
      t.raf2 = requestAnimationFrame(() => {
        t.raf2 = null;
        t.revealTimer = setTimeout(() => {
          t.revealTimer = null;
          if (revealReady && untrack(() => $appearance.bgType) === mode) {
            ambientSlots = ambientSlots.map(s => (s.id === id ? { ...s, visible: true } : s));
          }
        }, 40);
      });
    });
  }

  function scheduleSlotHide(id: number) {
    clearSlotTimers(id);
    ambientSlots = ambientSlots.map(s => (s.id === id ? { ...s, visible: false } : s));
    const t = getOrCreateSlotTimers(id);
    t.hideTimer = setTimeout(() => {
      t.hideTimer = null;
      slotTimers.delete(id);
      ambientSlots = ambientSlots.filter(s => s.id !== id);
    }, 660);
  }

  function getAmbientColor(mode: AmbientMode): string {
    const app = $appearance;
    switch (mode) {
      case 'rays':
        return app.raysColor || '#6366F1';
      case 'mesh':
        return app.meshColor || '#8B5CF6';
      case 'topo':
        return app.topoColor || '#14B8A6';
      case 'silk':
        return app.silkColor || '#EC4899';
      case 'dust':
        return app.dustColor || '#F59E0B';
    }
  }

  function triggerSmoothReveal() {
    clearPhotoTimers();
    if (!revealReady) return;
    raf1 = requestAnimationFrame(() => {
      raf2 = requestAnimationFrame(() => {
        revealTimer = setTimeout(() => {
          const curType = untrack(() => $appearance.bgType);
          const curPhoto = untrack(() => $appearance.bgPhoto);
          if (revealReady && curType === 'photo' && curPhoto === activePhoto) {
            isPhotoVisible = true;
          }
        }, 45);
      });
    });
  }

  function triggerGridReveal() {
    clearGridTimers();
    if (!revealReady) return;
    gridRaf1 = requestAnimationFrame(() => {
      gridRaf2 = requestAnimationFrame(() => {
        gridRevealTimer = setTimeout(() => {
          if (revealReady && untrack(() => $appearance.bgType) === 'grid') {
            isGridVisible = true;
          }
        }, 40);
      });
    });
  }

  function triggerHorizonReveal() {
    clearHorizonTimers();
    if (!revealReady) return;
    horizonRaf1 = requestAnimationFrame(() => {
      horizonRaf2 = requestAnimationFrame(() => {
        horizonRevealTimer = setTimeout(() => {
          if (revealReady && untrack(() => $appearance.bgType) === 'horizon') {
            isHorizonVisible = true;
          }
        }, 35);
      });
    });
  }

  $effect(() => {
    const targetUrl = bgType === 'photo' ? bgPhoto : null;
    const canReveal = revealReady;
    if (targetUrl) {
      if (activePhoto !== targetUrl) {
        isPhotoVisible = false;
        activePhoto = targetUrl;
      }
      if (!canReveal) {
        clearPhotoTimers();
        isPhotoVisible = false;
      } else if (hideTimer || (activePhoto === targetUrl && !isPhotoVisible)) {
        clearPhotoTimers();
        triggerSmoothReveal();
      }
    } else {
      clearPhotoTimers();
      isPhotoVisible = false;
      hideTimer = setTimeout(() => {
        if (!isPhotoVisible) {
          activePhoto = null;
        }
      }, 650);
    }
  });

  $effect(() => {
    const wantGrid = bgType === 'grid';
    const canReveal = revealReady;
    if (wantGrid) {
      if (!gridMounted) {
        isGridVisible = false;
        gridMounted = true;
      }
      if (canReveal) {
        triggerGridReveal();
      } else {
        clearGridTimers();
        isGridVisible = false;
      }
    } else {
      clearGridTimers();
      isGridVisible = false;
      gridHideTimer = setTimeout(() => {
        if (!isGridVisible && untrack(() => $appearance.bgType) !== 'grid') {
          gridMounted = false;
        }
      }, 650);
    }
  });

  $effect(() => {
    const wantHorizon = bgType === 'horizon';
    const canReveal = revealReady;
    if (wantHorizon) {
      if (!horizonMounted) {
        isHorizonVisible = false;
        horizonMounted = true;
      }
      if (canReveal) {
        triggerHorizonReveal();
      } else {
        clearHorizonTimers();
        isHorizonVisible = false;
      }
    } else {
      clearHorizonTimers();
      isHorizonVisible = false;
      horizonHideTimer = setTimeout(() => {
        if (!isHorizonVisible && untrack(() => $appearance.bgType) !== 'horizon') {
          horizonMounted = false;
        }
      }, 660);
    }
  });

  $effect(() => {
    const currentBg = bgType;
    const canReveal = revealReady;
    const targetAmbient: AmbientMode | null = AMBIENT_MODES.has(currentBg)
      ? (currentBg as AmbientMode)
      : null;

    untrack(() => {

      const remainingSlots: AmbientSlot[] = [];
      for (const slot of ambientSlots) {
        if (!slot.visible && slot.mode !== targetAmbient) {
          clearSlotTimers(slot.id);
          slotTimers.delete(slot.id);
        } else {
          remainingSlots.push(slot);
        }
      }
      ambientSlots = remainingSlots;

      let existingTarget: AmbientSlot | null = null;
      for (const slot of ambientSlots) {
        if (targetAmbient && slot.mode === targetAmbient) {
          existingTarget = slot;
        } else {
          scheduleSlotHide(slot.id);
        }
      }

      if (targetAmbient) {
        let targetId: number;
        if (existingTarget) {
          targetId = existingTarget.id;
        } else {
          targetId = nextSlotId++;
          ambientSlots = [...ambientSlots, { id: targetId, mode: targetAmbient, visible: false }];
        }
        if (canReveal) {
          scheduleSlotReveal(targetId, targetAmbient);
        } else {
          clearSlotTimers(targetId);
          ambientSlots = ambientSlots.map(s => (s.id === targetId ? { ...s, visible: false } : s));
        }
      }
    });
  });

  onDestroy(() => {
    clearPhotoTimers();
    clearGridTimers();
    clearHorizonTimers();
    for (const id of slotTimers.keys()) {
      clearSlotTimers(id);
    }
    slotTimers.clear();
  });
</script>

<div class="app-wallpaper-layer" aria-hidden="true">
  <div class="wallpaper-inner" class:dimmed>
    <div class="wallpaper-color-wrap" class:visible={revealReady}></div>

    {#if activePhoto}
      <div class="wallpaper-photo-wrap" class:visible={isPhotoVisible && !photoTransitionHidden}>
        <SmillsDitherBg
          imageUrl={activePhoto}
          exposure={photoExposure}
          pixelSize={photoPixelSize}
          colorLevels={photoColorLevels}
          shadowNoise={photoShadowNoise}
          gridStrength={photoGridStrength}
          ditherMix={photoDitherMix}
          onready={triggerSmoothReveal}
        />
      </div>
    {/if}

    {#if gridMounted}
      <div class="wallpaper-grid-wrap" class:visible={isGridVisible}>
        <FlickeringGrid color={$appearance.gridColor || '#D97736'} />
      </div>
    {/if}

    {#if horizonMounted}
      <div class="wallpaper-horizon-wrap" class:visible={isHorizonVisible}>
        <HorizonGlow
          color={$appearance.horizonColor || '#737373'}
          visible={isHorizonVisible}
        />
      </div>
    {/if}

    {#each ambientSlots as slot (slot.id)}
      <div class="wallpaper-ambient-wrap" class:visible={slot.visible}>
        <AmbientWallpaper
          mode={slot.mode}
          color={getAmbientColor(slot.mode)}
          visible={slot.visible}
        />
      </div>
    {/each}
  </div>
</div>

<style>
  .app-wallpaper-layer {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    pointer-events: none;
    z-index: 0;
    overflow: hidden;
    border-radius: inherit;
  }

  .wallpaper-inner {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    opacity: 1;
    transition: opacity 160ms cubic-bezier(0.22, 1, 0.36, 1);
    will-change: opacity;
  }

  .wallpaper-inner.dimmed {
    opacity: 0;
    transition: opacity 130ms ease-in;
  }

  .app-wallpaper-layer :global(canvas) {
    display: block;
    width: 100%;
    height: 100%;
  }

  .wallpaper-color-wrap {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    opacity: 0;
    transform: scale(1.016);
    transition:
      opacity 0.72s cubic-bezier(0.22, 1, 0.36, 1),
      transform 0.92s cubic-bezier(0.22, 1, 0.36, 1),
      background-color 0.45s cubic-bezier(0.16, 1, 0.3, 1);
  }

  .wallpaper-color-wrap.visible {
    opacity: 1;
    transform: scale(1);
  }

  .wallpaper-photo-wrap {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    opacity: 0;
    transform: scale(1.028);
    filter: blur(6px);
    transition:
      opacity 0.44s cubic-bezier(0.4, 0, 0.2, 1),
      transform 0.44s cubic-bezier(0.4, 0, 0.2, 1),
      filter 0.44s cubic-bezier(0.4, 0, 0.2, 1);
    will-change: opacity, transform, filter;
  }

  .wallpaper-photo-wrap.visible {
    opacity: 1;
    transform: scale(1);
    filter: blur(0px);
    transition:
      opacity 1.05s cubic-bezier(0.22, 1, 0.36, 1),
      transform 1.25s cubic-bezier(0.22, 1, 0.36, 1),
      filter 0.95s cubic-bezier(0.22, 1, 0.36, 1);
  }

  .wallpaper-grid-wrap {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    opacity: 0;
    transform: scale(1.024);
    filter: blur(4px);
    transition:
      opacity 0.6s cubic-bezier(0.4, 0, 0.2, 1),
      transform 0.6s cubic-bezier(0.4, 0, 0.2, 1),
      filter 0.6s cubic-bezier(0.4, 0, 0.2, 1);
    will-change: opacity, transform, filter;
  }

  .wallpaper-grid-wrap.visible {
    opacity: 1;
    transform: scale(1);
    filter: blur(0px);
    transition:
      opacity 1.55s cubic-bezier(0.22, 1, 0.36, 1),
      transform 1.75s cubic-bezier(0.22, 1, 0.36, 1),
      filter 1.25s cubic-bezier(0.22, 1, 0.36, 1);
  }

  .wallpaper-horizon-wrap,
  .wallpaper-ambient-wrap {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    opacity: 0;
    transition: opacity 0.56s cubic-bezier(0.4, 0, 0.2, 1);
    will-change: opacity;
  }

  .wallpaper-horizon-wrap.visible,
  .wallpaper-ambient-wrap.visible {
    opacity: 1;
    transition: opacity 0.38s cubic-bezier(0.22, 1, 0.36, 1);
  }
</style>