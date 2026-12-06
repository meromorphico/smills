<script lang="ts">
  import OdometerDigit from './OdometerDigit.svelte';

  let {
    value,
    duration = 180,
    direction = 'down',
    alignRight = true,
  }: {
    value: string | number;
    duration?: number;
    direction?: 'up' | 'down';
    alignRight?: boolean;
  } = $props();

  let text = $derived(String(value ?? ''));
  let chars = $derived(Array.from(text));

  function isDigit(ch: string): boolean {
    return ch >= '0' && ch <= '9';
  }
</script>

<span class="odo" aria-label={text}>
  {#each chars as ch, i (alignRight ? chars.length - 1 - i : i)}
    {#if isDigit(ch)}
      <OdometerDigit char={ch} {duration} {direction} />
    {:else}
      <span class="sym" aria-hidden="true">{ch === ' ' ? '\u00A0' : ch}</span>
    {/if}
  {/each}
</span>

<style>
  .odo {
    display: inline-flex;
    align-items: center;
    white-space: pre;
    font-variant-numeric: tabular-nums;
    line-height: 1.24em;
    vertical-align: middle;
  }

  .sym {
    display: inline-block;
    height: 1.24em;
    line-height: 1.24em;
    white-space: pre;
    vertical-align: middle;
    transform: translate3d(0, 0, 0);
  }
</style>
