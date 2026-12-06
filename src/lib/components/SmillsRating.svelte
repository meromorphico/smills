<script lang="ts">
  let { value = 0, max = 5, size = 14 }: { value: number; max?: number; size?: number } = $props();
</script>

<span class="smills-rating" aria-label="{value} out of {max}">
  {#each Array.from({ length: max }) as _, i}
    <span class="smills-pip" class:filled={i < value} style="width: {size}px; height: {size}px;">
      <svg
        width={size}
        height={size}
        viewBox="0 0 16 16"
        fill="currentColor"
        shape-rendering="crispEdges"
        aria-hidden="true"
      >

        <rect x="6" y="2" width="2" height="1" />
        <rect x="5" y="3" width="4" height="2" />
        <rect x="6" y="5" width="2" height="1" />

        <rect x="11" y="5" width="3" height="1" />
        <rect x="13" y="6" width="2" height="1" />
        <rect x="14" y="7" width="1" height="1" />

        <rect x="1" y="4" width="1" height="4" />
        <rect x="2" y="7" width="1" height="3" />
        <rect x="3" y="9" width="1" height="2" />
        <rect x="4" y="11" width="2" height="1" />
        <rect x="5" y="12" width="3" height="1" />
        <rect x="7" y="13" width="4" height="1" />
        <rect x="10" y="12" width="3" height="1" />
        <rect x="12" y="11" width="2" height="1" />
      </svg>
    </span>
  {/each}
</span>

<style>
  .smills-rating {
    display: inline-flex;
    align-items: center;
    gap: 3.5px;
    vertical-align: middle;
  }

  .smills-pip {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    color: rgba(255, 255, 255, 0.2);
    transition: color 220ms ease, transform 220ms cubic-bezier(0.34, 1.45, 0.5, 1);
  }

  .smills-pip.filled {
    color: #ffffff;
  }

  :global(.light-theme) .smills-pip {
    color: rgba(0, 0, 0, 0.16);
  }

  :global(.light-theme) .smills-pip.filled {
    color: #121212;
  }
</style>
