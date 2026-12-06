<script lang="ts">
  interface Props {
    value: string;
    onChange: (hex: string) => void;
  }

  let { value = '#F2F2F2', onChange }: Props = $props();

  let hue = $state(0);
  let sat = $state(0);
  let val = $state(0.95);
  let hexInput = $state('#F2F2F2');
  let svEl = $state<HTMLDivElement | null>(null);
  let hueEl = $state<HTMLDivElement | null>(null);
  let draggingSV = false;
  let draggingHue = false;

  function hsvToHex(h: number, s: number, v: number): string {
    const c = v * s;
    const x = c * (1 - Math.abs(((h / 60) % 2) - 1));
    const m = v - c;
    let r = 0;
    let g = 0;
    let b = 0;
    if (h < 60) { r = c; g = x; }
    else if (h < 120) { r = x; g = c; }
    else if (h < 180) { g = c; b = x; }
    else if (h < 240) { g = x; b = c; }
    else if (h < 300) { r = x; b = c; }
    else { r = c; b = x; }
    const toHex = (n: number) => Math.round((n + m) * 255).toString(16).padStart(2, '0');
    return `#${toHex(r)}${toHex(g)}${toHex(b)}`.toUpperCase();
  }

  function hexToHsv(hex: string): { h: number; s: number; v: number } | null {
    const clean = hex.trim().replace(/^#/, '');
    if (!/^[0-9a-fA-F]{6}$/.test(clean)) return null;
    const r = parseInt(clean.slice(0, 2), 16) / 255;
    const g = parseInt(clean.slice(2, 4), 16) / 255;
    const b = parseInt(clean.slice(4, 6), 16) / 255;
    const max = Math.max(r, g, b);
    const min = Math.min(r, g, b);
    const d = max - min;
    let h = 0;
    if (d !== 0) {
      if (max === r) h = 60 * (((g - b) / d) % 6);
      else if (max === g) h = 60 * ((b - r) / d + 2);
      else h = 60 * ((r - g) / d + 4);
    }
    if (h < 0) h += 360;
    const s = max === 0 ? 0 : d / max;
    return { h, s, v: max };
  }

  $effect(() => {
    const norm = value.toUpperCase();
    if (norm !== hexInput.toUpperCase()) {
      const parsed = hexToHsv(norm);
      if (parsed) {
        if (parsed.s > 0.01) hue = parsed.h;
        sat = parsed.s;
        val = parsed.v;
        hexInput = norm;
      }
    }
  });

  function emitCurrent() {
    const next = hsvToHex(hue, sat, val);
    hexInput = next;
    onChange(next);
  }

  function updateSV(clientX: number, clientY: number) {
    if (!svEl) return;
    const rect = svEl.getBoundingClientRect();
    sat = Math.max(0, Math.min(1, (clientX - rect.left) / rect.width));
    val = Math.max(0, Math.min(1, 1 - (clientY - rect.top) / rect.height));
    emitCurrent();
  }

  function updateHue(clientX: number) {
    if (!hueEl) return;
    const rect = hueEl.getBoundingClientRect();
    hue = Math.max(0, Math.min(359.9, ((clientX - rect.left) / rect.width) * 360));
    emitCurrent();
  }

  function onPointerMove(e: PointerEvent) {
    if (draggingSV) updateSV(e.clientX, e.clientY);
    if (draggingHue) updateHue(e.clientX);
  }

  function onPointerUp() {
    draggingSV = false;
    draggingHue = false;
  }

  function onHexInput(e: Event) {
    const raw = (e.currentTarget as HTMLInputElement).value.trim();
    hexInput = raw.startsWith('#') ? raw.toUpperCase() : `#${raw.toUpperCase()}`;
    const parsed = hexToHsv(hexInput);
    if (parsed) {
      if (parsed.s > 0.01) hue = parsed.h;
      sat = parsed.s;
      val = parsed.v;
      onChange(hexInput);
    }
  }
</script>

<svelte:window onpointermove={onPointerMove} onpointerup={onPointerUp} />

<div class="cp-wrap">
  <div
    class="cp-sv"
    bind:this={svEl}
    style="background-color: hsl({hue}, 100%, 50%);"
    onpointerdown={e => {
      e.preventDefault();
      draggingSV = true;
      updateSV(e.clientX, e.clientY);
    }}
    role="presentation"
  >
    <div class="cp-sv-white"></div>
    <div class="cp-sv-black"></div>
    <div
      class="cp-sv-thumb"
      style="left: {(sat * 100).toFixed(1)}%; top: {((1 - val) * 100).toFixed(1)}%; background: {hexInput};"
    ></div>
  </div>

  <div
    class="cp-hue"
    bind:this={hueEl}
    onpointerdown={e => {
      e.preventDefault();
      draggingHue = true;
      updateHue(e.clientX);
    }}
    role="presentation"
  >
    <div
      class="cp-hue-thumb"
      style="left: {((hue / 360) * 100).toFixed(1)}%; background: hsl({hue}, 100%, 50%);"
    ></div>
  </div>

  <div class="cp-hex-row">
    <span class="cp-hex-swatch" style="background: {hexInput};"></span>
    <span class="cp-hex-prefix">#</span>
    <input
      type="text"
      class="cp-hex-input"
      value={hexInput.replace(/^#/, '')}
      maxlength="6"
      spellcheck="false"
      autocomplete="off"
      oninput={onHexInput}
      aria-label="Hex color"
    />
  </div>
</div>

<style>
  .cp-wrap {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 8px;
    border-radius: 15px;
    background: rgba(255, 255, 255, 0.04);
  }

  :global(.light-theme) .cp-wrap {
    background: rgba(0, 0, 0, 0.045);
  }

  .cp-sv {
    position: relative;
    width: 100%;
    height: 112px;
    border-radius: 11px;
    overflow: hidden;
    cursor: crosshair;
    touch-action: none;
  }

  .cp-sv-white {
    position: absolute;
    inset: 0;
    background: linear-gradient(to right, #ffffff, rgba(255, 255, 255, 0));
  }

  .cp-sv-black {
    position: absolute;
    inset: 0;
    background: linear-gradient(to top, #000000, rgba(0, 0, 0, 0));
  }

  .cp-sv-thumb {
    position: absolute;
    width: 13px;
    height: 13px;
    border-radius: 999px;
    border: 2px solid #ffffff;
    box-shadow: 0 2px 8px rgba(0, 0, 0, 0.65);
    transform: translate(-50%, -50%);
    pointer-events: none;
  }

  .cp-hue {
    position: relative;
    width: 100%;
    height: 10px;
    border-radius: 999px;
    background: linear-gradient(to right, #ff0000 0%, #ffff00 17%, #00ff00 33%, #00ffff 50%, #0000ff 67%, #ff00ff 83%, #ff0000 100%);
    cursor: pointer;
    touch-action: none;
  }

  .cp-hue-thumb {
    position: absolute;
    top: 50%;
    width: 14px;
    height: 14px;
    border-radius: 999px;
    border: 2px solid #ffffff;
    box-shadow: 0 2px 6px rgba(0, 0, 0, 0.55);
    transform: translate(-50%, -50%);
    pointer-events: none;
  }

  .cp-hex-row {
    display: flex;
    align-items: center;
    gap: 6px;
    height: 28px;
    padding: 0 10px;
    border-radius: 10px;
    background: rgba(255, 255, 255, 0.06);
  }

  :global(.light-theme) .cp-hex-row {
    background: rgba(0, 0, 0, 0.06);
  }

  .cp-hex-swatch {
    width: 12px;
    height: 12px;
    border-radius: 999px;
    flex-shrink: 0;
  }

  .cp-hex-prefix {
    font-family: var(--font-mono, monospace);
    font-size: 11.5px;
    color: rgba(255, 255, 255, 0.42);
  }

  :global(.light-theme) .cp-hex-prefix {
    color: rgba(0, 0, 0, 0.42);
  }

  .cp-hex-input {
    flex: 1;
    min-width: 0;
    border: none;
    outline: none;
    background: transparent;
    color: #ffffff;
    font-family: var(--font-mono, monospace);
    font-size: 11.5px;
    font-weight: 600;
    letter-spacing: 0.4px;
  }

  :global(.light-theme) .cp-hex-input {
    color: #111111;
  }
</style>
