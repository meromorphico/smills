<script lang="ts">
  let {
    ext = '',
    fileName = '',
    class: className = 'h-3.5 w-3.5',
  }: {
    ext?: string;
    fileName?: string;
    class?: string;
  } = $props();

  const normalized = $derived(
    (
      ext ||
      (fileName && fileName.includes('.') ? fileName.split('.').pop() : '') ||
      ''
    ).toLowerCase()
  );
</script>

{#if normalized === 'svelte'}
  <svg class={className} width="14" height="14" viewBox="0 0 24 24" fill="none" style="display:inline-block; vertical-align:middle;">
    <path d="M19.5 6.4c-1.4-2-4.2-2.6-6.3-1.3L7.5 8.7c-1.4.9-2.2 2.5-1.9 4.2.2.8.6 1.6 1.2 2.2-.4.7-.5 1.5-.3 2.3.4 1.7 1.8 3 3.5 3.3 1 .2 2 0 2.9-.5l5.7-3.6c1.4-.9 2.2-2.5 1.9-4.2-.2-.8-.6-1.6-1.2-2.2.4-.7.5-1.5.3-2.3l-.1-.5Z" fill="#FF3E00"/>
    <path d="M10.7 17.6c-1.2.8-2.8.4-3.6-.8-.3-.5-.4-1.1-.3-1.7l.2-.7.6.4c.7.5 1.5.9 2.3 1.1l.2.1v.2c0 .6.2 1.1.6 1.4Zm4.9-8.8c1.2-.8 2.8-.4 3.6.8.3.5.4 1.1.3 1.7l-.2.7-.6-.4c-.7-.5-1.5-.9-2.3-1.1l-.2-.1v-.2c0-.6-.2-1.1-.6-1.4Z" fill="#ffffff"/>
  </svg>
{:else if normalized === 'ts' || normalized === 'tsx' || normalized === 'mts'}
  <svg class={className} width="14" height="14" viewBox="0 0 24 24" style="display:inline-block; vertical-align:middle;">
    <rect x="2" y="2" width="20" height="20" rx="3.5" fill="#3178C6"/>
    <path d="M7.5 11.5h5v1.6h-1.6V19H9.1v-5.9H7.5v-1.6Zm6.3 5.7c.5.4 1.2.6 1.9.6.8 0 1.2-.3 1.2-.8s-.4-.7-1.3-1c-1.3-.5-2-1.1-2-2.2 0-1.3 1-2.2 2.6-2.2.9 0 1.6.2 2.1.5l-.5 1.4c-.4-.3-1-.5-1.6-.5s-1 .3-1 .7c0 .5.4.7 1.4 1 1.4.5 2 1.2 2 2.3 0 1.3-1 2.3-2.8 2.3-.9 0-1.8-.3-2.4-.7l.4-1.4Z" fill="#ffffff"/>
  </svg>
{:else if normalized === 'rs'}
  <svg class={className} width="14" height="14" viewBox="0 0 24 24" style="display:inline-block; vertical-align:middle;">
    <rect x="2" y="2" width="20" height="20" rx="3.5" fill="#F74C00" fill-opacity="0.2" stroke="#F74C00" stroke-width="1.8"/>
    <text x="12" y="15.5" text-anchor="middle" font-size="10.5" font-weight="800" fill="#F74C00" font-family="sans-serif">Rs</text>
  </svg>
{:else if normalized === 'js' || normalized === 'mjs' || normalized === 'cjs' || normalized === 'jsx'}
  <svg class={className} width="14" height="14" viewBox="0 0 24 24" style="display:inline-block; vertical-align:middle;">
    <rect x="2" y="2" width="20" height="20" rx="3.5" fill="#F7DF1E"/>
    <text x="12.5" y="16.5" text-anchor="middle" font-size="10.5" font-weight="800" fill="#111111" font-family="sans-serif">JS</text>
  </svg>
{:else if normalized === 'py'}
  <svg class={className} width="14" height="14" viewBox="0 0 24 24" style="display:inline-block; vertical-align:middle;">
    <rect x="2" y="2" width="20" height="20" rx="3.5" fill="#38BDF8" fill-opacity="0.2" stroke="#38BDF8" stroke-width="1.8"/>
    <text x="12" y="15.5" text-anchor="middle" font-size="10.5" font-weight="800" fill="#38BDF8" font-family="sans-serif">Py</text>
  </svg>
{:else if normalized === 'json' || normalized === 'toml' || normalized === 'yaml' || normalized === 'yml'}
  <svg class={className} width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="#FBBF24" stroke-width="2" style="display:inline-block; vertical-align:middle;">
    <path d="M8 4c-2 0-2 2-2 4v2c0 1-1 2-2 2 1 0 2 1 2 2v2c0 2 0 4 2 4M16 4c2 0 2 2 2 4v2c0 1 1 2 2 2-1 0-2 1-2 2v2c0 2 0 4-2 4"/>
  </svg>
{:else if normalized === 'css' || normalized === 'scss'}
  <svg class={className} width="14" height="14" viewBox="0 0 24 24" style="display:inline-block; vertical-align:middle;">
    <rect x="2" y="2" width="20" height="20" rx="3.5" fill="#2563EB"/>
    <text x="12" y="15.5" text-anchor="middle" font-size="11" font-weight="800" fill="#ffffff" font-family="sans-serif">#</text>
  </svg>
{:else if normalized === 'html' || normalized === 'htm'}
  <svg class={className} width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="#F97316" stroke-width="2.1" stroke-linecap="round" stroke-linejoin="round" style="display:inline-block; vertical-align:middle;">
    <polyline points="8 7 3 12 8 17"/>
    <polyline points="16 7 21 12 16 17"/>
    <line x1="14" y1="5" x2="10" y2="19"/>
  </svg>
{:else if normalized === 'md' || normalized === 'mdx'}
  <svg class={className} width="14" height="14" viewBox="0 0 24 24" style="display:inline-block; vertical-align:middle;">
    <rect x="2" y="4" width="20" height="16" rx="3" fill="#A855F7" fill-opacity="0.18" stroke="#C084FC" stroke-width="1.8"/>
    <text x="12" y="15.5" text-anchor="middle" font-size="9.5" font-weight="800" fill="#E9D5FF" font-family="sans-serif">MD</text>
  </svg>
{:else if normalized === 'sh' || normalized === 'bash' || normalized === 'ps1' || normalized === 'bat' || normalized === 'cmd'}
  <svg class={className} width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="#34D399" stroke-width="2.1" stroke-linecap="round" stroke-linejoin="round" style="display:inline-block; vertical-align:middle;">
    <polyline points="4 17 10 11 4 5"/>
    <line x1="12" y1="19" x2="20" y2="19"/>
  </svg>
{:else if normalized === 'sql'}
  <svg class={className} width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="#60A5FA" stroke-width="2" style="display:inline-block; vertical-align:middle;">
    <ellipse cx="12" cy="5.5" rx="8" ry="3"/>
    <path d="M4 5.5v13c0 1.66 3.58 3 8 3s8-1.34 8-3v-13"/>
    <path d="M4 12c0 1.66 3.58 3 8 3s8-1.34 8-3"/>
  </svg>
{:else}
  <svg class={className} width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="#94A3B8" stroke-width="1.8" style="display:inline-block; vertical-align:middle;">
    <path d="M14 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8z"/><path d="M14 2v6h6"/>
  </svg>
{/if}