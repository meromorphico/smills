import { cubicOut } from 'svelte/easing';
import type { TransitionConfig } from 'svelte/transition';

export function portal(node: HTMLElement, target: HTMLElement = document.body) {
  target.appendChild(node);
  return {
    destroy() {
      if (node.parentNode === target) {
        target.removeChild(node);
      }
    }
  };
}

export function blurFade(
  node: Element,
  {
    duration = 220,
    blur = 6,
    scale = 0.975,
    x = 0,
    y = 0
  }: {
    duration?: number;
    blur?: number;
    scale?: number;
    x?: number;
    y?: number;
  } = {}
): TransitionConfig {
  const style = getComputedStyle(node);
  const targetOpacity = +style.opacity || 1;
  const baseTransform = style.transform === 'none' ? '' : style.transform;

  return {
    duration,
    easing: cubicOut,
    css: (t, u) => `
      opacity: ${(t * targetOpacity).toFixed(3)};
      filter: ${u > 0.01 ? `blur(${(u * blur).toFixed(2)}px)` : 'none'};
      transform: ${baseTransform} translate3d(${(u * x).toFixed(1)}px, ${(u * y).toFixed(1)}px, 0) scale(${(scale + (1 - scale) * t).toFixed(4)});
    `
  };
}
