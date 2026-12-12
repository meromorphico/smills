<script lang="ts">
  import pkg from '../../../package.json';
  import { IS_MACOS } from '../utils/platform';

  let { isMaximized = false }: { isMaximized?: boolean } = $props();

  const rawVersion = pkg.version || '0.1.2-beta';
  const appVersion = rawVersion.replace(/-beta/i, ' Beta');

  async function minimize() {
    try {
      const { getCurrentWindow } = await import('@tauri-apps/api/window');
      await getCurrentWindow().minimize();
    } catch (e) {
      console.error(e);
    }
  }

  async function toggleMaximize() {
    try {
      const { getCurrentWindow } = await import('@tauri-apps/api/window');
      const win = getCurrentWindow();
      const max = await win.isMaximized();
      if (max) await win.unmaximize();
      else await win.maximize();
    } catch (e) {
      console.error(e);
    }
  }

  async function closeWin() {
    try {
      const { getCurrentWindow } = await import('@tauri-apps/api/window');
      await getCurrentWindow().close();
    } catch (e) {
      console.error(e);
    }
  }
</script>

<div
  class="titlebar-drag-strip"
  data-tauri-drag-region
  ondblclick={toggleMaximize}
  aria-hidden="true"
></div>

<div class="window-island" class:maximized={isMaximized} class:is-macos={IS_MACOS}>
  <div class="island-brand" data-tauri-drag-region ondblclick={toggleMaximize}>
    <span class="island-app-name" data-tauri-drag-region>Smills</span>
    <span class="island-app-ver" data-tauri-drag-region>{appVersion}</span>
  </div>

  {#if !IS_MACOS}
    <span class="island-sep" aria-hidden="true"></span>

    <div class="island-controls">
      <button type="button" class="tb-btn tb-min" onclick={minimize} aria-label="Minimize">
        <span class="tb-btn-pill">
          <svg width="10" height="10" viewBox="0 0 10 10" fill="none" stroke="currentColor" stroke-width="1.25" stroke-linecap="round">
            <path d="M1.5 5 H8.5" />
          </svg>
        </span>
      </button>

      <button
        type="button"
        class="tb-btn tb-max"
        onclick={toggleMaximize}
        aria-label={isMaximized ? 'Restore' : 'Maximize'}
      >
        <span class="tb-btn-pill">
          {#if isMaximized}
            <svg width="10" height="10" viewBox="0 0 10 10" fill="none" stroke="currentColor" stroke-width="1.15" stroke-linecap="round" stroke-linejoin="round">
              <rect x="1.5" y="3" width="5.5" height="5.5" rx="0.8" />
              <path d="M3.2 3V2.2a.7.7 0 0 1 .7-.7h4a.7.7 0 0 1 .7.7v4a.7.7 0 0 1-.7.7H7" />
            </svg>
          {:else}
            <svg width="10" height="10" viewBox="0 0 10 10" fill="none" stroke="currentColor" stroke-width="1.2">
              <rect x="1.5" y="1.5" width="7" height="7" rx="1" />
            </svg>
          {/if}
        </span>
      </button>

      <button type="button" class="tb-btn tb-close" onclick={closeWin} aria-label="Close">
        <span class="tb-btn-pill">
          <svg width="10" height="10" viewBox="0 0 10 10" fill="none" stroke="currentColor" stroke-width="1.35" stroke-linecap="round">
            <path d="M1.5 1.5 L8.5 8.5 M8.5 1.5 L1.5 8.5" />
          </svg>
        </span>
      </button>
    </div>
  {/if}
</div>

<style>
  .titlebar-drag-strip {
    position: absolute;
    top: 0;
    left: var(--sidebar-cur-w, var(--sidebar-w, 44px));
    right: var(--island-cur-w, 210px);
    height: 16px;
    z-index: 400;
    -webkit-app-region: drag;
    background: transparent;
    user-select: none;
  }

  .window-island {
    position: absolute;
    top: 0;
    right: 0;
    width: max-content;
    height: var(--island-h, 29px);
    padding-left: 11px;
    display: flex;
    align-items: center;
    background: transparent;
    border-bottom-left-radius: var(--island-r, 11px);
    z-index: 5000;
    user-select: none;
    pointer-events: auto;
    box-sizing: border-box;
  }

  .window-island.is-macos {
    padding-right: 11px;
  }

  .island-brand {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    height: 100%;
    padding-right: 3px;
    -webkit-app-region: drag;
    cursor: default;
    white-space: nowrap;
  }

  .island-app-name {
    font-size: 11.5px;
    font-weight: 700;
    letter-spacing: -0.02em;
    color: var(--shell-text, #f2f2f2);
    line-height: 1;
  }

  .island-app-ver {
    font-family: var(--font-mono);
    font-size: 10px;
    font-weight: 600;
    letter-spacing: 0.01em;
    color: var(--shell-text-faint, rgba(255, 255, 255, 0.58));
    line-height: 1;
  }

  .island-sep {
    width: 1px;
    height: 10px;
    margin: 0 3px 0 5px;
    background: var(--shell-hover, rgba(255, 255, 255, 0.14));
    flex-shrink: 0;
  }

  .island-controls {
    display: flex;
    align-items: stretch;
    height: 100%;
    -webkit-app-region: no-drag;
  }

  .tb-btn {
    width: 30px;
    height: 100%;
    display: flex;
    align-items: center;
    justify-content: center;
    border: none;
    outline: none;
    background: transparent;
    color: var(--shell-text-dim, #9a9a9a);
    cursor: pointer;
    padding: 0;
    -webkit-app-region: no-drag;
  }

  .tb-close {
    width: 34px;
    padding-right: 3px;
  }

  .tb-btn-pill {
    width: 24px;
    height: 20px;
    border-radius: 6px;
    display: flex;
    align-items: center;
    justify-content: center;
    transition:
      background-color 140ms ease,
      color 140ms ease,
      transform 120ms ease;
  }

  .tb-btn:hover {
    color: var(--shell-text, #ffffff);
  }

  .tb-btn:hover .tb-btn-pill {
    background: var(--shell-hover, rgba(255, 255, 255, 0.1));
  }

  .tb-btn:active .tb-btn-pill {
    transform: scale(0.92);
  }

  .tb-close:hover {
    color: #ffffff;
  }

  .tb-close:hover .tb-btn-pill {
    background: #e53e3e;
  }
</style>
