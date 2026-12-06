
function cubicBezierY(t: number, x1 = 0.38, y1 = 0.04, x2 = 0.16, y2 = 1): number {
  if (t <= 0) return 0;
  if (t >= 1) return 1;

  const sampleX = (u: number) => {
    const inv = 1 - u;
    return 3 * inv * inv * u * x1 + 3 * inv * u * u * x2 + u * u * u;
  };
  const sampleDX = (u: number) => {
    const inv = 1 - u;
    return 3 * inv * inv * x1 + 6 * inv * u * (x2 - x1) + 3 * u * u * (1 - x2);
  };
  const sampleY = (u: number) => {
    const inv = 1 - u;
    return 3 * inv * inv * u * y1 + 3 * inv * u * u * y2 + u * u * u;
  };

  let u = t;
  for (let i = 0; i < 6; i++) {
    const dx = sampleDX(u);
    if (Math.abs(dx) < 1e-6) break;
    u = Math.max(0, Math.min(1, u - (sampleX(u) - t) / dx));
  }
  return sampleY(u);
}

export function smoothAccelDecel(t: number): number {
  return cubicBezierY(t, 0.38, 0.04, 0.16, 1);
}

export interface SmoothScrollHandle {
  cancel: () => void;
}

export function animateScrollToBottom(
  el: HTMLElement,
  opts?: { durationMs?: number; onComplete?: () => void },
): SmoothScrollHandle {
  let rafId = 0;
  let cancelled = false;

  const startTop = el.scrollTop;
  const initialDist = Math.max(0, el.scrollHeight - el.clientHeight - startTop);
  const duration =
    opts?.durationMs ?? Math.min(720, Math.max(440, 400 + initialDist * 0.12));
  const startTime = performance.now();

  const step = (now: number) => {
    if (cancelled) return;
    const elapsed = now - startTime;
    const t = Math.min(1, elapsed / duration);
    const eased = cubicBezierY(t);
    const liveTarget = Math.max(0, el.scrollHeight - el.clientHeight);
    el.scrollTop = startTop + (liveTarget - startTop) * eased;

    if (t < 1) {
      rafId = requestAnimationFrame(step);
    } else {
      el.scrollTop = Math.max(0, el.scrollHeight - el.clientHeight);
      opts?.onComplete?.();
    }
  };

  rafId = requestAnimationFrame(step);

  return {
    cancel() {
      if (cancelled) return;
      cancelled = true;
      if (rafId) cancelAnimationFrame(rafId);
    },
  };
}
