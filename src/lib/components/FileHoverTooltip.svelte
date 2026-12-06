<script lang="ts">
  import { fileTooltipStore } from '../stores/fileTooltip';
</script>

{#if $fileTooltipStore.visible && $fileTooltipStore.text}
  <div
    class="file-hover-tooltip"
    style="left: {$fileTooltipStore.x}px; top: {$fileTooltipStore.y}px;"
    role="tooltip"
  >
    {$fileTooltipStore.text}
  </div>
{/if}

<style>
  .file-hover-tooltip {
    position: fixed;
    z-index: 9999;
    padding: 6px 12px;
    border-radius: 12px;
    border: none;
    background: rgba(18, 18, 18, 0.96);
    backdrop-filter: blur(20px);
    -webkit-backdrop-filter: blur(20px);
    color: rgba(255, 255, 255, 0.92);
    font-family: var(--font-mono, monospace);
    font-size: 11.5px;
    line-height: 1.35;
    box-shadow: 0 10px 30px rgba(0, 0, 0, 0.55);
    pointer-events: none;
    white-space: nowrap;
    max-width: min(560px, 85vw);
    overflow: hidden;
    text-overflow: ellipsis;
    transform: translate(-50%, -100%);
    animation: tip-blur-in 160ms cubic-bezier(0.16, 1, 0.3, 1) both;
  }

  :global(.light-theme) .file-hover-tooltip {
    background: rgba(248, 248, 250, 0.97);
    color: #111111;
    box-shadow: 0 10px 28px rgba(0, 0, 0, 0.16);
  }

  @keyframes tip-blur-in {
    from {
      opacity: 0;
      filter: blur(4px);
      transform: translate(-50%, calc(-100% + 4px)) scale(0.97);
    }
    to {
      opacity: 1;
      filter: blur(0);
      transform: translate(-50%, -100%) scale(1);
    }
  }
</style>
