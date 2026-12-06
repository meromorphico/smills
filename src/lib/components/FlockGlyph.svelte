<script lang="ts">
  let {
    live = false,
    size = 15,
  }: {
    live?: boolean;
    size?: number;
  } = $props();
</script>

<span
  class="fg-wrap"
  class:live
  style="width:{size}px;height:{size}px;"
  aria-hidden="true"
>
  <svg width={size} height={size} viewBox="0 0 20 20" fill="none">
    <path
      d="M10 4.5 L5.2 13.8 L14.8 13.8 Z"
      stroke="currentColor"
      stroke-width="1.25"
      stroke-linejoin="round"
      opacity={live ? 0.35 : 0.45}
    />
    <circle class="fg-n1" cx="10" cy="4.5" r="2.1" fill="currentColor" />
    <circle class="fg-n2" cx="5.2" cy="13.8" r="2.1" fill="currentColor" />
    <circle class="fg-n3" cx="14.8" cy="13.8" r="2.1" fill="currentColor" />
  </svg>
</span>

<style>
  .fg-wrap {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    flex-shrink: 0;
    color: rgba(255, 255, 255, 0.88);
    transition: color 220ms cubic-bezier(0.16, 1, 0.3, 1);
  }

  :global(.light-theme) .fg-wrap {
    color: rgba(18, 18, 20, 0.85);
  }

  .fg-wrap.live .fg-n1 {
    animation: fg-pulse 1.8s ease-in-out infinite;
  }

  .fg-wrap.live .fg-n2 {
    animation: fg-pulse 1.8s ease-in-out 0.6s infinite;
  }

  .fg-wrap.live .fg-n3 {
    animation: fg-pulse 1.8s ease-in-out 1.2s infinite;
  }

  @keyframes fg-pulse {
    0%, 100% {
      opacity: 0.45;
      transform: scale(0.92);
    }
    50% {
      opacity: 1;
      transform: scale(1.12);
    }
  }
</style>
