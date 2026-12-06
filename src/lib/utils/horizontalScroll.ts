export function animateHorizontalScroll(
  el: HTMLElement,
  deltaX: number,
  durationMs = 340,
): { cancel: () => void } {
  const startLeft = el.scrollLeft;
  const maxLeft = Math.max(0, el.scrollWidth - el.clientWidth);
  const targetLeft = Math.max(0, Math.min(maxLeft, startLeft + deltaX));
  const change = targetLeft - startLeft;
  if (Math.abs(change) < 1) {
    return { cancel: () => {} };
  }

  let rafId = 0;
  let cancelled = false;
  const startTime = performance.now();

  const easeInOutCubic = (t: number) =>
    t < 0.5 ? 4 * t * t * t : 1 - Math.pow(-2 * t + 2, 3) / 2;

  const step = (now: number) => {
    if (cancelled) return;
    const elapsed = now - startTime;
    const progress = Math.min(1, elapsed / durationMs);
    el.scrollLeft = startLeft + change * easeInOutCubic(progress);
    if (progress < 1) {
      rafId = requestAnimationFrame(step);
    }
  };

  rafId = requestAnimationFrame(step);
  return {
    cancel: () => {
      cancelled = true;
      if (rafId) cancelAnimationFrame(rafId);
    },
  };
}
