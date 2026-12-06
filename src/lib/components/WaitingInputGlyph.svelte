<script lang="ts">
  let {
    label = 'Waiting for user input...',
    size = 16,
    showLabel = true,
  }: {
    label?: string;
    size?: number;
    showLabel?: boolean;
  } = $props();
</script>

<span class="wait-glyph-wrap">
  <svg
    class="wait-svg"
    width={size}
    height={size}
    viewBox="0 0 20 20"
    fill="none"
    aria-hidden="true"
  >

    <g class="wg-dots">
      <circle class="wg-dot d1" cx="4.5" cy="10.5" r="1.55" fill="currentColor" />
      <circle class="wg-dot d2" cx="10" cy="10.5" r="1.55" fill="currentColor" />
      <circle class="wg-dot d3" cx="15.5" cy="10.5" r="1.55" fill="currentColor" />
    </g>

    <g class="wg-typing">
      <line
        class="wg-line l1"
        x1="3.5"
        y1="8"
        x2="13.5"
        y2="8"
        stroke="currentColor"
        stroke-width="1.65"
        stroke-linecap="round"
        pathLength="10"
      />
      <line
        class="wg-line l2"
        x1="3.5"
        y1="12.5"
        x2="11.5"
        y2="12.5"
        stroke="currentColor"
        stroke-width="1.65"
        stroke-linecap="round"
        pathLength="10"
      />
      <line
        class="wg-caret"
        x1="15.2"
        y1="9.6"
        x2="15.2"
        y2="14.8"
        stroke="currentColor"
        stroke-width="1.6"
        stroke-linecap="round"
      />
    </g>
  </svg>

  {#if showLabel}
    <span class="wait-label-wave">{label}</span>
  {/if}
</span>

<style>
  .wait-glyph-wrap {
    display: inline-flex;
    align-items: center;
    gap: 7px;
    min-width: 0;
  }

  .wait-svg {
    flex-shrink: 0;
    color: rgba(255, 255, 255, 0.9);
    overflow: visible;
    filter: drop-shadow(0 1px 2px rgba(0, 0, 0, 0.55));
  }

  :global(.light-theme) .wait-svg {
    color: #141416;
    filter: none;
  }

  .wg-dots {
    transform-origin: 10px 10px;
    animation: wg-dots-phase 4.2s cubic-bezier(0.45, 0, 0.55, 1) infinite;
  }

  .wg-dot {
    transform-box: fill-box;
    transform-origin: center;
  }

  .wg-dot.d1 { animation: wg-wave-bob 1.25s ease-in-out 0ms infinite; }
  .wg-dot.d2 { animation: wg-wave-bob 1.25s ease-in-out 170ms infinite; }
  .wg-dot.d3 { animation: wg-wave-bob 1.25s ease-in-out 340ms infinite; }

  @keyframes wg-wave-bob {
    0%, 100% { transform: translateY(0px) scale(0.92); opacity: 0.55; }
    45%      { transform: translateY(-3.1px) scale(1.08); opacity: 1; }
  }

  @keyframes wg-dots-phase {
    0%, 44%   { opacity: 1; transform: scale(1); }
    52%, 88%  { opacity: 0; transform: scale(0.74) translateY(1px); }
    95%, 100% { opacity: 1; transform: scale(1); }
  }

  .wg-typing {
    transform-origin: 10px 10px;
    animation: wg-typing-phase 4.2s cubic-bezier(0.45, 0, 0.55, 1) infinite;
  }

  @keyframes wg-typing-phase {
    0%, 46%   { opacity: 0; transform: scale(0.84) translateY(1.5px); }
    54%, 84%  { opacity: 1; transform: scale(1) translateY(0); }
    92%, 100% { opacity: 0; transform: scale(0.84) translateY(-1px); }
  }

  .wg-line.l1 {
    stroke-dasharray: 10;
    animation: wg-type-l1 4.2s cubic-bezier(0.22, 1, 0.36, 1) infinite;
  }

  .wg-line.l2 {
    stroke-dasharray: 10;
    animation: wg-type-l2 4.2s cubic-bezier(0.22, 1, 0.36, 1) infinite;
  }

  .wg-caret {
    animation: wg-caret-blink 4.2s ease-in-out infinite;
  }

  @keyframes wg-type-l1 {
    0%, 49%   { stroke-dashoffset: 10; }
    63%, 86%  { stroke-dashoffset: 0; }
    93%, 100% { stroke-dashoffset: 10; }
  }

  @keyframes wg-type-l2 {
    0%, 58%   { stroke-dashoffset: 10; }
    74%, 86%  { stroke-dashoffset: 0; }
    93%, 100% { stroke-dashoffset: 10; }
  }

  @keyframes wg-caret-blink {
    0%, 52%  { opacity: 0; transform: translateX(-6px); }
    60%      { opacity: 1; transform: translateX(-2px); }
    72%      { opacity: 0.25; transform: translateX(0px); }
    79%      { opacity: 1; transform: translateX(0px); }
    88%, 100%{ opacity: 0; transform: translateX(0px); }
  }

  .wait-label-wave {
    font-size: 11.5px;
    font-weight: 500;
    white-space: nowrap;
    background: linear-gradient(
      100deg,
      rgba(255, 255, 255, 0.58) 0%,
      rgba(255, 255, 255, 0.58) 36%,
      #ffffff 50%,
      rgba(255, 255, 255, 0.58) 64%,
      rgba(255, 255, 255, 0.58) 100%
    );
    background-size: 260% 100%;
    -webkit-background-clip: text;
    background-clip: text;
    color: transparent;
    filter: drop-shadow(0 1px 2px rgba(0, 0, 0, 0.72));
    animation: wait-shimmer 2.1s linear infinite;
  }

  :global(.light-theme) .wait-label-wave {
    background: linear-gradient(
      100deg,
      rgba(18, 18, 18, 0.52) 0%,
      rgba(18, 18, 18, 0.52) 36%,
      #000000 50%,
      rgba(18, 18, 18, 0.52) 64%,
      rgba(18, 18, 18, 0.52) 100%
    );
    background-size: 260% 100%;
    -webkit-background-clip: text;
    background-clip: text;
    color: transparent;
    filter: none;
  }

  @keyframes wait-shimmer {
    from { background-position: 150% 0; }
    to   { background-position: -150% 0; }
  }
</style>
