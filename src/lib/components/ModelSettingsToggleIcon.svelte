<script lang="ts">
  let {
    open = false,
    size = 19,
    animateEntrance = false,
    animateExit = false,
  }: {
    open?: boolean;
    size?: number;
    animateEntrance?: boolean;
    animateExit?: boolean;
  } = $props();

  const clipId = `ms-toggle-clip-${Math.random().toString(36).slice(2, 8)}`;
</script>

<svg
  class="ms-toggle-svg"
  class:is-open={open}
  class:anim-enter={animateEntrance}
  class:anim-exit={animateExit}
  width={size}
  height={size}
  viewBox="0 0 24 24"
  fill="none"
  stroke="currentColor"
  stroke-width="1.8"
  stroke-linecap="round"
  stroke-linejoin="round"
  aria-hidden="true"
>
  <defs>
    <clipPath id={clipId}>
      <rect x="3.85" y="4.85" width="16.3" height="14.3" rx="3.15" />
    </clipPath>
  </defs>

  <g clip-path="url(#{clipId})">
    <rect
      class="ms-fill"
      x="12"
      y="4"
      width="9"
      height="16"
      fill="currentColor"
      stroke="none"
    />
  </g>

  <path
    class="ms-frame"
    pathLength="100"
    d="M 7 4 H 17 A 4 4 0 0 1 21 8 V 16 A 4 4 0 0 1 17 20 H 7 A 4 4 0 0 1 3 16 V 8 A 4 4 0 0 1 7 4 Z"
  />

  <line
    class="ms-bar"
    pathLength="100"
    x1="15.5"
    y1="4.7"
    x2="15.5"
    y2="19.3"
  />
</svg>

<style>
  .ms-toggle-svg {
    display: block;
    overflow: visible;
  }

  .ms-frame {
    transform-origin: 12px 12px;
    stroke-dasharray: 100;
    stroke-dashoffset: 0;
    transition: opacity 220ms ease;
  }

  .ms-bar {
    stroke-dasharray: 100;
    stroke-dashoffset: 0;
    transform: translateX(0px);
    transition: transform 440ms cubic-bezier(0.22, 1, 0.36, 1);
    will-change: transform;
  }

  .ms-fill {
    transform-origin: 21px 12px;
    transform: scaleX(0);
    opacity: 0;
    transition:
      transform 440ms cubic-bezier(0.22, 1, 0.36, 1),
      opacity 260ms cubic-bezier(0.22, 1, 0.36, 1);
    will-change: transform, opacity;
  }

  .ms-toggle-svg.is-open .ms-bar {
    transform: translateX(-3.5px);
  }

  .ms-toggle-svg.is-open .ms-fill {
    transform: scaleX(1);
    opacity: 1;
  }

  .ms-toggle-svg.anim-enter .ms-frame {
    animation: msFrameDraw 420ms cubic-bezier(0.22, 1, 0.36, 1) both;
  }

  .ms-toggle-svg.anim-enter .ms-bar {
    animation: msBarDraw 320ms cubic-bezier(0.22, 1, 0.36, 1) 170ms both;
  }

  .ms-toggle-svg.anim-enter.is-open .ms-fill {
    animation: msFillEnter 360ms cubic-bezier(0.22, 1, 0.36, 1) 240ms both;
  }

  .ms-toggle-svg.anim-exit .ms-fill {
    animation: msFillExit 150ms cubic-bezier(0.4, 0, 0.2, 1) both;
  }

  .ms-toggle-svg.anim-exit .ms-bar {
    animation: msBarExit 180ms cubic-bezier(0.4, 0, 0.2, 1) 30ms both;
  }

  .ms-toggle-svg.anim-exit .ms-frame {
    animation: msFrameExit 240ms cubic-bezier(0.4, 0, 0.2, 1) 80ms both;
  }

  @keyframes msFrameDraw {
    0% {
      stroke-dashoffset: 100;
      opacity: 0;
      transform: scale(0.9);
    }
    30% {
      opacity: 1;
    }
    100% {
      stroke-dashoffset: 0;
      opacity: 1;
      transform: scale(1);
    }
  }

  @keyframes msBarDraw {
    0% {
      stroke-dashoffset: 100;
      opacity: 0;
    }
    25% {
      opacity: 1;
    }
    100% {
      stroke-dashoffset: 0;
      opacity: 1;
    }
  }

  @keyframes msFillEnter {
    0% {
      transform: scaleX(0);
      opacity: 0;
    }
    100% {
      transform: scaleX(1);
      opacity: 1;
    }
  }

  @keyframes msFillExit {
    0% {
      opacity: 1;
    }
    100% {
      transform: scaleX(0);
      opacity: 0;
    }
  }

  @keyframes msBarExit {
    0% {
      stroke-dashoffset: 0;
      opacity: 1;
    }
    100% {
      stroke-dashoffset: 100;
      opacity: 0;
    }
  }

  @keyframes msFrameExit {
    0% {
      stroke-dashoffset: 0;
      opacity: 1;
      transform: scale(1);
    }
    100% {
      stroke-dashoffset: 100;
      opacity: 0;
      transform: scale(0.9);
    }
  }
</style>
