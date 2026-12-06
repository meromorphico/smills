import { cubicOut } from 'svelte/easing';

export function smoothReveal(
  node: HTMLElement,
  { duration = 240 }: { duration?: number } = {},
) {
  const style = getComputedStyle(node);
  const height = node.offsetHeight;
  const paddingTop = parseFloat(style.paddingTop) || 0;
  const paddingBottom = parseFloat(style.paddingBottom) || 0;
  const marginTop = parseFloat(style.marginTop) || 0;
  const marginBottom = parseFloat(style.marginBottom) || 0;

  return {
    duration,
    easing: cubicOut,
    css: (t: number, u: number) =>
      `overflow: hidden;` +
      `height: ${(t * height).toFixed(2)}px;` +
      `padding-top: ${(t * paddingTop).toFixed(2)}px;` +
      `padding-bottom: ${(t * paddingBottom).toFixed(2)}px;` +
      `margin-top: ${(t * marginTop).toFixed(2)}px;` +
      `margin-bottom: ${(t * marginBottom).toFixed(2)}px;` +
      `opacity: ${Math.min(1, t * 1.15).toFixed(3)};` +
      `filter: blur(${(u * 4).toFixed(2)}px);` +
      `transform: translate3d(0, ${(u * -3).toFixed(2)}px, 0);`,
  };
}
