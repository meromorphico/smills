<script lang="ts">
  import { page } from '$app/state';

  function resetAll() {
    try {
      localStorage.clear();
      sessionStorage.clear();
    } catch {}
    window.location.href = '/';
  }
</script>

<div class="err-screen">
  <div class="err-box">
    <div class="err-code">{page.status}</div>
    <div class="err-title">{page.error?.message || 'Internal Error'}</div>
    {#if page.error}
      <pre class="err-stack">{(page.error as any)?.stack || JSON.stringify(page.error, null, 2)}</pre>
    {/if}
    <div class="err-actions">
      <button class="btn-reset" onclick={resetAll}>
        Reset saved data and reload
      </button>
      <button class="btn-reload" onclick={() => window.location.reload()}>
        Retry
      </button>
    </div>
  </div>
</div>

<style>
  .err-screen {
    position: fixed;
    inset: 0;
    background: #0e0e0e;
    color: #e0e0e0;
    font-family: -apple-system, BlinkMacSystemFont, 'Segoe UI', Roboto, sans-serif;
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 24px;
    z-index: 99999;
  }
  .err-box {
    max-width: 560px;
    width: 100%;
    background: #181818;
    border: 1px solid rgba(255, 255, 255, 0.1);
    border-radius: 16px;
    padding: 28px;
    box-shadow: 0 16px 40px rgba(0, 0, 0, 0.6);
  }
  .err-code {
    font-size: 32px;
    font-weight: 800;
    color: #ff5555;
    margin-bottom: 6px;
  }
  .err-title {
    font-size: 16px;
    font-weight: 600;
    color: #ffffff;
    margin-bottom: 16px;
  }
  .err-stack {
    font-family: 'JetBrains Mono', monospace;
    font-size: 11px;
    background: #101010;
    border: 1px solid rgba(255, 255, 255, 0.06);
    border-radius: 8px;
    padding: 12px;
    color: #aaa;
    white-space: pre-wrap;
    word-break: break-all;
    max-height: 200px;
    overflow-y: auto;
    margin-bottom: 20px;
  }
  .err-actions {
    display: flex;
    gap: 12px;
    flex-wrap: wrap;
  }
  .btn-reset {
    background: #ffffff;
    color: #000000;
    border: none;
    border-radius: 999px;
    padding: 10px 20px;
    font-weight: 700;
    font-size: 12px;
    cursor: pointer;
    transition: opacity 150ms;
  }
  .btn-reset:hover {
    opacity: 0.9;
  }
  .btn-reload {
    background: rgba(255, 255, 255, 0.1);
    color: #ffffff;
    border: none;
    border-radius: 999px;
    padding: 10px 20px;
    font-weight: 600;
    font-size: 12px;
    cursor: pointer;
  }
  .btn-reload:hover {
    background: rgba(255, 255, 255, 0.16);
  }
</style>
