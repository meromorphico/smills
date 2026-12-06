<script lang="ts">
  let {
    direction = 'up',
    launching = false,
    returning = false,
    ready = false,
    size = 18,
    strokeWidth = 2.15,
  }: {
    direction?: 'up' | 'down';
    launching?: boolean;
    returning?: boolean;
    ready?: boolean;
    size?: number;
    strokeWidth?: number;
  } = $props();
</script>

<span
  class="apm-root"
  class:is-launching={launching}
  class:is-returning={returning}
  class:is-ready={ready}
  aria-hidden="true"
>
  <span class="apm-orient" class:is-down={direction === 'down'}>
    <span class="apm-flight">
      <svg
        width={size}
        height={size}
        viewBox="0 0 24 24"
        fill="none"
        stroke="currentColor"
        stroke-width={strokeWidth}
        stroke-linecap="round"
        stroke-linejoin="round"
        class="apm-svg"
      >

        <path class="apm-stem" d="M 12 18.5 L 12 5.5" />
        <path class="apm-wings" d="M 5.5 11.8 L 12 5.5 L 18.5 11.8" />

        <path class="apm-tail-l" pathLength="10" d="M 5.2 19.6 L 12 16" />
        <path class="apm-tail-r" pathLength="10" d="M 18.8 19.6 L 12 16" />
      </svg>
    </span>
  </span>
</span>

<style>
  .apm-root {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 100%;
    height: 100%;
    line-height: 0;
    transform: scale(0.9);
    transition:
      opacity 360ms cubic-bezier(0.22, 1, 0.36, 1),
      transform 480ms cubic-bezier(0.34, 1.45, 0.5, 1);
  }

  .apm-root.is-ready:not(.is-launching) {
    transform: scale(1);
  }

  .apm-orient {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 100%;
    height: 100%;
  }

  .apm-orient.is-down {
    transform: rotate(180deg);
  }

  .apm-flight {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    will-change: transform, opacity;
  }

  .apm-svg {
    display: block;
    overflow: visible;
  }

  .apm-stem {
    transform-origin: 12px 5.5px;
    will-change: transform, opacity;
  }

  .apm-wings {
    will-change: d;
  }

  .apm-tail-l,
  .apm-tail-r {
    stroke-dasharray: 10;
    stroke-dashoffset: 10;
    opacity: 0;
  }

  .apm-root.is-launching .apm-flight {
    animation: apm-rocket-flight 700ms linear forwards;
  }

  .apm-root.is-launching .apm-stem {
    animation: apm-stem-retract 700ms linear forwards;
  }

  .apm-root.is-launching .apm-wings {
    animation: apm-wings-morph 700ms linear forwards;
  }

  .apm-root.is-launching .apm-tail-l,
  .apm-root.is-launching .apm-tail-r {
    animation: apm-tail-close 700ms linear forwards;
  }

  .apm-root.is-returning:not(.is-launching) .apm-flight {
    animation: apm-arrow-return 420ms cubic-bezier(0.22, 1, 0.36, 1) 120ms both;
  }

  @keyframes apm-rocket-flight {
    0% {
      opacity: 1;
      transform: translateY(0) scale(1);
      animation-timing-function: cubic-bezier(0.32, 0.08, 0.45, 0.92);
    }
    16% {
      opacity: 1;
      transform: translateY(2.8px) scale(0.95);
      animation-timing-function: cubic-bezier(0.22, 1, 0.36, 1);
    }
    32% {
      opacity: 1;
      transform: translateY(4.8px) scale(0.91);
      animation-timing-function: cubic-bezier(0.25, 0.1, 0.25, 1);
    }
    36% {
      opacity: 1;
      transform: translateY(4.4px) scale(0.92);
      animation-timing-function: cubic-bezier(0.55, 0.04, 0.85, 0.36);
    }
    70% {
      opacity: 1;
      transform: translateY(-10px) scale(0.94);
      animation-timing-function: cubic-bezier(0.68, 0.05, 0.96, 0.45);
    }
    90% {
      opacity: 1;
      transform: translateY(-24px) scale(0.9);
    }
    100% {
      opacity: 0;
      transform: translateY(-35px) scale(0.84);
    }
  }

  @keyframes apm-stem-retract {
    0% {
      opacity: 1;
      transform: scaleY(1);
      animation-timing-function: cubic-bezier(0.22, 1, 0.36, 1);
    }
    24% {
      opacity: 0;
      transform: scaleY(0.15);
    }
    100% {
      opacity: 0;
      transform: scaleY(0.15);
    }
  }

  @keyframes apm-wings-morph {
    0% {
      d: path('M 5.5 11.8 L 12 5.5 L 18.5 11.8');
      animation-timing-function: cubic-bezier(0.22, 1, 0.36, 1);
    }
    32%, 100% {
      d: path('M 5.2 19.6 L 12 4.4 L 18.8 19.6');
    }
  }

  @keyframes apm-tail-close {
    0%, 10% {
      opacity: 0;
      stroke-dashoffset: 10;
      animation-timing-function: cubic-bezier(0.22, 1, 0.36, 1);
    }
    14% {
      opacity: 1;
      stroke-dashoffset: 9.2;
      animation-timing-function: cubic-bezier(0.22, 1, 0.36, 1);
    }
    32%, 100% {
      opacity: 1;
      stroke-dashoffset: 0;
    }
  }

  @keyframes apm-arrow-return {
    0% {
      opacity: 0;
      transform: translateY(7px) scale(0.76);
    }
    100% {
      opacity: 1;
      transform: translateY(0) scale(1);
    }
  }
</style>
