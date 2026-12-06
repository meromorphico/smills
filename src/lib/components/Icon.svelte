<script lang="ts">
  export type IconName =
    | 'chat'
    | 'models'
    | 'settings'
    | 'sliders'
    | 'plus'
    | 'send'
    | 'close'
    | 'file'
    | 'download'
    | 'trash'
    | 'refresh'
    | 'cpu'
    | 'ram'
    | 'gpu'
    | 'os'
    | 'folder'
    | 'check'
    | 'alert'
    | 'zap'
    | 'external'
    | 'bulb'
    | 'timer'
    | 'gauge'
    | 'tokens'
    | 'chevron'
    | 'copy'
    | 'regenerate'
    | 'pin'
    | 'pencil'
    | 'paperclip'
    | 'globe'
    | 'more'
    | 'heart'
    | 'pause'
    | 'play'
    | 'info'
    | 'code'
    | 'folderPlus'
    | 'folderOff'
    | 'folderZap'
    | 'terminal'
    | 'search'
    | 'eye'
    | 'maximize'
    | 'minimize'
    | 'calculator'
    | 'palette'
    | 'dependencies'
    | 'box'
    | 'zoomIn'
    | 'zoomOut'
    | 'mic'
    | 'browser'
    | 'eraser';

  let {
    name,
    size = 18,
    strokeWidth = 1.8,
  }: {
    name: IconName;
    size?: number;
    strokeWidth?: number;
  } = $props();
</script>

<svg
  width={size}
  height={size}
  viewBox="0 0 24 24"
  fill="none"
  stroke="currentColor"
  stroke-width={strokeWidth}
  stroke-linecap="round"
  stroke-linejoin="round"
  style="overflow: visible;"
  aria-hidden="true"
>
  {#if name === 'chat'}
    <path class="icon-part chat-box" d="M19 11.5v5.3a4.2 4.2 0 0 1-4.2 4.2H7.2a4.2 4.2 0 0 1-4.2-4.2V7.2a4.2 4.2 0 0 1 4.2-4.2h5.8" />
    <path class="icon-part chat-pen" d="M18.5 2.5a2.121 2.121 0 0 1 3 3L12 15l-4 1 1-4 9.5-9.5z" />
  {:else if name === 'models'}
    <path class="icon-part layer layer-top" d="M12 2 2 7l10 5 10-5-10-5z" />
    <path class="icon-part layer layer-mid" d="m2 12 10 5 10-5" />
    <path class="icon-part layer layer-bot" d="m2 17 10 5 10-5" />
  {:else if name === 'settings'}
    <path class="icon-part gear-body" d="M12.22 2h-.44a2 2 0 0 0-2 2v.18a2 2 0 0 1-1 1.73l-.43.25a2 2 0 0 1-2 0l-.15-.08a2 2 0 0 0-2.73.73l-.22.38a2 2 0 0 0 .73 2.73l.15.1a2 2 0 0 1 1 1.72v.51a2 2 0 0 1-1 1.74l-.15.09a2 2 0 0 0-.73 2.73l.22.38a2 2 0 0 0 2.73.73l.15-.08a2 2 0 0 1 2 0l.43.25a2 2 0 0 1 1 1.73V20a2 2 0 0 0 2 2h.44a2 2 0 0 0 2-2v-.18a2 2 0 0 1 1-1.73l.43-.25a2 2 0 0 1 2 0l.15.08a2 2 0 0 0 2.73-.73l.22-.39a2 2 0 0 0-.73-2.73l-.15-.08a2 2 0 0 1-1-1.74v-.5a2 2 0 0 1 1-1.74l.15-.09a2 2 0 0 0 .73-2.73l-.22-.38a2 2 0 0 0-2.73-.73l-.15.08a2 2 0 0 1-2 0l-.43-.25a2 2 0 0 1-1-1.73V4a2 2 0 0 0-2-2z" />
    <circle class="icon-part gear-hole" cx="12" cy="12" r="3" />
{:else if name === 'sliders'}
    <path class="icon-part slider-track slider-track-1" pathLength="18" stroke-dasharray="20 4.6 40" stroke-dashoffset="9.3" d="M4 3V21" />
    <path class="icon-part slider-track slider-track-2" pathLength="18" stroke-dasharray="20 4.6 40" stroke-dashoffset="17.3" d="M12 3V21" />
    <path class="icon-part slider-track slider-track-3" pathLength="18" stroke-dasharray="20 4.6 40" stroke-dashoffset="9.3" d="M20 3V21" />
    <line class="icon-part slider-knob slider-knob-1" x1="2" y1="16" x2="6" y2="16" />
    <line class="icon-part slider-knob slider-knob-2" x1="10" y1="8" x2="14" y2="8" />
    <line class="icon-part slider-knob slider-knob-3" x1="18" y1="16" x2="22" y2="16" />
  {:else if name === 'palette'}
    <g class="icon-part palette-group">
      <path class="icon-part palette-board" d="M12 22a1 1 0 0 1 0-20 10 9 0 0 1 10 9 5 5 0 0 1-5 5h-2.25a1.75 1.75 0 0 0-1.4 2.8l.3.4a1.75 1.75 0 0 1-1.4 2.8z" />
      <circle class="icon-part palette-dot palette-dot-1" cx="13.5" cy="6.5" r=".5" fill="currentColor" />
      <circle class="icon-part palette-dot palette-dot-2" cx="17.5" cy="10.5" r=".5" fill="currentColor" />
      <circle class="icon-part palette-dot palette-dot-3" cx="6.5" cy="12.5" r=".5" fill="currentColor" />
      <circle class="icon-part palette-dot palette-dot-4" cx="8.5" cy="7.5" r=".5" fill="currentColor" />
    </g>
  {:else if name === 'dependencies'}
    <path class="icon-part cube-body" d="M3.3 7.2 3 8v8a2 2 0 0 0 1 1.73l7 4a2 2 0 0 0 2 0l7-4A2 2 0 0 0 21 16V8l-.3-.8M12 22V12" />
    <path class="icon-part cube-lid" d="M3.3 7 4 6.27l7-4a2 2 0 0 1 2 0l7 4 .7.73L12 12Z" />
    <circle class="icon-part cube-core" cx="12" cy="10.5" r="1.35" fill="currentColor" stroke="none" />
  {:else if name === 'cpu'}
    <g class="icon-part cpu-chip">
      <rect class="icon-part cpu-frame" x="4" y="4" width="16" height="16" rx="2" />
      <rect class="icon-part cpu-core" x="9" y="9" width="6" height="6" rx="1" />
      <path class="icon-part cpu-pins-top" d="M9 2v2M12 2v2M15 2v2" />
      <path class="icon-part cpu-pins-bottom" d="M9 20v2M12 20v2M15 20v2" />
      <path class="icon-part cpu-pins-left" d="M2 9h2M2 12h2M2 15h2" />
      <path class="icon-part cpu-pins-right" d="M20 9h2M20 12h2M20 15h2" />
    </g>
  {:else if name === 'plus'}
    <path d="M12 5v14M5 12h14" />
  {:else if name === 'send'}
    <path d="M12 19V5M5 12l7-7 7 7" />
  {:else if name === 'close'}
    <path d="M18 6 6 18M6 6l12 12" />
  {:else if name === 'file'}
    <path d="M14 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8z" />
    <path d="M14 2v6h6" />
  {:else if name === 'download'}
    <path class="icon-part dl-bracket" d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4" />
    <path class="icon-part dl-arrow-head" d="m7 10 5 5 5-5" />
    <path class="icon-part dl-arrow-stem" d="M12 15V3" />
  {:else if name === 'trash'}
    <path class="icon-part trash-lid" d="M3 6.5h18M9 6.5V4.5a1.5 1.5 0 0 1 1.5-1.5h3a1.5 1.5 0 0 1 1.5 1.5V6.5" />
    <path class="icon-part trash-body" d="M5.5 6.5 6.7 19a2.5 2.5 0 0 0 2.5 2h5.6a2.5 2.5 0 0 0 2.5-2l1.2-12.5" />
    <line class="icon-part trash-line trash-line-1" x1="10" y1="10.5" x2="10" y2="16.5" />
    <line class="icon-part trash-line trash-line-2" x1="14" y1="10.5" x2="14" y2="16.5" />
  {:else if name === 'refresh'}
    <path d="M21 12a9 9 0 1 1-2.64-6.36L21 8" />
    <path d="M21 3v5h-5" />
  {:else if name === 'ram'}
    <path d="M6 19v-3M10 19v-3M14 19v-3M18 19v-3" />
    <path d="M8 11V9M12 11V9M16 11V9" />
    <path d="M2 15a24 24 0 0 1 20 0v4a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2Z" />
  {:else if name === 'gpu'}
    <rect x="2" y="4" width="20" height="12" rx="2" />
    <path d="M8 20h8M12 16v4" />
    <path d="M7 9h4M7 12h2" />
  {:else if name === 'disk'}
    <line x1="22" y1="12" x2="2" y2="12" />
    <path d="M5.45 5.11 2 12v6a2 2 0 0 0 2 2h16a2 2 0 0 0 2-2v-6l-3.45-6.89A2 2 0 0 0 16.76 4H7.24a2 2 0 0 0-1.79 1.11z" />
    <line x1="6" y1="16" x2="6.01" y2="16" />
    <line x1="10" y1="16" x2="10.01" y2="16" />
  {:else if name === 'os'}
    <path d="m4 17 6-6-6-6" />
    <path d="M12 19h8" />
  {:else if name === 'folder'}
    <path d="M4 20h16a2 2 0 0 0 2-2V8a2 2 0 0 0-2-2h-7.9a2 2 0 0 1-1.7-.9L9.6 3.9A2 2 0 0 0 7.9 3H4a2 2 0 0 0-2 2v13a2 2 0 0 0 2 2z" />
  {:else if name === 'check'}
    <path d="M20 6 9 17l-5-5" />
  {:else if name === 'alert'}
    <circle cx="12" cy="12" r="10" />
    <path d="M12 8v4M12 16h.01" />
  {:else if name === 'zap'}
    <g class="icon-part api-server-group">

      <path class="icon-part api-wave api-wave-1" d="M 9.2 2.2 Q 12 0.7 14.8 2.2" />
      <path class="icon-part api-wave api-wave-2" d="M 6.8 0.5 Q 12 -1.9 17.2 0.5" />


      <g class="icon-part api-blade api-blade-top">
        <rect x="3" y="4.2" width="18" height="6.2" rx="2.1" />
        <circle class="icon-part api-led api-led-top" cx="6.8" cy="7.3" r="0.9" fill="currentColor" stroke="none" />
        <line class="icon-part api-rail api-rail-top" x1="10.2" y1="7.3" x2="17.2" y2="7.3" />
        <circle class="icon-part api-packet api-packet-top" cx="10.2" cy="7.3" r="1.25" fill="currentColor" stroke="none" />
      </g>


      <g class="icon-part api-blade api-blade-bot">
        <rect x="3" y="13.6" width="18" height="6.2" rx="2.1" />
        <circle class="icon-part api-led api-led-bot" cx="6.8" cy="16.7" r="0.9" fill="currentColor" stroke="none" />
        <line class="icon-part api-rail api-rail-bot" x1="10.2" y1="16.7" x2="17.2" y2="16.7" />
        <circle class="icon-part api-packet api-packet-bot" cx="10.2" cy="16.7" r="1.25" fill="currentColor" stroke="none" />
      </g>
    </g>
  {:else if name === 'external'}
    <path d="M18 13v6a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2h6" />
    <path d="M15 3h6v6" />
    <path d="M10 14 21 3" />
  {:else if name === 'bulb'}
    <path d="M9 18h6" />
    <path d="M10 21h4" />
    <path d="M12 3a6.5 6.5 0 0 0-3.7 11.8c.7.5 1.2 1.3 1.2 2.2h5c0-.9.5-1.7 1.2-2.2A6.5 6.5 0 0 0 12 3z" />
  {:else if name === 'timer'}
    <path d="M10 2h4" />
    <circle cx="12" cy="14" r="8" />
    <path d="M12 14l3-3" />
  {:else if name === 'gauge'}
    <path d="m12 14 4-4" />
    <path d="M3.34 19a10 10 0 1 1 17.32 0" />
  {:else if name === 'tokens'}
    <ellipse cx="12" cy="5" rx="9" ry="3" />
    <path d="M3 5v14c0 1.66 4 3 9 3s9-1.34 9-3V5" />
    <path d="M3 12c0 1.66 4 3 9 3s9-1.34 9-3" />
  {:else if name === 'chevron'}
    <path d="m6 9 6 6 6-6" />
  {:else if name === 'copy'}
    <rect x="9" y="9" width="13" height="13" rx="2" />
    <path d="M5 15H4a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h9a2 2 0 0 1 2 2v1" />
  {:else if name === 'regenerate'}
    <path d="M21 12a9 9 0 1 1-2.64-6.36L21 8" />
    <path d="M21 3v5h-5" />
  {:else if name === 'info'}
    <circle cx="12" cy="12" r="10" />
    <path d="M12 16v-4" />
    <path d="M12 8h.01" />
  {:else if name === 'pin'}
    <line class="icon-part pin-board" x1="2.2" y1="4.5" x2="2.2" y2="19.5" stroke-linecap="round" />
    <path class="icon-part pin-needle" d="M12 17v5" />
    <path class="icon-part pin-head" d="M9 10.76a2 2 0 0 1-1.11 1.79l-1.78.9A2 2 0 0 0 5 15.24V16a1 1 0 0 0 1 1h12a1 1 0 0 0 1-1v-.76a2 2 0 0 0-1.11-1.79l-1.78-.9A2 2 0 0 1 15 10.76V7a1 1 0 0 1 1-1 2 2 0 0 0 0-4H8a2 2 0 0 0 0 4 1 1 0 0 1 1 1z" />
  {:else if name === 'pencil'}
    <path
      class="icon-part pencil-trail"
      pathLength="100"
      stroke-dasharray="100"
      stroke-dashoffset="100"
      d="M 2.3 21.6 C 4.5 19.3, 6.2 22.3, 8.6 20.6 C 11.0 18.9, 13.0 22.3, 15.5 20.6 C 17.5 19.2, 19.3 21.5, 21.0 20.4"
    />
    <path class="icon-part pencil-body" d="M21.174 6.812a1 1 0 0 0-3.986-3.987L3.842 16.174a2 2 0 0 0-.5.83l-1.321 4.352a.5.5 0 0 0 .623.622l4.353-1.32a2 2 0 0 0 .83-.497z" />
    <path class="icon-part pencil-band" d="m15 5 4 4" />
  {:else if name === 'paperclip'}
    <path d="m21.44 11.05-9.19 9.19a6 6 0 0 1-8.49-8.49l8.57-8.57A4 4 0 1 1 18 8.84l-8.59 8.57a2 2 0 0 1-2.83-2.83l8.49-8.48" />
  {:else if name === 'globe'}
    <circle cx="12" cy="12" r="10" />
    <path d="M12 2a14.5 14.5 0 0 0 0 20 14.5 14.5 0 0 0 0-20" />
    <path d="M2 12h20" />
  {:else if name === 'more'}
    <circle cx="5" cy="12" r="1.4" fill="currentColor" stroke="none" />
    <circle cx="12" cy="12" r="1.4" fill="currentColor" stroke="none" />
    <circle cx="19" cy="12" r="1.4" fill="currentColor" stroke="none" />
  {:else if name === 'heart'}
    <path d="M19 14c1.49-1.46 3-3.21 3-5.5A5.5 5.5 0 0 0 16.5 3c-1.76 0-3 .5-4.5 2-1.5-1.5-2.74-2-4.5-2A5.5 5.5 0 0 0 2 8.5c0 2.3 1.5 4.05 3 5.5l7 7z" />
  {:else if name === 'pause'}
    <rect x="6" y="4" width="4" height="16" rx="1" />
    <rect x="14" y="4" width="4" height="16" rx="1" />
  {:else if name === 'play'}
    <path d="M7 4.5v15a.5.5 0 0 0 .76.43l12.2-7.5a.5.5 0 0 0 0-.86L7.76 4.07A.5.5 0 0 0 7 4.5z" />
  {:else if name === 'code'}
    <polyline class="icon-part code-left-bracket" points="8 7 3 12 8 17" />
    <polyline class="icon-part code-right-bracket" points="16 7 21 12 16 17" />
    <circle class="icon-part code-spark" cx="12" cy="12" r="1.5" fill="currentColor" stroke="none" />
    <line class="icon-part code-slash" x1="13.8" y1="4.5" x2="10.2" y2="19.5" />
  {:else if name === 'folderPlus'}
    <path d="M4 20h16a2 2 0 0 0 2-2V8a2 2 0 0 0-2-2h-7.9a2 2 0 0 1-1.7-.9L9.6 3.9A2 2 0 0 0 7.9 3H4a2 2 0 0 0-2 2v13a2 2 0 0 0 2 2z" />
    <path d="M12 10v6M9 13h6" />
  {:else if name === 'folderOff'}
    <path d="M4 20h16a2 2 0 0 0 2-2V8a2 2 0 0 0-2-2h-7.9a2 2 0 0 1-1.7-.9L9.6 3.9A2 2 0 0 0 7.9 3H4a2 2 0 0 0-2 2v13a2 2 0 0 0 2 2z" />
    <line x1="2" y1="2" x2="22" y2="22" />
  {:else if name === 'folderZap'}
    <path d="M4 20h16a2 2 0 0 0 2-2V8a2 2 0 0 0-2-2h-7.9a2 2 0 0 1-1.7-.9L9.6 3.9A2 2 0 0 0 7.9 3H4a2 2 0 0 0-2 2v13a2 2 0 0 0 2 2z" />
    <path d="M13 9.5 10 14h3l-1 4 4-5h-3z" />
  {:else if name === 'terminal'}
    <polyline points="4 17 10 11 4 5" />
    <line x1="12" y1="19" x2="20" y2="19" />
  {:else if name === 'browser'}
    <rect width="18" height="15" x="3" y="4" rx="2.5" />
    <line x1="3" y1="8.5" x2="21" y2="8.5" />
    <circle cx="6" cy="6.2" r="0.75" fill="currentColor" />
    <circle cx="8.5" cy="6.2" r="0.75" fill="currentColor" />
    <circle cx="11" cy="6.2" r="0.75" fill="currentColor" />
  {:else if name === 'search'}
    <circle cx="11" cy="11" r="8" />
    <line x1="21" y1="21" x2="16.65" y2="16.65" />
  {:else if name === 'eye'}
    <path d="M2 12s3-7 10-7 10 7 10 7-3 7-10 7-10-7-10-7Z" />
    <circle cx="12" cy="12" r="3" />
  {:else if name === 'maximize'}
    <path d="M8 3H5a2 2 0 0 0-2 2v3m18 0V5a2 2 0 0 0-2-2h-3m0 18h3a2 2 0 0 0 2-2v-3M3 16v3a2 2 0 0 0 2 2h3" />
  {:else if name === 'minimize'}
    <path d="M8 3v3a2 2 0 0 1-2 2H3m18 0h-3a2 2 0 0 1-2-2V3m0 18v-3a2 2 0 0 1 2-2h3M3 16h3a2 2 0 0 1 2 2v3" />
  {:else if name === 'calculator'}
    <rect width="16" height="20" x="4" y="2" rx="3" />
    <line x1="8" x2="16" y1="6" y2="6" />
    <circle cx="8" cy="11" r="1" fill="currentColor" />
    <circle cx="12" cy="11" r="1" fill="currentColor" />
    <circle cx="16" cy="11" r="1" fill="currentColor" />
    <circle cx="8" cy="15" r="1" fill="currentColor" />
    <circle cx="12" cy="15" r="1" fill="currentColor" />
    <circle cx="16" cy="15" r="1" fill="currentColor" />
  {:else if name === 'box'}
    <path d="M21 16V8a2 2 0 0 0-1-1.73l-7-4a2 2 0 0 0-2 0l-7 4A2 2 0 0 0 3 8v8a2 2 0 0 0 1 1.73l7 4a2 2 0 0 0 2 0l7-4A2 2 0 0 0 21 16z" />
    <polyline points="3.27 6.96 12 12.01 20.73 6.96" />
    <line x1="12" y1="22.08" x2="12" y2="12" />
  {:else if name === 'zoomIn'}
    <circle cx="11" cy="11" r="8" />
    <line x1="21" y1="21" x2="16.65" y2="16.65" />
    <line x1="11" y1="8" x2="11" y2="14" />
    <line x1="8" y1="11" x2="14" y2="11" />
  {:else if name === 'zoomOut'}
    <circle cx="11" cy="11" r="8" />
    <line x1="21" y1="21" x2="16.65" y2="16.65" />
    <line x1="8" y1="11" x2="14" y2="11" />
  {:else if name === 'mic'}
    <rect x="8.5" y="2" width="7" height="13" rx="3.5" fill="currentColor" stroke="none" />
    <path d="M5 10v2a7 7 0 0 0 14 0v-2" />
    <line x1="12" y1="19" x2="12" y2="22" />
    <line x1="8" y1="22" x2="16" y2="22" />
  {:else if name === 'eraser'}
    <path d="m7 21-4.3-4.3c-1-1-1-2.5 0-3.4l9.6-9.6c1-1 2.5-1 3.4 0l5.6 5.6c1 1 1 2.5 0 3.4L13 21" />
    <path d="M22 21H7" />
    <path d="m5 11 9 9" />
  {:else if name === 'palette'}
    <circle cx="13.5" cy="6.5" r=".5" fill="currentColor" />
    <circle cx="17.5" cy="10.5" r=".5" fill="currentColor" />
    <circle cx="8.5" cy="7.5" r=".5" fill="currentColor" />
    <circle cx="6.5" cy="12.5" r=".5" fill="currentColor" />
    <path d="M12 2C6.5 2 2 6.5 2 12s4.5 10 10 10c.926 0 1.648-.746 1.648-1.688 0-.437-.18-.835-.437-1.125-.29-.289-.438-.652-.438-1.125a1.64 1.64 0 0 1 1.668-1.668h1.996c3.051 0 5.563-2.512 5.563-5.563C21.996 6.5 17.5 2 12 2z" />
  {/if}
</svg>

<style>
  .pin-board,
  .pencil-trail,
  .api-wave,
  .api-packet,
  .code-spark {
    opacity: 0;
  }
</style>
