<script lang="ts">
  import { tick } from 'svelte';
  import { cubicOut } from 'svelte/easing';
  import ColorPickerPanel from './ColorPickerPanel.svelte';
  import { smoothReveal } from '../utils/transitions';
  import {
    PROJECT_ICONS,
    PROJECT_PRESET_COLORS,
    getProjectIconSvg,
  } from '../utils/projectIcons';

  interface Props {
    open: boolean;
    anchorX: number;
    anchorY: number;
    modeLabel?: 'create' | 'edit';
    initialName?: string;
    initialIcon?: string;
    initialColor?: string;
    initialInstructions?: string;
    onClose: () => void;
    onSave: (data: { name: string; icon: string; color: string; instructions: string }) => void;
  }

  let {
    open = false,
    anchorX = 240,
    anchorY = 120,
    modeLabel = 'create',
    initialName = '',
    initialIcon = 'folder',
    initialColor = '#F2F2F2',
    initialInstructions = '',
    onClose,
    onSave,
  }: Props = $props();

  let name = $state('');
  let icon = $state('folder');
  let color = $state('#F2F2F2');
  let instructions = $state('');
  let iconQuery = $state('');
  let stylePickerOpen = $state(false);
  let customColorOpen = $state(false);
  let instructionsOpen = $state(false);
  let nameInputEl = $state<HTMLInputElement | null>(null);

  const filteredIcons = $derived.by(() => {
    const q = iconQuery.trim().toLowerCase();
    if (!q) return PROJECT_ICONS;
    return PROJECT_ICONS.filter(
      it =>
        it.label.toLowerCase().includes(q) ||
        it.id.toLowerCase().includes(q) ||
        it.keywords.toLowerCase().includes(q),
    );
  });

  const isCustomColorActive = $derived(
    !PROJECT_PRESET_COLORS.some(c => c.toLowerCase() === color.toLowerCase()),
  );

  const canSave = $derived(name.trim().length > 0);

  const clampedPos = $derived.by(() => {
    const winW = typeof window !== 'undefined' ? window.innerWidth : 1280;
    const winH = typeof window !== 'undefined' ? window.innerHeight : 800;
    const panelW = 326;
    const estH = stylePickerOpen ? (customColorOpen ? 510 : 370) : (instructionsOpen ? 235 : 170);
    const left = Math.max(12, Math.min(anchorX, winW - panelW - 14));
    const top = Math.max(14, Math.min(anchorY, winH - estH - 14));
    return { left, top };
  });

  $effect(() => {
    if (!open) return;
    name = initialName;
    icon = initialIcon || 'folder';
    color = initialColor || '#F2F2F2';
    instructions = initialInstructions || '';
    iconQuery = '';
    stylePickerOpen = false;
    customColorOpen = false;
    instructionsOpen = Boolean(initialInstructions?.trim());
    void tick().then(() => nameInputEl?.focus());
  });

  function submit() {
    if (!canSave) return;
    onSave({
      name: name.trim(),
      icon,
      color,
      instructions: instructions.trim(),
    });
  }

  function popAnim(_node: HTMLElement, { duration = 260 }: { duration?: number } = {}) {
    return {
      duration,
      easing: cubicOut,
      css: (t: number, u: number) =>
        `opacity: ${t}; filter: blur(${(u * 7).toFixed(2)}px); transform: translate3d(${(-u * 10).toFixed(2)}px, ${(u * 4).toFixed(2)}px, 0) scale(${(0.95 + 0.05 * t).toFixed(4)});`,
    };
  }
</script>

<svelte:window
  onkeydown={e => {
    if (!open) return;
    if (e.key === 'Escape') {
      e.preventDefault();
      onClose();
    }
  }}
/>

{#if open}
  <div class="pp-backdrop" onclick={onClose} role="presentation">
    <div
      class="pp-card"
      style="left: {clampedPos.left}px; top: {clampedPos.top}px;"
      onclick={e => e.stopPropagation()}
      onmousedown={e => e.stopPropagation()}
      role="dialog"
      aria-label={modeLabel === 'edit' ? 'Edit project' : 'New project'}
      in:popAnim={{ duration: 260 }}
      out:popAnim={{ duration: 180 }}
    >
      <div class="pp-head">
        <span class="pp-title">{modeLabel === 'edit' ? 'Edit project' : 'New project'}</span>
      </div>

      <div class="pp-name-row">
        <button
          type="button"
          class="pp-icon-trigger"
          class:active={stylePickerOpen}
          style="color: {color}; background: color-mix(in srgb, {color} {stylePickerOpen ? '20%' : '13%'}, rgba(255,255,255,0.06));"
          onclick={() => (stylePickerOpen = !stylePickerOpen)}
          title="Choose icon and color"
          aria-label="Choose icon and color"
          aria-expanded={stylePickerOpen}
        >
          <svg width="17" height="17" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.95" stroke-linecap="round" stroke-linejoin="round">
            {@html getProjectIconSvg(icon)}
          </svg>
        </button>

        <input
          bind:this={nameInputEl}
          bind:value={name}
          type="text"
          class="pp-name-input"
          placeholder="Project name..."
          maxlength="48"
          autocomplete="off"
          onkeydown={e => {
            if (e.key === 'Enter') {
              e.preventDefault();
              submit();
            }
          }}
        />
      </div>

      {#if stylePickerOpen}
        <div class="pp-style-drawer" transition:smoothReveal={{ duration: 260 }}>
          <div class="pp-colors-row">
            {#each PROJECT_PRESET_COLORS as swatch (swatch)}
              {@const active = color.toLowerCase() === swatch.toLowerCase() && !customColorOpen}
              <button
                type="button"
                class="pp-swatch"
                class:active
                style="background: {swatch};"
                onclick={() => {
                  color = swatch;
                  customColorOpen = false;
                }}
                aria-label="Select color {swatch}"
              ></button>
            {/each}

            <button
              type="button"
              class="pp-custom-color-btn"
              class:active={customColorOpen || isCustomColorActive}
              style={isCustomColorActive ? `color: ${color};` : ''}
              onclick={() => (customColorOpen = !customColorOpen)}
              title="Custom color"
              aria-label="Custom color"
            >
              <svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round">
                <line x1="6" y1="4" x2="6" y2="20" />
                <line x1="4" y1="15" x2="8" y2="15" />
                <line x1="12" y1="4" x2="12" y2="20" />
                <line x1="10" y1="9" x2="14" y2="9" />
                <line x1="18" y1="4" x2="18" y2="20" />
                <line x1="16" y1="15" x2="20" y2="15" />
              </svg>
            </button>
          </div>

          {#if customColorOpen}
            <div transition:smoothReveal={{ duration: 240 }}>
              <ColorPickerPanel value={color} onChange={next => (color = next)} />
            </div>
          {/if}

          <div class="pp-icons-block">
            <input
              bind:value={iconQuery}
              type="text"
              class="pp-icon-search"
              placeholder="Search icons..."
              autocomplete="off"
            />
            <div class="pp-icon-grid" style="--pick-color: {color};">
              {#each filteredIcons as item (item.id)}
                {@const active = icon === item.id}
                <button
                  type="button"
                  class="pp-icon-cell"
                  class:active
                  style={active ? `background: color-mix(in srgb, ${color} 18%, rgba(255,255,255,0.08));` : ''}
                  onclick={() => (icon = item.id)}
                  title={item.label}
                  aria-label={item.label}
                >
                  <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.85" stroke-linecap="round" stroke-linejoin="round">
                    {@html item.svg}
                  </svg>
                </button>
              {/each}
            </div>
          </div>
        </div>
      {/if}

      <button
        type="button"
        class="pp-inst-toggle"
        onclick={() => (instructionsOpen = !instructionsOpen)}
      >
        <span>Instructions</span>
        <span class="pp-inst-opt">(optional)</span>
        <svg class="pp-inst-chev" class:open={instructionsOpen} width="11" height="11" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"><polyline points="6 9 12 15 18 9" /></svg>
      </button>

      {#if instructionsOpen}
        <div transition:smoothReveal={{ duration: 220 }}>
          <textarea
            bind:value={instructions}
            class="pp-inst-area"
            rows="2"
            placeholder="Custom instructions applied to every chat in this project..."
          ></textarea>
        </div>
      {/if}

      <div class="pp-footer">
        <button type="button" class="pp-btn-cancel" onclick={onClose}>Cancel</button>
        <button type="button" class="pp-btn-create" class:ready={canSave} disabled={!canSave} onclick={submit}>
          {modeLabel === 'edit' ? 'Save' : 'Create'}
        </button>
      </div>
    </div>
  </div>
{/if}

<style>
  .pp-backdrop {
    position: fixed;
    inset: 0;
    z-index: 4200;
    background: transparent;
  }

  .pp-card {
    position: fixed;
    width: 326px;
    padding: 13px 14px 12px;
    border-radius: 24px;
    border: none !important;
    outline: none !important;
    background: rgba(15, 15, 15, 0.94);
    backdrop-filter: blur(28px);
    -webkit-backdrop-filter: blur(28px);
    box-shadow: 0 24px 64px rgba(0, 0, 0, 0.72);
    display: flex;
    flex-direction: column;
    gap: 10px;
    box-sizing: border-box;
    user-select: none;
    transition: top 260ms cubic-bezier(0.16, 1, 0.3, 1);
  }

  :global(.light-theme) .pp-card {
    background: rgba(250, 250, 250, 0.96);
    box-shadow: 0 20px 54px rgba(0, 0, 0, 0.16);
  }

  .pp-head {
    display: flex;
    align-items: center;
    padding: 0 2px;
  }

  .pp-title {
    font-size: 12.5px;
    font-weight: 700;
    color: rgba(255, 255, 255, 0.9);
    letter-spacing: -0.1px;
  }

  :global(.light-theme) .pp-title {
    color: #141414;
  }

  .pp-name-row {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .pp-icon-trigger {
    width: 34px;
    height: 34px;
    min-width: 34px;
    border: none !important;
    outline: none !important;
    border-radius: 11px;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    cursor: pointer;
    transition:
      color 320ms cubic-bezier(0.16, 1, 0.3, 1),
      background 260ms cubic-bezier(0.16, 1, 0.3, 1),
      transform 200ms cubic-bezier(0.34, 1.45, 0.5, 1);
  }

  .pp-icon-trigger:hover {
    transform: scale(1.07);
  }

  .pp-icon-trigger:active {
    transform: scale(0.94);
  }

  .pp-style-drawer {
    display: flex;
    flex-direction: column;
    gap: 9px;
  }

  .pp-name-input {
    flex: 1;
    min-width: 0;
    height: 34px;
    padding: 0 11px;
    border: none !important;
    outline: none !important;
    border-radius: 12px;
    background: rgba(255, 255, 255, 0.06);
    color: #ffffff;
    font-family: var(--font-sans);
    font-size: 13px;
    font-weight: 500;
    transition: background 180ms ease;
  }

  .pp-name-input:focus {
    background: rgba(255, 255, 255, 0.1);
  }

  .pp-name-input::placeholder {
    color: rgba(255, 255, 255, 0.36);
  }

  :global(.light-theme) .pp-name-input {
    background: rgba(0, 0, 0, 0.06);
    color: #111111;
  }

  :global(.light-theme) .pp-name-input:focus {
    background: rgba(0, 0, 0, 0.1);
  }

  :global(.light-theme) .pp-name-input::placeholder {
    color: rgba(0, 0, 0, 0.4);
  }

  .pp-colors-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 5px;
    padding: 2px 2px;
  }

  .pp-swatch {
    width: 22px;
    height: 22px;
    border-radius: 999px;
    border: none;
    outline: none;
    cursor: pointer;
    box-shadow: 0 0 0 0 rgba(255, 255, 255, 0);
    transition: transform 200ms cubic-bezier(0.34, 1.45, 0.5, 1), box-shadow 220ms ease;
  }

  .pp-swatch:hover {
    transform: scale(1.14);
  }

  .pp-swatch.active {
    transform: scale(1.1);
    box-shadow: 0 0 0 2px #0f0f0f, 0 0 0 3.5px rgba(255, 255, 255, 0.9);
  }

  :global(.light-theme) .pp-swatch.active {
    box-shadow: 0 0 0 2px #fafafa, 0 0 0 3.5px rgba(0, 0, 0, 0.85);
  }

  .pp-custom-color-btn {
    width: 24px;
    height: 24px;
    border-radius: 999px;
    border: none;
    outline: none;
    background: rgba(255, 255, 255, 0.08);
    color: rgba(255, 255, 255, 0.72);
    display: inline-flex;
    align-items: center;
    justify-content: center;
    cursor: pointer;
    transition: background 180ms ease, color 300ms ease, transform 200ms cubic-bezier(0.16, 1, 0.3, 1);
  }

  .pp-custom-color-btn:hover,
  .pp-custom-color-btn.active {
    background: rgba(255, 255, 255, 0.16);
    color: #ffffff;
    transform: scale(1.08);
  }

  :global(.light-theme) .pp-custom-color-btn {
    background: rgba(0, 0, 0, 0.08);
    color: rgba(0, 0, 0, 0.72);
  }

  .pp-icons-block {
    display: flex;
    flex-direction: column;
    gap: 7px;
  }

  .pp-icon-search {
    width: 100%;
    height: 27px;
    padding: 0 10px;
    border: none;
    outline: none;
    border-radius: 10px;
    background: rgba(255, 255, 255, 0.05);
    color: #ffffff;
    font-family: var(--font-sans);
    font-size: 11.5px;
    box-sizing: border-box;
    transition: background 180ms ease;
  }

  .pp-icon-search:focus {
    background: rgba(255, 255, 255, 0.09);
  }

  .pp-icon-search::placeholder {
    color: rgba(255, 255, 255, 0.34);
  }

  :global(.light-theme) .pp-icon-search {
    background: rgba(0, 0, 0, 0.05);
    color: #111111;
  }

  .pp-icon-grid {
    display: grid;
    grid-template-columns: repeat(8, 1fr);
    gap: 3px;
    max-height: 132px;
    overflow-y: auto;
    padding: 2px 3px 2px 0;
    scrollbar-width: none;
    color: var(--pick-color, #F2F2F2);
    transition: color 340ms cubic-bezier(0.16, 1, 0.3, 1);
    -webkit-mask-image: linear-gradient(to bottom, #000 0px, #000 calc(100% - 14px), transparent 100%);
    mask-image: linear-gradient(to bottom, #000 0px, #000 calc(100% - 14px), transparent 100%);
  }

  .pp-icon-grid::-webkit-scrollbar {
    display: none;
  }

  .pp-icon-cell {
    height: 30px;
    border: none;
    outline: none;
    border-radius: 9px;
    background: transparent;
    color: inherit;
    opacity: 0.72;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    cursor: pointer;
    transition:
      background 220ms cubic-bezier(0.16, 1, 0.3, 1),
      opacity 180ms ease,
      color 340ms cubic-bezier(0.16, 1, 0.3, 1),
      transform 180ms cubic-bezier(0.34, 1.45, 0.5, 1);
  }

  .pp-icon-cell:hover {
    background: rgba(255, 255, 255, 0.08);
    opacity: 1;
    transform: scale(1.1);
  }

  .pp-icon-cell.active {
    opacity: 1;
    transform: scale(1.04);
  }

  :global(.light-theme) .pp-icon-cell:hover {
    background: rgba(0, 0, 0, 0.07);
  }

  .pp-inst-toggle {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    padding: 2px 3px;
    border: none;
    background: transparent;
    color: rgba(255, 255, 255, 0.68);
    font-family: var(--font-sans);
    font-size: 11.5px;
    font-weight: 550;
    cursor: pointer;
    align-self: flex-start;
    transition: color 160ms ease;
  }

  .pp-inst-toggle:hover {
    color: #ffffff;
  }

  .pp-inst-opt {
    color: rgba(255, 255, 255, 0.34);
    font-weight: 400;
  }

  .pp-inst-chev {
    transition: transform 240ms cubic-bezier(0.16, 1, 0.3, 1);
  }

  .pp-inst-chev.open {
    transform: rotate(180deg);
  }

  :global(.light-theme) .pp-inst-toggle {
    color: rgba(0, 0, 0, 0.68);
  }

  .pp-inst-area {
    width: 100%;
    padding: 8px 10px;
    border: none;
    outline: none;
    border-radius: 12px;
    background: rgba(255, 255, 255, 0.055);
    color: #ffffff;
    font-family: var(--font-sans);
    font-size: 12px;
    line-height: 1.45;
    resize: none;
    box-sizing: border-box;
    transition: background 180ms ease;
  }

  .pp-inst-area:focus {
    background: rgba(255, 255, 255, 0.09);
  }

  .pp-inst-area::placeholder {
    color: rgba(255, 255, 255, 0.34);
  }

  :global(.light-theme) .pp-inst-area {
    background: rgba(0, 0, 0, 0.055);
    color: #111111;
  }

  .pp-footer {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 8px;
    padding-top: 2px;
  }

  .pp-btn-cancel {
    height: 32px;
    border: none !important;
    outline: none !important;
    border-radius: 999px;
    background: rgba(255, 255, 255, 0.09);
    color: rgba(255, 255, 255, 0.82);
    font-family: var(--font-sans);
    font-size: 12.5px;
    font-weight: 600;
    cursor: pointer;
    transition: background 160ms ease, color 160ms ease, transform 150ms cubic-bezier(0.16, 1, 0.3, 1);
  }

  .pp-btn-cancel:hover {
    background: rgba(255, 255, 255, 0.14);
    color: #ffffff;
  }

  .pp-btn-cancel:active {
    transform: scale(0.97);
  }

  :global(.light-theme) .pp-btn-cancel {
    background: rgba(0, 0, 0, 0.08);
    color: #141414;
  }

  .pp-btn-create {
    height: 32px;
    border: none !important;
    outline: none !important;
    border-radius: 999px;
    background: rgba(255, 255, 255, 0.16);
    color: rgba(255, 255, 255, 0.38);
    font-family: var(--font-sans);
    font-size: 12.5px;
    font-weight: 700;
    cursor: default;
    transition: background 200ms ease, color 200ms ease, transform 160ms cubic-bezier(0.34, 1.45, 0.5, 1), box-shadow 200ms ease;
  }

  .pp-btn-create.ready {
    background: #ffffff;
    color: #000000;
    cursor: pointer;
    box-shadow: 0 4px 16px rgba(255, 255, 255, 0.16);
  }

  .pp-btn-create.ready:hover {
    background: #f2f2f2;
    transform: translateY(-0.5px);
  }

  .pp-btn-create.ready:active {
    transform: scale(0.97);
  }

  :global(.light-theme) .pp-btn-create.ready {
    background: #121212;
    color: #ffffff;
    box-shadow: 0 4px 14px rgba(0, 0, 0, 0.18);
  }
</style>
