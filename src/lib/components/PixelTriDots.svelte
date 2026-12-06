<script lang="ts">
  let {
    size = 'sm',
  }: {
    size?: 'sm' | 'md' | 'lg';
  } = $props();
</script>

<span class="ptd ptd-{size}" aria-hidden="true">
  <span class="ptd-slot ptd-left">
    <span class="ptd-grid"><i></i><i></i><i></i><i></i></span>
  </span>
  <span class="ptd-slot ptd-mid">
    <span class="ptd-grid"><i></i><i></i><i></i><i></i></span>
  </span>
  <span class="ptd-slot ptd-right">
    <span class="ptd-grid"><i></i><i></i><i></i><i></i></span>
  </span>
</span>

<style>
  .ptd {
    --ptd-px: 2.2px;
    --ptd-gap: 1px;
    --ptd-step: 9px;
    --ptd-jump: 8px;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: var(--ptd-sep, 3.5px);
    color: currentColor;
    line-height: 0;
  }

  .ptd-sm {
    --ptd-px: 1.8px;
    --ptd-gap: 0.8px;
    --ptd-sep: 3px;
    --ptd-step: 7.4px;
    --ptd-jump: 6.5px;
  }

  .ptd-md {
    --ptd-px: 2.4px;
    --ptd-gap: 1px;
    --ptd-sep: 4px;
    --ptd-step: 9.8px;
    --ptd-jump: 9px;
  }

  .ptd-lg {
    --ptd-px: 4.5px;
    --ptd-gap: 1.8px;
    --ptd-sep: 7px;
    --ptd-step: 17.8px;
    --ptd-jump: 16px;
  }

  .ptd-slot {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    will-change: transform;
  }

  .ptd-grid {
    display: grid;
    grid-template-columns: repeat(2, var(--ptd-px));
    grid-template-rows: repeat(2, var(--ptd-px));
    gap: var(--ptd-gap);
    will-change: transform;
  }

  .ptd-grid i {
    display: block;
    width: var(--ptd-px);
    height: var(--ptd-px);
    background: currentColor;
    border-radius: 0.5px;
  }

  .ptd-left {
    animation: ptd-trick-left 2.3s cubic-bezier(0.45, 0, 0.25, 1) infinite;
  }
  .ptd-left .ptd-grid {
    animation: ptd-spin-left 2.3s cubic-bezier(0.35, 0, 0.25, 1) infinite;
  }

  .ptd-mid {
    animation: ptd-trick-mid 2.3s cubic-bezier(0.45, 0, 0.25, 1) infinite;
  }
  .ptd-mid .ptd-grid {
    animation: ptd-spin-mid 2.3s cubic-bezier(0.35, 0, 0.25, 1) infinite;
  }

  .ptd-right {
    animation: ptd-trick-right 2.3s cubic-bezier(0.45, 0, 0.25, 1) infinite;
  }
  .ptd-right .ptd-grid {
    animation: ptd-spin-right 2.3s cubic-bezier(0.35, 0, 0.25, 1) infinite;
  }

  @keyframes ptd-trick-left {
    0%, 100% { transform: translate3d(0, 0, 0) scale(1); }
    8% { transform: translate3d(0, 1.5px, 0) scale(1.12, 0.86); }
    17% { transform: translate3d(0, calc(var(--ptd-jump) * -1), 0) scale(0.95, 1.06); }
    26% { transform: translate3d(0, 0, 0) scale(1); }
    34% { transform: translate3d(0, 1px, 0) scale(1.1, 0.88); }
    46% { transform: translate3d(var(--ptd-step), calc(var(--ptd-jump) * -1.3), 0) scale(1.06); }
    58% { transform: translate3d(calc(var(--ptd-step) * 2), 0, 0) scale(1); }
    66% { transform: translate3d(calc(var(--ptd-step) * 2), 0, 0) scale(1); }
    78% { transform: translate3d(var(--ptd-step), calc(var(--ptd-jump) * 0.95), 0) scale(0.96); }
    90% { transform: translate3d(0, 0, 0) scale(1); }
  }

  @keyframes ptd-spin-left {
    0%, 8% { transform: rotate(0deg); }
    24% { transform: rotate(90deg); }
    34% { transform: rotate(90deg); }
    58% { transform: rotate(270deg); }
    66% { transform: rotate(270deg); }
    90%, 100% { transform: rotate(360deg); }
  }

  @keyframes ptd-trick-mid {
    0%, 7% { transform: translate3d(0, 0, 0) scale(1); }
    15% { transform: translate3d(0, 1.5px, 0) scale(1.12, 0.86); }
    24% { transform: translate3d(0, calc(var(--ptd-jump) * -1), 0) scale(0.95, 1.06); }
    33% { transform: translate3d(0, 0, 0) scale(1); }
    46% { transform: translate3d(0, calc(var(--ptd-jump) * 0.25), 0) scale(0.84); }
    58% { transform: translate3d(0, 0, 0) scale(1.08); }
    78% { transform: translate3d(0, calc(var(--ptd-jump) * -0.45), 0) scale(1.04); }
    90%, 100% { transform: translate3d(0, 0, 0) scale(1); }
  }

  @keyframes ptd-spin-mid {
    0%, 14% { transform: rotate(0deg); }
    33% { transform: rotate(90deg); }
    46% { transform: rotate(180deg); }
    58% { transform: rotate(270deg); }
    78%, 100% { transform: rotate(360deg); }
  }

  @keyframes ptd-trick-right {
    0%, 14% { transform: translate3d(0, 0, 0) scale(1); }
    22% { transform: translate3d(0, 1.5px, 0) scale(1.12, 0.86); }
    31% { transform: translate3d(0, calc(var(--ptd-jump) * -1), 0) scale(0.95, 1.06); }
    38% { transform: translate3d(0, 0, 0) scale(1); }
    46% { transform: translate3d(calc(var(--ptd-step) * -1), calc(var(--ptd-jump) * 0.95), 0) scale(0.96); }
    58% { transform: translate3d(calc(var(--ptd-step) * -2), 0, 0) scale(1); }
    66% { transform: translate3d(calc(var(--ptd-step) * -2), 0, 0) scale(1); }
    78% { transform: translate3d(calc(var(--ptd-step) * -1), calc(var(--ptd-jump) * -1.3), 0) scale(1.06); }
    90%, 100% { transform: translate3d(0, 0, 0) scale(1); }
  }

  @keyframes ptd-spin-right {
    0%, 22% { transform: rotate(0deg); }
    38% { transform: rotate(-90deg); }
    58% { transform: rotate(-270deg); }
    66% { transform: rotate(-270deg); }
    90%, 100% { transform: rotate(-360deg); }
  }
</style>
