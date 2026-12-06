
export function easeInOutQuart(t: number): number {
  return t < 0.5 ? 8 * t * t * t * t : 1 - Math.pow(-2 * t + 2, 4) / 2;
}

export function sliderPct(val: number, min: number, max: number): string {
  if (max <= min) return '0%';
  const p = Math.max(0, Math.min(100, ((val - min) / (max - min)) * 100));
  return `${p.toFixed(2)}%`;
}

export function createSliderAnimator(opts: {
  min: number;
  step: number;
  duration?: number;
  throttleMs?: number;
  getVisual: () => number;
  onVisual: (val: number) => void;
  onSnapped: (val: number) => void;
  onStateChange?: (animating: boolean) => void;
}) {
  let rafId: number | null = null;
  const duration = opts.duration ?? 640;
  const throttleMs = opts.throttleMs ?? 50;

  function stop() {
    if (rafId !== null) {
      cancelAnimationFrame(rafId);
      rafId = null;
    }
    opts.onStateChange?.(false);
  }

  function animateTo(target: number, max: number) {
    stop();
    if (!Number.isFinite(target) || !Number.isFinite(max) || max <= opts.min || opts.step <= 0) {
      return;
    }
    const clampedTarget = Math.min(max, Math.max(opts.min, target));
    const rawStart = opts.getVisual();
    const startVal = Number.isFinite(rawStart) ? rawStart : clampedTarget;
    if (Math.abs(clampedTarget - startVal) < Math.min(0.5, opts.step * 0.25)) {
      opts.onVisual(clampedTarget);
      opts.onSnapped(clampedTarget);
      return;
    }

    opts.onStateChange?.(true);
    const startTime = performance.now();
    let lastStepMs = 0;

    function tick(now: number) {
      const progress = duration > 0 ? Math.min(1, Math.max(0, (now - startTime) / duration)) : 1;
      const eased = easeInOutQuart(progress);
      const raw = startVal + (clampedTarget - startVal) * eased;
      opts.onVisual(raw);

      if (progress < 1) {
        if (now - lastStepMs >= throttleMs) {
          lastStepMs = now;
          const snapped = Math.min(
            max,
            Math.max(opts.min, Math.round(raw / opts.step) * opts.step),
          );
          opts.onSnapped(snapped);
        }
        rafId = requestAnimationFrame(tick);
      } else {
        rafId = null;
        opts.onStateChange?.(false);
        opts.onVisual(clampedTarget);
        opts.onSnapped(clampedTarget);
      }
    }

    rafId = requestAnimationFrame(tick);
  }

  return { animateTo, stop };
}
