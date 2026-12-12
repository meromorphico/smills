<script lang="ts">
  import type { ModelHubProvider } from '../types';

  let {
    provider,
    size = 16,
  }: {
    provider: ModelHubProvider;
    size?: number;
  } = $props();
</script>

{#if provider === 'huggingface'}
  <svg
    width={size}
    height={size}
    viewBox="0 0 24 24"
    fill="none"
    aria-hidden="true"
    style="flex-shrink: 0;"
  >
    <circle cx="12" cy="11.5" r="8.4" stroke="currentColor" stroke-width="1.8" />
    <path
      d="M7.6 10.2C8.1 9.1 9.5 9.1 10 10.2M14 10.2C14.5 9.1 15.9 9.1 16.4 10.2"
      stroke="currentColor"
      stroke-width="1.7"
      stroke-linecap="round"
    />
    <circle cx="7.1" cy="12.1" r="0.85" fill="currentColor" />
    <circle cx="16.9" cy="12.1" r="0.85" fill="currentColor" />
    <path
      d="M9.1 12.6Q12 13.3 14.9 12.6C14.7 15.1 13.5 16.2 12 16.2C10.5 16.2 9.3 15.1 9.1 12.6Z"
      fill="currentColor"
    />
    <path
      d="M4.6 20.6C3.7 19.3 3.2 17.5 3.4 15.9C3.6 15 4.6 15.1 5 16.1L5.6 14.3C5.9 13.6 6.8 13.8 6.8 14.7L6.9 16.7L7.8 14.7C8.1 14 9 14.4 8.8 15.2L8.3 17.3L9.4 15.9C9.9 15.3 10.7 15.9 10.2 16.7L9.3 18.8C8.6 20.3 6.4 21.4 4.6 20.6Z"
      fill="var(--hf-hand-fill, #111111)"
      stroke="currentColor"
      stroke-width="1.55"
      stroke-linejoin="round"
      stroke-linecap="round"
    />
    <path
      d="M19.4 20.6C20.3 19.3 20.8 17.5 20.6 15.9C20.4 15 19.4 15.1 19 16.1L18.4 14.3C18.1 13.6 17.2 13.8 17.2 14.7L17.1 16.7L16.2 14.7C15.9 14 15 14.4 15.2 15.2L15.7 17.3L14.6 15.9C14.1 15.3 13.3 15.9 13.8 16.7L14.7 18.8C15.4 20.3 17.6 21.4 19.4 20.6Z"
      fill="var(--hf-hand-fill, #111111)"
      stroke="currentColor"
      stroke-width="1.55"
      stroke-linejoin="round"
      stroke-linecap="round"
    />
  </svg>
{:else}
  <svg
    width={size}
    height={size}
    viewBox="0 0 24 24"
    fill="none"
    aria-hidden="true"
    style="flex-shrink: 0;"
  >
    <!-- ModelScope pixel bracket logo (9x5 grid, cell = 2.2) -->
    <!-- Top-left & bottom-left brackets -->
    <path
      d="M4.3 6.5H8.7V8.7H6.5V10.9H4.3V6.5ZM4.3 13.1H6.5V15.3H8.7V17.5H4.3V13.1Z"
      fill="currentColor"
    />
    <!-- Top-right & bottom-right brackets -->
    <path
      d="M15.3 6.5H19.7V10.9H17.5V8.7H15.3V6.5ZM17.5 13.1H19.7V17.5H15.3V15.3H17.5V13.1Z"
      fill="currentColor"
    />
    <!-- Outer ear solid lower blocks -->
    <rect x="2.1" y="10.9" width="2.2" height="2.2" fill="currentColor" />
    <rect x="19.7" y="10.9" width="2.2" height="2.2" fill="currentColor" />
    <!-- Outer ear hollow upper blocks -->
    <rect x="2.42" y="9.02" width="1.56" height="1.56" stroke="currentColor" stroke-width="0.64" />
    <rect x="20.02" y="9.02" width="1.56" height="1.56" stroke="currentColor" stroke-width="0.64" />
    <!-- Center V pixels -->
    <rect x="8.7" y="10.9" width="2.2" height="2.2" fill="currentColor" />
    <rect x="13.1" y="10.9" width="2.2" height="2.2" fill="currentColor" />
    <rect x="10.9" y="13.1" width="2.2" height="2.2" fill="currentColor" />
  </svg>
{/if}
