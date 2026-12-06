<script lang="ts">
  import { onMount } from 'svelte';
  import '../app.css';
  import { fixStuckAlt } from '../lib/fixStuckAlt';
  import { PLATFORM_OS } from '../lib/utils/platform';
  import GlobalTooltip from '../lib/components/GlobalTooltip.svelte';

  if (typeof localStorage !== 'undefined') {
    const RESET_KEY = 'smills_fresh_start_v1';
    if (!localStorage.getItem(RESET_KEY)) {
      localStorage.setItem(RESET_KEY, '1');
      try {
        localStorage.removeItem('smills_splash_done');
        localStorage.removeItem('smills_welcome_tour_done');
        localStorage.removeItem('smills_appearance');
        localStorage.removeItem('smills_chats');
        localStorage.removeItem('smills_dep_onboarding_done');
      } catch {}
    }
  }

  let { children } = $props();

  onMount(() => {
    document.documentElement.classList.add(`os-${PLATFORM_OS}`);
    const gfonts = document.getElementById('smills-gfonts') as HTMLLinkElement | null;
    if (gfonts) gfonts.media = 'all';
    const cleanupAlt = fixStuckAlt();
    return () => {
      document.documentElement.classList.remove(`os-${PLATFORM_OS}`);
      cleanupAlt();
    };
  });
</script>

{@render children()}
<GlobalTooltip />
