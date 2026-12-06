<script lang="ts">
  import { onMount } from 'svelte';

  let visible = $state(false);
  let text = $state('');
  let tipX = $state(0);
  let tipY = $state(0);
  let placement = $state<'top' | 'bottom'>('top');
  let tipEl = $state<HTMLDivElement | null>(null);

  let currentTarget: HTMLElement | null = null;
  let showTimer: ReturnType<typeof setTimeout> | null = null;
  let lastHideAt = 0;

  function clearShowTimer() {
    if (showTimer !== null) {
      clearTimeout(showTimer);
      showTimer = null;
    }
  }

  function hideTooltip() {
    clearShowTimer();
    if (visible) {
      visible = false;
      lastHideAt = performance.now();
    }
    currentTarget = null;
  }

  function positionTooltip(target: HTMLElement) {
    const rect = target.getBoundingClientRect();
    if (rect.width === 0 && rect.height === 0) return;

    const vw = window.innerWidth;
    const vh = window.innerHeight;
    const gap = 8;
    const pad = 8;

    const tipW = tipEl?.offsetWidth ?? Math.min(240, Math.max(48, text.length * 6.8 + 20));
    const tipH = tipEl?.offsetHeight ?? 26;

    const spaceAbove = rect.top;
    const spaceBelow = vh - rect.bottom;
    const useBottom = spaceAbove < tipH + gap + pad && spaceBelow > spaceAbove;

    placement = useBottom ? 'bottom' : 'top';
    let y = useBottom ? rect.bottom + gap : rect.top - tipH - gap;
    y = Math.max(pad, Math.min(vh - tipH - pad, y));

    let x = rect.left + rect.width / 2 - tipW / 2;
    x = Math.max(pad, Math.min(vw - tipW - pad, x));

    tipX = Math.round(x);
    tipY = Math.round(y);
  }

  function findTooltipTarget(node: EventTarget | null): HTMLElement | null {
    let el = node instanceof HTMLElement ? node : null;
    while (el) {
      if (el.classList.contains('nav-item') && el.hasAttribute('data-tooltip')) {
        return null;
      }
      const rawTitle = el.getAttribute('title');
      if (rawTitle && rawTitle.trim().length > 0) {
        el.dataset.smillsTip = rawTitle.trim();
        el.removeAttribute('title');
        return el;
      }
      if (el.dataset.smillsTip && el.dataset.smillsTip.length > 0) {
        return el;
      }
      if (!el.classList.contains('nav-item')) {
        const dt = el.getAttribute('data-tooltip');
        if (dt && dt.trim().length > 0) {
          return el;
        }
      }
      el = el.parentElement;
    }
    return null;
  }

  onMount(() => {
    const onMouseOver = (e: MouseEvent) => {
      const target = findTooltipTarget(e.target);
      if (!target) {
        if (currentTarget && !currentTarget.contains(e.target as Node)) {
          hideTooltip();
        }
        return;
      }

      if (target === currentTarget) return;

      const tipText = target.dataset.smillsTip || target.getAttribute('data-tooltip') || '';
      if (!tipText.trim()) return;

      clearShowTimer();
      currentTarget = target;
      text = tipText.trim();

      const warmHandoff = visible || performance.now() - lastHideAt < 220;
      const delay = warmHandoff ? 60 : 280;

      showTimer = setTimeout(() => {
        if (!currentTarget || !currentTarget.isConnected) {
          hideTooltip();
          return;
        }
        visible = true;
        requestAnimationFrame(() => {
          if (currentTarget && visible) {
            positionTooltip(currentTarget);
          }
        });
      }, delay);
    };

    const onMouseOut = (e: MouseEvent) => {
      if (!currentTarget) return;
      const related = e.relatedTarget as Node | null;
      if (related && currentTarget.contains(related)) return;
      hideTooltip();
    };

    const onImmediateHide = () => {
      hideTooltip();
    };

    document.addEventListener('mouseover', onMouseOver, true);
    document.addEventListener('mouseout', onMouseOut, true);
    document.addEventListener('pointerdown', onImmediateHide, true);
    document.addEventListener('keydown', onImmediateHide, true);
    document.addEventListener('scroll', onImmediateHide, true);
    window.addEventListener('blur', onImmediateHide);

    return () => {
      clearShowTimer();
      document.removeEventListener('mouseover', onMouseOver, true);
      document.removeEventListener('mouseout', onMouseOut, true);
      document.removeEventListener('pointerdown', onImmediateHide, true);
      document.removeEventListener('keydown', onImmediateHide, true);
      document.removeEventListener('scroll', onImmediateHide, true);
      window.removeEventListener('blur', onImmediateHide);
    };
  });
</script>

{#if visible && text}
  <div
    bind:this={tipEl}
    class="smills-global-tooltip"
    class:is-bottom={placement === 'bottom'}
    style="left: {tipX}px; top: {tipY}px;"
    role="tooltip"
  >
    {text}
  </div>
{/if}

<style>
  .smills-global-tooltip {
    position: fixed;
    z-index: 99999;
    pointer-events: none;
    padding: 5px 10px;
    border-radius: 10px;
    border: none !important;
    outline: none !important;
    font-size: 11px;
    font-weight: 550;
    line-height: 1.3;
    max-width: 240px;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    background: rgba(18, 18, 18, 0.94);
    color: #f2f2f2;
    box-shadow: 0 10px 26px rgba(0, 0, 0, 0.55);
    backdrop-filter: blur(12px);
    -webkit-backdrop-filter: blur(12px);
    animation: smills-tip-in 160ms cubic-bezier(0.22, 1, 0.36, 1) both;
  }

  :global(.light-theme) .smills-global-tooltip {
    background: rgba(250, 250, 250, 0.96);
    color: #141414;
    box-shadow: 0 8px 22px rgba(0, 0, 0, 0.14);
  }

  @keyframes smills-tip-in {
    0% {
      opacity: 0;
      transform: translateY(4px) scale(0.95);
      filter: blur(3px);
    }
    100% {
      opacity: 1;
      transform: translateY(0) scale(1);
      filter: blur(0px);
    }
  }

  .smills-global-tooltip.is-bottom {
    animation-name: smills-tip-in-bottom;
  }

  @keyframes smills-tip-in-bottom {
    0% {
      opacity: 0;
      transform: translateY(-4px) scale(0.95);
      filter: blur(3px);
    }
    100% {
      opacity: 1;
      transform: translateY(0) scale(1);
      filter: blur(0px);
    }
  }
</style>
