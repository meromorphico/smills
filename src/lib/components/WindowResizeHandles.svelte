<script lang="ts">
  type ResizeDir =
    | 'East'
    | 'North'
    | 'NorthEast'
    | 'NorthWest'
    | 'South'
    | 'SouthEast'
    | 'SouthWest'
    | 'West';

  async function beginResize(dir: ResizeDir, e: MouseEvent) {
    if (e.button !== 0) return;
    e.preventDefault();
    try {
      const { getCurrentWindow } = await import('@tauri-apps/api/window');
      await getCurrentWindow().startResizeDragging(dir);
    } catch {}
  }
</script>

<div class="win-resize-layer" aria-hidden="true">
  <div class="rz-edge rz-n" role="presentation" onmousedown={e => beginResize('North', e)}></div>
  <div class="rz-edge rz-s" role="presentation" onmousedown={e => beginResize('South', e)}></div>
  <div class="rz-edge rz-e" role="presentation" onmousedown={e => beginResize('East', e)}></div>
  <div class="rz-edge rz-w" role="presentation" onmousedown={e => beginResize('West', e)}></div>
  <div class="rz-corner rz-nw" role="presentation" onmousedown={e => beginResize('NorthWest', e)}></div>
  <div class="rz-corner rz-ne" role="presentation" onmousedown={e => beginResize('NorthEast', e)}></div>
  <div class="rz-corner rz-sw" role="presentation" onmousedown={e => beginResize('SouthWest', e)}></div>
  <div class="rz-corner rz-se" role="presentation" onmousedown={e => beginResize('SouthEast', e)}></div>
</div>

<style>
  .win-resize-layer {
    position: absolute;
    inset: 0;
    pointer-events: none;
    z-index: 4800;
  }

  .rz-edge,
  .rz-corner {
    position: absolute;
    pointer-events: auto;
    background: transparent;
    -webkit-app-region: no-drag;
  }

  .rz-n {
    top: 0;
    left: 8px;
    right: 8px;
    height: 5px;
    cursor: ns-resize;
  }

  .rz-s {
    bottom: 0;
    left: 8px;
    right: 8px;
    height: 6px;
    cursor: ns-resize;
  }

  .rz-e {
    top: 8px;
    right: 0;
    bottom: 8px;
    width: 6px;
    cursor: ew-resize;
  }

  .rz-w {
    top: 8px;
    left: 0;
    bottom: 8px;
    width: 6px;
    cursor: ew-resize;
  }

  .rz-corner {
    width: 8px;
    height: 8px;
  }

  .rz-nw {
    top: 0;
    left: 0;
    cursor: nwse-resize;
  }

  .rz-ne {
    top: 0;
    right: 0;
    cursor: nesw-resize;
  }

  .rz-sw {
    bottom: 0;
    left: 0;
    cursor: nesw-resize;
  }

  .rz-se {
    bottom: 0;
    right: 0;
    cursor: nwse-resize;
  }
</style>
