<script lang="ts">
  import { onMount, type Snippet } from 'svelte';

  let {
    children,
    class: className = '',
    style = '',
    direction = 'down',
    align = 'start',
    role = 'menu',
    onclick,
  }: {
    children: Snippet;
    class?: string;
    style?: string;
    direction?: 'down' | 'up';
    align?: 'start' | 'end';
    role?: string;
    onclick?: (e: MouseEvent) => void;
  } = $props();

  let trayEl = $state<HTMLDivElement>();
  let hlY = $state(0);
  let hlH = $state(0);
  let hlVisible = $state(false);
  let hlDanger = $state(false);
  let hlAnimate = $state(false);

  function springSnap(t: number): number {
    if (t <= 0) return 0;
    if (t >= 1) return 1;
    return 1 - Math.exp(-6.6 * t) * Math.cos(7.2 * t);
  }

  function easeInQuad(t: number): number {
    return t * t;
  }

  function trayIn(_node: HTMLElement) {
    const yOffset = direction === 'up' ? 7 : -7;
    return {
      duration: 300,
      easing: springSnap,
      css: (t: number, u: number) => {
        const op = Math.min(1, Math.max(0, t * 1.55));
        const blur = Math.max(0, u * 5);
        const scale = 0.89 + 0.11 * t;
        const y = yOffset * u;
        return `transform: translate3d(0, ${y.toFixed(2)}px, 0) scale(${scale.toFixed(4)}); opacity: ${op.toFixed(3)}; filter: blur(${blur.toFixed(2)}px);`;
      },
    };
  }

  function trayOut(_node: HTMLElement) {
    const yOffset = direction === 'up' ? 5 : -5;
    return {
      duration: 135,
      easing: easeInQuad,
      css: (t: number, u: number) => {
        const scale = 0.93 + 0.07 * t;
        const y = yOffset * u;
        const blur = u * 3.5;
        return `transform: translate3d(0, ${y.toFixed(2)}px, 0) scale(${scale.toFixed(4)}); opacity: ${t.toFixed(3)}; filter: blur(${blur.toFixed(2)}px);`;
      },
    };
  }

  function getOffsetTopWithin(el: HTMLElement, ancestor: HTMLElement): number {
    let top = 0;
    let cur: HTMLElement | null = el;
    while (cur && cur !== ancestor) {
      top += cur.offsetTop - (cur.scrollTop || 0);
      cur = cur.offsetParent as HTMLElement | null;
    }
    return top;
  }

  function isItemDisabled(el: HTMLElement): boolean {
    return (
      el.hasAttribute('disabled') ||
      el.getAttribute('aria-disabled') === 'true' ||
      el.classList.contains('disabled-item')
    );
  }

  function updateHighlight(e: MouseEvent) {
    if (!trayEl) return;
    const target = (e.target as HTMLElement | null)?.closest('[data-popover-item]') as HTMLElement | null;
    if (!target || !trayEl.contains(target) || isItemDisabled(target)) {
      hlVisible = false;
      return;
    }

    const top = getOffsetTopWithin(target, trayEl);
    const height = target.offsetHeight;
    if (height <= 0) return;

    const danger = target.classList.contains('danger') || target.hasAttribute('data-popover-danger');

    if (!hlVisible) {
      hlAnimate = false;
      hlY = top;
      hlH = height;
      hlDanger = danger;
      requestAnimationFrame(() => {
        hlAnimate = true;
        hlVisible = true;
      });
    } else {
      hlAnimate = true;
      hlY = top;
      hlH = height;
      hlDanger = danger;
    }
  }

  function clearHighlight() {
    hlVisible = false;
  }

  onMount(() => {
    if (!trayEl) return;
    const reduced = typeof matchMedia === 'function' && matchMedia('(prefers-reduced-motion: reduce)').matches;
    if (reduced) return;

    const items = Array.from(trayEl.querySelectorAll('[data-popover-item]')) as HTMLElement[];
    items.forEach((item, i) => {
      item.animate(
        [
          { opacity: 0, transform: 'translate3d(0, -6px, 0) scale(0.96)', filter: 'blur(5px)' },
          { opacity: 1, transform: 'translate3d(0, 0, 0) scale(1)', filter: 'blur(0px)' },
        ],
        {
          duration: 270,
          delay: 40 + i * 26,
          easing: 'cubic-bezier(0.22, 1.12, 0.36, 1)',
          fill: 'both',
        },
      );
    });
  });

  const origin = $derived(
    `${align === 'end' ? 'right' : 'left'} ${direction === 'up' ? 'bottom' : 'top'}`
  );
</script>

<div
  bind:this={trayEl}
  class="bluma-tray {className}"
  style="transform-origin: {origin}; {style}"
  in:trayIn
  out:trayOut
  onmousemove={updateHighlight}
  onmouseleave={clearHighlight}
  {onclick}
  {role}
>
  <div
    class="bluma-hl"
    class:visible={hlVisible}
    class:animate={hlAnimate}
    class:danger={hlDanger}
    style="transform: translate3d(0, {hlY}px, 0); height: {hlH}px;"
    aria-hidden="true"
  ></div>
  <div class="bluma-tray-content">
    {@render children()}
  </div>
</div>

<style>
  :where(.bluma-tray) {
    position: relative;
    padding: 5px;
    border-radius: 22px;
    border: none;
    outline: none;
    background: rgba(24, 24, 24, 0.96);
    backdrop-filter: blur(28px) saturate(1.45);
    -webkit-backdrop-filter: blur(28px) saturate(1.45);
    box-shadow:
      0 1px 1px rgba(0, 0, 0, 0.3),
      0 8px 20px -6px rgba(0, 0, 0, 0.48),
      0 22px 44px -18px rgba(0, 0, 0, 0.65);
    overflow: hidden;
    user-select: none;
    will-change: transform, opacity, filter;
  }

  :global(.light-theme) :where(.bluma-tray) {
    background: rgba(255, 255, 255, 0.96);
    box-shadow:
      0 1px 1px rgba(26, 25, 21, 0.05),
      0 8px 20px -6px rgba(26, 25, 21, 0.14),
      0 22px 44px -18px rgba(26, 25, 21, 0.2);
  }

  .bluma-tray-content {
    position: relative;
    z-index: 1;
    display: flex;
    flex-direction: column;
    gap: 1px;
  }

  .bluma-hl {
    position: absolute;
    left: 5px;
    right: 5px;
    top: 0;
    border-radius: 15px;
    background: rgba(255, 255, 255, 0.09);
    opacity: 0;
    pointer-events: none;
    z-index: 0;
    will-change: transform, height, opacity;
  }

  .bluma-hl.animate {
    transition:
      transform 230ms cubic-bezier(0.22, 1.15, 0.36, 1),
      height 180ms cubic-bezier(0.22, 1, 0.36, 1),
      opacity 140ms ease,
      background-color 180ms ease;
  }

  .bluma-hl.visible {
    opacity: 1;
  }

  .bluma-hl.danger {
    background: rgba(255, 92, 97, 0.15);
  }

  :global(.light-theme) .bluma-hl {
    background: rgba(26, 25, 21, 0.065);
  }

  :global(.light-theme) .bluma-hl.danger {
    background: rgba(229, 72, 77, 0.12);
  }

  .bluma-tray :global(.bluma-divider) {
    height: 1px;
    background: rgba(255, 255, 255, 0.085);
    margin: 4px 10px;
    pointer-events: none;
  }

  :global(.light-theme) .bluma-tray :global(.bluma-divider) {
    background: rgba(26, 25, 21, 0.085);
  }

  .bluma-tray :global([data-popover-item]) {
    transition: color 180ms ease, transform 160ms cubic-bezier(0.22, 1, 0.36, 1);
  }

  .bluma-tray :global([data-popover-item]:not(.disabled-item):not(:disabled):active) {
    transform: scale(0.975);
  }
</style>
