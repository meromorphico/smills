<script lang="ts">
  let {
    open = false,
    size = 18,
    animateEntrance = false,
    animateExit = false,
  }: {
    open?: boolean;
    size?: number;
    animateEntrance?: boolean;
    animateExit?: boolean;
  } = $props();
</script>

<svg
  width={size}
  height={size}
  viewBox="0 0 20 20"
  fill="none"
  class="canvas-toggle-svg"
  class:is-open={open}
  class:entrance-anim={animateEntrance}
  class:exit-anim={animateExit}
  aria-hidden="true"
>
  <defs>
    <clipPath id="canvas-toggle-box-clip">
      <rect x="2.5" y="3.5" width="15" height="13" rx="3" />
    </clipPath>
  </defs>

  <g clip-path="url(#canvas-toggle-box-clip)">
    <rect
      class="fill-chamber"
      x="10"
      y="3.5"
      width="7.5"
      height="13"
    />
  </g>

  <rect
    class="outer-box"
    x="2.5"
    y="3.5"
    width="15"
    height="13"
    rx="3"
    stroke="currentColor"
    stroke-width="1.4"
  />

  <line
    class="divider-bar"
    x1="0"
    y1="3.5"
    x2="0"
    y2="16.5"
    stroke="currentColor"
    stroke-width="1.4"
  />
</svg>

<style>
  .canvas-toggle-svg {
    overflow: visible;
    display: block;
    color: currentColor;
    transition: color 0.26s ease;
  }

  .canvas-toggle-svg.entrance-anim .outer-box {
    animation: icon-box-appear 0.42s cubic-bezier(0.16, 1, 0.3, 1) both;
  }

  .canvas-toggle-svg.entrance-anim .divider-bar {
    animation: icon-bar-appear 0.36s cubic-bezier(0.16, 1, 0.3, 1) 0.16s both;
  }

  .canvas-toggle-svg.exit-anim .divider-bar {
    animation: icon-bar-disappear 0.24s cubic-bezier(0.16, 1, 0.3, 1) both;
  }

  .canvas-toggle-svg.exit-anim .outer-box {
    animation: icon-box-disappear 0.32s cubic-bezier(0.16, 1, 0.3, 1) 0.1s both;
  }

  @keyframes icon-box-appear {
    0% {
      opacity: 0;
      transform: scale(0.8);
      transform-origin: center;
    }
    100% {
      opacity: 1;
      transform: scale(1);
      transform-origin: center;
    }
  }

  @keyframes icon-bar-appear {
    0% {
      opacity: 0;
      transform: translateX(18px) scaleY(0.4);
      transform-origin: center;
    }
    100% {
      opacity: 1;
      transform: translateX(13.5px) scaleY(1);
      transform-origin: center;
    }
  }

  @keyframes icon-bar-disappear {
    0% {
      opacity: 1;
      transform: translateX(13.5px) scaleY(1);
      transform-origin: center;
    }
    100% {
      opacity: 0;
      transform: translateX(18px) scaleY(0.4);
      transform-origin: center;
    }
  }

  @keyframes icon-box-disappear {
    0% {
      opacity: 1;
      transform: scale(1);
      transform-origin: center;
    }
    100% {
      opacity: 0;
      transform: scale(0.8);
      transform-origin: center;
    }
  }

  .outer-box {
    transition: stroke 0.28s cubic-bezier(0.16, 1, 0.3, 1);
  }

  .divider-bar {
    transform: translateX(13.5px);
    transition:
      transform 0.38s cubic-bezier(0.34, 1.28, 0.64, 1),
      stroke 0.28s cubic-bezier(0.16, 1, 0.3, 1);
  }

  .canvas-toggle-svg.is-open .divider-bar {
    transform: translateX(10px);
  }

  .fill-chamber {
    fill: currentColor;
    opacity: 0;
    transform: translateX(3.5px) scaleX(0.5);
    transform-origin: right center;
    transition:
      opacity 0.32s cubic-bezier(0.16, 1, 0.3, 1),
      transform 0.38s cubic-bezier(0.34, 1.28, 0.64, 1);
  }

  .canvas-toggle-svg.is-open .fill-chamber {
    opacity: 1;
    transform: translateX(0px) scaleX(1);
  }

  .canvas-toggle-svg.is-open .outer-box {
    stroke: currentColor;
  }
</style>
