<script lang="ts">
  import { onMount, onDestroy, tick } from 'svelte';
  import { cubicOut } from 'svelte/easing';
  import Icon from './Icon.svelte';
  import FileTypeIcon from './FileTypeIcon.svelte';
  import PixelText from './PixelText.svelte';
  import { welcomeTourOpen, markWelcomeTourDone } from '../stores/config';
  import { flushDeferredOnboarding } from '../stores/dependencies';

  interface TourSlide {
    id: 'chat' | 'code' | 'api' | 'hub';
    title: string;
    description: string;
  }

  const SLIDES: TourSlide[] = [
    {
      id: 'chat',
      title: 'Chat with local models!',
      description:
        'Chat with local models in Smills — running completely on your own hardware, 100% private! You can also choose cloud models whenever you want :)',
    },
    {
      id: 'code',
      title: 'Vibe-Coding locally & offline!',
      description:
        'Code with any local model through Smills Code! An AI agent that can read and edit your files — pretty much like the other AI agents!',
    },
    {
      id: 'api',
      title: 'Run an API server with local models',
      description:
        'Launch a local API server so you can connect directly to your local models from other apps and scripts!',
    },
    {
      id: 'hub',
      title: 'Download a model from Model Hub',
      description:
        'Download models through Model Hub — a clean interface showing all your models, where you can download, delete, or run them anytime.',
    },
  ];

  let step = $state(0);
  let navDir = $state<1 | -1>(1);
  let isClosing = $state(false);
  let widthTransitionReady = $state(false);

  let nextFaceEl = $state<HTMLSpanElement | null>(null);
  let finalFaceEl = $state<HTMLSpanElement | null>(null);
  let nextBtnWidth = $state(96);
  let finalBtnWidth = $state(140);

  let flushTimer: ReturnType<typeof setTimeout> | null = null;

  const isFirst = $derived(step === 0);
  const isLast = $derived(step === SLIDES.length - 1);
  const currentSlide = $derived(SLIDES[step]);
  const activeBtnWidth = $derived(isLast ? finalBtnWidth : nextBtnWidth);

  function measureButtonWidths() {
    if (nextFaceEl) {
      const w = Math.ceil(nextFaceEl.getBoundingClientRect().width);
      if (w > 0) nextBtnWidth = w + 34;
    }
    if (finalFaceEl) {
      const w = Math.ceil(finalFaceEl.getBoundingClientRect().width);
      if (w > 0) finalBtnWidth = w + 40;
    }
  }

  $effect(() => {
    if (!$welcomeTourOpen) {
      widthTransitionReady = false;
      return;
    }
    step = 0;
    navDir = 1;
    isClosing = false;
    widthTransitionReady = false;
    void tick().then(() => {
      measureButtonWidths();
      requestAnimationFrame(() => {
        widthTransitionReady = true;
      });
      document.fonts?.ready.then(measureButtonWidths).catch(() => {});
    });
  });

  onMount(() => {
    measureButtonWidths();
    document.fonts?.ready.then(measureButtonWidths).catch(() => {});
  });

  onDestroy(() => {
    if (flushTimer) clearTimeout(flushTimer);
  });

  function goBack() {
    if (isClosing || step <= 0) return;
    navDir = -1;
    step -= 1;
  }

  function goNext() {
    if (isClosing) return;
    if (step < SLIDES.length - 1) {
      navDir = 1;
      step += 1;
    } else {
      completeTour();
    }
  }

  function completeTour() {
    if (isClosing) return;
    isClosing = true;
    markWelcomeTourDone();
    welcomeTourOpen.set(false);
    flushTimer = setTimeout(() => {
      flushTimer = null;
      flushDeferredOnboarding();
    }, 320);
  }

  function onKeydown(e: KeyboardEvent) {
    if (!$welcomeTourOpen || isClosing) return;
    if (e.key === 'ArrowRight') {
      if (!isLast) {
        e.preventDefault();
        goNext();
      }
    } else if (e.key === 'ArrowLeft') {
      if (!isFirst) {
        e.preventDefault();
        goBack();
      }
    } else if (e.key === 'Enter') {
      e.preventDefault();
      goNext();
    }
  }

  function easeQuintOut(t: number): number {
    return 1 - Math.pow(1 - t, 5);
  }

  function panelBloom(
    _node: HTMLElement,
    { duration = 560, isOut = false }: { duration?: number; isOut?: boolean } = {},
  ) {
    return {
      duration,
      easing: isOut ? cubicOut : easeQuintOut,
      css: (t: number, u: number) => {
        const y = isOut ? u * 10 : u * 16;
        const sc = isOut ? 0.94 + 0.06 * t : 0.93 + 0.07 * t;
        const blur = u * 8;
        return `opacity: ${t}; transform: translate3d(0, ${y.toFixed(2)}px, 0) scale(${sc.toFixed(4)}); filter: blur(${blur.toFixed(2)}px);`;
      },
    };
  }

  function slideGlideIn(
    _node: HTMLElement,
    { duration = 460 }: { duration?: number } = {},
  ) {
    const dir = navDir;
    return {
      duration,
      easing: easeQuintOut,
      css: (t: number, u: number) => {
        const x = u * dir * 24;
        const sc = 0.975 + 0.025 * t;
        const blur = u * 7;
        return `opacity: ${t}; transform: translate3d(${x.toFixed(2)}px, 0, 0) scale(${sc.toFixed(4)}); filter: blur(${blur.toFixed(2)}px);`;
      },
    };
  }

  function slideGlideOut(
    _node: HTMLElement,
    { duration = 340 }: { duration?: number } = {},
  ) {
    const dir = navDir;
    return {
      duration,
      easing: cubicOut,
      css: (t: number, u: number) => {
        const x = -u * dir * 20;
        const sc = 0.975 + 0.025 * t;
        const blur = u * 7;
        return `opacity: ${t}; transform: translate3d(${x.toFixed(2)}px, 0, 0) scale(${sc.toFixed(4)}); filter: blur(${blur.toFixed(2)}px);`;
      },
    };
  }
</script>

<svelte:window onkeydown={onKeydown} />

{#if $welcomeTourOpen}

  <div class="tour-overlay" role="presentation">
    <div
      class="tour-card"
      role="dialog"
      aria-modal="true"
      aria-label="Welcome to Smills"
      in:panelBloom={{ duration: 580, isOut: false }}
      out:panelBloom={{ duration: 360, isOut: true }}
    >

      <div class="tour-visual" aria-hidden="true">
        <div class="tour-preview-stack">
          {#key currentSlide.id}
            <div
              class="tour-preview-pane"
              in:slideGlideIn={{ duration: 460 }}
              out:slideGlideOut={{ duration: 320 }}
            >
              {#if currentSlide.id === 'chat'}

                <div class="pv-chat">
                  <div class="pv-user-row">
                    <div class="pv-user-pill">Hey!</div>
                  </div>
                  <div class="pv-assistant-col">
                    <div class="pv-think-head">
                      <span class="pv-think-bulb">
                        <svg
                          width="12"
                          height="12"
                          viewBox="0 0 24 24"
                          fill="none"
                          stroke="currentColor"
                          stroke-width="1.8"
                          stroke-linecap="round"
                          stroke-linejoin="round"
                        >
                          <path d="M9 18h6" />
                          <path d="M10 21h4" />
                          <path d="M12 3a6.5 6.5 0 0 0-3.7 11.8c.7.5 1.2 1.3 1.2 2.2h5c0-.9.5-1.7 1.2-2.2A6.5 6.5 0 0 0 12 3z" />
                        </svg>
                      </span>
                      <span class="pv-think-label">Thought for 1s</span>
                      <span class="pv-think-chev"><Icon name="chevron" size={11} /></span>
                    </div>
                    <div class="pv-chat-answer">
                      Hey! Great to see you. How can I help you today?
                    </div>
                    <div class="pv-stats-row">
                      <span class="pv-timer-pill">
                        <Icon name="timer" size={11.5} />
                        <span>23.4s</span>
                      </span>
                      <span class="pv-inline-act"><Icon name="copy" size={12} /></span>
                      <span class="pv-inline-act"><Icon name="regenerate" size={12} /></span>
                    </div>
                  </div>
                </div>
              {:else if currentSlide.id === 'code'}

                <div class="pv-code">
                  <div class="pv-code-top">
                    <div class="pv-sidebar-chip">
                      <Icon name="code" size={13} strokeWidth={1.85} />
                      <span>Code</span>
                    </div>
                    <div class="pv-worked">
                      <span>Worked for 4s</span>
                      <Icon name="chevron" size={11} />
                    </div>
                  </div>
                  <div class="pv-work-divider"></div>
                  <div class="pv-code-steps">
                    <div class="pv-step-row">
                      <span class="pv-step-ico"><Icon name="file" size={12} strokeWidth={1.7} /></span>
                      <span class="pv-step-verb">Read</span>
                      <span class="pv-step-ft"><FileTypeIcon fileName="config.ts" /></span>
                      <span class="pv-step-file">config.ts</span>
                      <span class="pv-step-dir">src/lib/stores</span>
                      <span class="pv-step-chev"><Icon name="chevron" size={11} /></span>
                    </div>
                    <div class="pv-step-row">
                      <span class="pv-step-ico"><Icon name="pencil" size={12} strokeWidth={1.7} /></span>
                      <span class="pv-step-verb edited">Edited</span>
                      <span class="pv-step-ft"><FileTypeIcon fileName="App.svelte" /></span>
                      <span class="pv-step-file">App.svelte</span>
                      <span class="pv-delta added">+24</span>
                      <span class="pv-delta removed">-6</span>
                      <span class="pv-step-chev"><Icon name="chevron" size={11} /></span>
                    </div>
                  </div>
                </div>
              {:else if currentSlide.id === 'api'}

                <div class="pv-api">
                  <div class="pv-api-head">
                    <div class="pv-sidebar-chip">
                      <Icon name="zap" size={13} strokeWidth={1.85} />
                      <span>API Server</span>
                    </div>
                    <div class="pv-api-url-pill">
                      <code>http://localhost:1234/v1</code>
                      <Icon name="copy" size={11} />
                    </div>
                  </div>
                  <div class="pv-api-bar">
                    <div class="pv-api-launch">
                      <div class="pv-api-switch">
                        <span class="pv-sw-ind"></span>
                        <span class="pv-sw-opt active">START<span class="pv-sw-dot"></span></span>
                        <span class="pv-sw-opt">STOP</span>
                      </div>
                      <div class="pv-api-state">
                        <span class="pv-api-state-title">Listening</span>
                        <span class="pv-api-state-sub">:1234 · local</span>
                      </div>
                    </div>
                    <div class="pv-api-ep">
                      <span class="pv-api-method">POST</span>
                      <span class="pv-api-path">/v1/chat/completions</span>
                    </div>
                  </div>
                </div>
              {:else}

                <div class="pv-hub">
                  <div class="pv-hub-head">
                    <div class="pv-sidebar-chip">
                      <Icon name="models" size={13} strokeWidth={1.85} />
                      <span>Model Hub</span>
                    </div>
                    <div class="pv-hub-new">
                      <Icon name="plus" size={11.5} strokeWidth={2.3} />
                      <span>New Model</span>
                    </div>
                  </div>
                  <div class="pv-hub-row">
                    <span class="pv-hub-avatar">Q</span>
                    <div class="pv-hub-info">
                      <div class="pv-hub-name">Qwen3-8B-Q4_K_M.gguf</div>
                      <div class="pv-hub-meta">
                        <span>4.92 GB</span>
                        <span class="pv-hub-tag">Q4_K_M</span>
                      </div>
                    </div>
                    <div class="pv-hub-actions">
                      <span class="pv-pixel-run">
                        <PixelText text="RUN" pixel={1.35} gap={1} />
                      </span>
                      <span class="pv-hub-trash"><Icon name="trash" size={13.5} /></span>
                    </div>
                  </div>
                </div>
              {/if}
            </div>
          {/key}
        </div>
        <div class="tour-visual-fade"></div>
      </div>

      <div class="tour-body">
        <div class="tour-copy-stage">
          {#key currentSlide.id}
            <div
              class="tour-copy-pane"
              in:slideGlideIn={{ duration: 480 }}
              out:slideGlideOut={{ duration: 320 }}
            >
              <h2 class="tour-title">{currentSlide.title}</h2>
              <p class="tour-desc">{currentSlide.description}</p>
            </div>
          {/key}
        </div>

        <footer class="tour-footer">
          <button
            type="button"
            class="tour-btn-back"
            class:is-disabled={isFirst}
            disabled={isFirst}
            onclick={goBack}
            aria-label="Previous slide"
          >
            <span class="btn-chev prev">
              <Icon name="chevron" size={13} strokeWidth={2.2} />
            </span>
            <span>Back</span>
          </button>

          <div class="tour-counter" aria-label="Slide {step + 1} of {SLIDES.length}">
            <div class="drum-viewport">
              <div class="drum-reel" style="--step: {step};">
                {#each SLIDES as _, i (i)}
                  <span class="drum-num" class:active={i === step}>{i + 1}</span>
                {/each}
              </div>
              <div class="drum-shade drum-shade-top"></div>
              <div class="drum-shade drum-shade-bottom"></div>
            </div>
            <span class="counter-sep">/</span>
            <span class="counter-total">{SLIDES.length}</span>
          </div>

          <button
            type="button"
            class="tour-btn-next"
            class:is-final={isLast}
            class:width-animated={widthTransitionReady}
            style:width={`${activeBtnWidth}px`}
            onclick={goNext}
            aria-label={isLast ? 'Finish tour' : 'Next slide'}
          >
            <span class="btn-face next-face" class:active={!isLast} bind:this={nextFaceEl}>
              <span>Next</span>
              <span class="btn-chev next">
                <Icon name="chevron" size={13} strokeWidth={2.3} />
              </span>
            </span>
            <span class="btn-face final-face" class:active={isLast} bind:this={finalFaceEl}>
              SMIIIIIILS!
            </span>
          </button>
        </footer>
      </div>
    </div>
  </div>
{/if}

<style>

  .tour-overlay {
    position: fixed;
    inset: 0;
    z-index: 10000;
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 24px;
    background: rgba(0, 0, 0, 0.24);
    pointer-events: auto;
  }

  .tour-card {
    position: relative;
    width: min(440px, 90vw);
    height: 420px;
    border-radius: 34px;
    background: #111111;
    border: none !important;
    outline: none !important;
    box-shadow:
      0 36px 96px rgba(0, 0, 0, 0.92),
      0 12px 32px rgba(0, 0, 0, 0.72);
    overflow: hidden;
    display: flex;
    flex-direction: column;
    user-select: none;
    will-change: transform, opacity, filter;
  }

  .tour-visual {
    position: relative;
    height: 108px;
    flex-shrink: 0;
    background: #080808;
    overflow: hidden;
  }

  .tour-visual-fade {
    position: absolute;
    left: 0;
    right: 0;
    bottom: 0;
    height: 10px;
    background: linear-gradient(to bottom, rgba(17, 17, 17, 0) 0%, #111111 100%);
    pointer-events: none;
    z-index: 3;
  }

  .tour-preview-stack {
    width: 100%;
    height: 100%;
    display: grid;
    grid-template-columns: 1fr;
    grid-template-rows: 1fr;
  }

  .tour-preview-pane {
    grid-area: 1 / 1;
    width: 100%;
    height: 100%;
    padding: 10px 22px 13px;
    display: flex;
    flex-direction: column;
    justify-content: center;
    pointer-events: none;
    will-change: transform, opacity, filter;
  }

  .pv-chat {
    display: flex;
    flex-direction: column;
    gap: 5px;
    width: 100%;
  }

  .pv-user-row {
    display: flex;
    justify-content: flex-end;
  }

  .pv-user-pill {
    padding: 4px 12px;
    border-radius: 16px;
    border-bottom-right-radius: 5px;
    background: rgba(36, 36, 36, 0.78);
    color: #f2f2f2;
    font-size: 11.5px;
    line-height: 1.4;
    box-shadow: 0 3px 12px rgba(0, 0, 0, 0.35);
  }

  .pv-assistant-col {
    display: flex;
    flex-direction: column;
    gap: 3px;
  }

  .pv-think-head {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    color: rgba(255, 255, 255, 0.78);
    font-size: 11px;
    font-weight: 500;
    line-height: 1;
  }

  .pv-think-bulb {
    display: inline-flex;
    align-items: center;
    color: rgba(255, 255, 255, 0.85);
  }

  .pv-think-chev {
    display: inline-flex;
    align-items: center;
    color: rgba(255, 255, 255, 0.65);
  }

  .pv-chat-answer {
    font-size: 12px;
    font-weight: 400;
    color: #f2f2f2;
    line-height: 1.38;
    letter-spacing: -0.01em;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .pv-stats-row {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    margin-top: 1px;
    color: rgba(255, 255, 255, 0.72);
  }

  .pv-timer-pill {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    font-family: var(--font-mono);
    font-size: 11px;
    color: #e2e2e2;
    font-variant-numeric: tabular-nums;
  }

  .pv-inline-act {
    display: inline-flex;
    align-items: center;
    color: rgba(255, 255, 255, 0.68);
  }

  .pv-sidebar-chip {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    height: 24px;
    padding: 0 9px;
    border-radius: 12px;
    background: rgba(255, 255, 255, 0.11);
    color: #f2f2f2;
    font-size: 11.5px;
    font-weight: 600;
    letter-spacing: -0.15px;
  }

  .pv-code {
    display: flex;
    flex-direction: column;
    width: 100%;
  }

  .pv-code-top {
    display: flex;
    align-items: center;
    justify-content: space-between;
  }

  .pv-worked {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    font-size: 11px;
    font-weight: 500;
    color: rgba(255, 255, 255, 0.78);
  }

  .pv-work-divider {
    height: 1px;
    width: 100%;
    background: linear-gradient(
      90deg,
      rgba(255, 255, 255, 0.14) 0%,
      rgba(255, 255, 255, 0.08) 65%,
      transparent 100%
    );
    margin: 6px 0 5px;
  }

  .pv-code-steps {
    display: flex;
    flex-direction: column;
    gap: 3px;
  }

  .pv-step-row {
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: 11.5px;
    line-height: 1.35;
  }

  .pv-step-ico {
    display: inline-flex;
    align-items: center;
    color: rgba(255, 255, 255, 0.8);
    flex-shrink: 0;
  }

  .pv-step-verb {
    color: #a0a0a0;
    font-weight: 500;
  }

  .pv-step-verb.edited {
    color: #94a3b8;
  }

  .pv-step-ft {
    display: inline-flex;
    align-items: center;
    transform: scale(0.88);
    transform-origin: center;
  }

  .pv-step-file {
    color: #ffffff;
    font-family: var(--font-mono);
    font-size: 11px;
  }

  .pv-step-dir {
    color: rgba(255, 255, 255, 0.45);
    font-family: var(--font-mono);
    font-size: 10.5px;
  }

  .pv-delta {
    font-family: var(--font-mono);
    font-size: 10.5px;
    font-weight: 600;
  }

  .pv-delta.added {
    color: #34d399;
    margin-left: 2px;
  }

  .pv-delta.removed {
    color: #ef4444;
  }

  .pv-step-chev {
    margin-left: auto;
    display: inline-flex;
    color: rgba(255, 255, 255, 0.55);
  }

  .pv-api {
    display: flex;
    flex-direction: column;
    gap: 8px;
    width: 100%;
  }

  .pv-api-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
  }

  .pv-api-url-pill {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 3px 9px;
    border-radius: 10px;
    background: rgba(255, 255, 255, 0.05);
    color: rgba(255, 255, 255, 0.8);
    font-family: var(--font-mono);
    font-size: 10.5px;
  }

  .pv-api-bar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    padding: 7px 10px;
    border-radius: 16px;
    background: #141414;
  }

  .pv-api-launch {
    display: flex;
    align-items: center;
    gap: 9px;
    flex-shrink: 0;
  }

  .pv-api-switch {
    position: relative;
    display: grid;
    grid-template-columns: 1fr 1fr;
    width: 110px;
    height: 26px;
    padding: 2px;
    border-radius: 999px;
    background: rgba(255, 255, 255, 0.06);
  }

  .pv-sw-ind {
    position: absolute;
    top: 2px;
    left: 2px;
    width: calc(50% - 2px);
    height: calc(100% - 4px);
    border-radius: 999px;
    background: #ffffff;
    box-shadow: 0 0 10px rgba(255, 255, 255, 0.25);
  }

  .pv-sw-opt {
    position: relative;
    z-index: 1;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 4px;
    font-family: var(--font-mono);
    font-size: 9px;
    font-weight: 800;
    letter-spacing: 0.7px;
    color: rgba(255, 255, 255, 0.45);
  }

  .pv-sw-opt.active {
    color: #000000;
  }

  .pv-sw-dot {
    width: 4.5px;
    height: 4.5px;
    border-radius: 50%;
    background: #000000;
    animation: pv-pulse 1.6s ease-in-out infinite;
  }

  @keyframes pv-pulse {
    0%, 100% { opacity: 0.45; }
    50% { opacity: 1; }
  }

  .pv-api-state {
    display: flex;
    flex-direction: column;
    line-height: 1.15;
  }

  .pv-api-state-title {
    font-size: 11px;
    font-weight: 700;
    color: #f2f2f2;
  }

  .pv-api-state-sub {
    font-family: var(--font-mono);
    font-size: 9.5px;
    color: #6c6c72;
  }

  .pv-api-ep {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    min-width: 0;
  }

  .pv-api-method {
    font-family: var(--font-mono);
    font-size: 8.5px;
    font-weight: 800;
    padding: 2px 7px;
    border-radius: 999px;
    background: #ffffff;
    color: #000000;
    flex-shrink: 0;
  }

  .pv-api-path {
    font-family: var(--font-mono);
    font-size: 10px;
    color: #a0a0a6;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .pv-hub {
    display: flex;
    flex-direction: column;
    gap: 8px;
    width: 100%;
  }

  .pv-hub-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
  }

  .pv-hub-new {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    padding: 4px 10px;
    border-radius: 999px;
    background: #ffffff;
    color: #000000;
    font-size: 10.5px;
    font-weight: 700;
  }

  .pv-hub-row {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 8px 11px;
    border-radius: 16px;
    background: #141414;
  }

  .pv-hub-avatar {
    width: 30px;
    height: 30px;
    min-width: 30px;
    border-radius: 10px;
    background: rgba(255, 255, 255, 0.08);
    color: #ffffff;
    display: flex;
    align-items: center;
    justify-content: center;
    font-family: var(--font-mono);
    font-size: 13px;
    font-weight: 700;
  }

  .pv-hub-info {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .pv-hub-name {
    font-size: 11.5px;
    font-weight: 700;
    color: #f2f2f2;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .pv-hub-meta {
    display: flex;
    align-items: center;
    gap: 6px;
    font-family: var(--font-mono);
    font-size: 9.5px;
    color: #727278;
  }

  .pv-hub-tag {
    padding: 0 6px;
    border-radius: 999px;
    background: rgba(255, 255, 255, 0.07);
    color: #a6a6ac;
    font-size: 9px;
  }

  .pv-hub-actions {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    flex-shrink: 0;
  }

  .pv-pixel-run {
    height: 24px;
    padding: 0 11px;
    border-radius: 999px;
    background: #ffffff;
    color: #000000;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    box-shadow: 0 2px 10px rgba(255, 255, 255, 0.14);
  }

  .pv-hub-trash {
    display: inline-flex;
    align-items: center;
    color: #66666c;
  }

  .tour-body {
    flex: 1;
    min-height: 0;
    padding: 28px 28px 22px;
    display: flex;
    flex-direction: column;
    background: #111111;
  }

  .tour-copy-stage {
    flex: 1;
    min-height: 0;
    display: grid;
    grid-template-columns: 1fr;
    grid-template-rows: 1fr;
    align-items: start;
  }

  .tour-copy-pane {
    grid-area: 1 / 1;
    display: flex;
    flex-direction: column;
    gap: 14px;
    width: 100%;
    will-change: transform, opacity, filter;
  }

  .tour-title {
    margin: 0;
    text-align: center;
    color: #ffffff;
    font-size: 20px;
    font-weight: 800;
    letter-spacing: -0.025em;
    line-height: 1.25;
  }

  .tour-desc {
    margin: 0;
    width: 100%;
    text-align: left;
    color: #8f8f96;
    font-size: 13.5px;
    font-weight: 400;
    line-height: 1.62;
  }

  .tour-footer {
    margin-top: auto;
    padding-top: 16px;
    display: grid;
    grid-template-columns: 1fr auto 1fr;
    align-items: center;
    gap: 12px;
  }

  .tour-btn-back {
    justify-self: start;
    height: 38px;
    padding: 0 17px 0 14px;
    border-radius: 999px;
    border: none !important;
    outline: none !important;
    background: #242426;
    color: #e4e4e7;
    font-family: var(--font-sans);
    font-size: 13px;
    font-weight: 600;
    cursor: pointer;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 5px;
    transition:
      background-color 280ms cubic-bezier(0.22, 1, 0.36, 1),
      color 280ms cubic-bezier(0.22, 1, 0.36, 1),
      transform 180ms cubic-bezier(0.34, 1.45, 0.5, 1);
  }

  .tour-btn-back:hover:not(:disabled) {
    background: #2e2e32;
    color: #ffffff;
  }

  .tour-btn-back:active:not(:disabled) {
    transform: scale(0.96);
  }

  .tour-btn-back.is-disabled,
  .tour-btn-back:disabled {
    background: #171718;
    color: rgba(255, 255, 255, 0.22);
    cursor: not-allowed;
  }

  .btn-chev {
    display: inline-flex;
    align-items: center;
    justify-content: center;
  }

  .btn-chev.prev {
    transform: rotate(90deg);
  }

  .btn-chev.next {
    transform: rotate(-90deg);
  }

  .tour-counter {
    justify-self: center;
    display: inline-flex;
    align-items: center;
    gap: 3px;
    font-variant-numeric: tabular-nums;
    font-family: var(--font-sans);
    line-height: 1;
  }

  .drum-viewport {
    position: relative;
    width: 14px;
    height: 28px;
    overflow: hidden;
    -webkit-mask-image: linear-gradient(
      to bottom,
      transparent 0%,
      rgba(0, 0, 0, 0.28) 18%,
      #000000 36%,
      #000000 64%,
      rgba(0, 0, 0, 0.28) 82%,
      transparent 100%
    );
    mask-image: linear-gradient(
      to bottom,
      transparent 0%,
      rgba(0, 0, 0, 0.28) 18%,
      #000000 36%,
      #000000 64%,
      rgba(0, 0, 0, 0.28) 82%,
      transparent 100%
    );
  }

  .drum-reel {
    display: flex;
    flex-direction: column;
    transform: translate3d(0, calc(-1 * var(--step, 0) * 28px), 0);
    transition: transform 480ms cubic-bezier(0.22, 1, 0.36, 1);
    will-change: transform;
  }

  .drum-num {
    height: 28px;
    display: flex;
    align-items: center;
    justify-content: center;
    font-size: 13px;
    font-weight: 600;
    color: #f2f2f2;
    opacity: 0.32;
    transform: scale(0.84);
    transition:
      opacity 380ms cubic-bezier(0.22, 1, 0.36, 1),
      transform 420ms cubic-bezier(0.22, 1, 0.36, 1);
  }

  .drum-num.active {
    opacity: 1;
    transform: scale(1);
  }

  .drum-shade {
    position: absolute;
    left: 0;
    right: 0;
    height: 9px;
    pointer-events: none;
    z-index: 2;
  }

  .drum-shade-top {
    top: 0;
    background: linear-gradient(to bottom, #111111 0%, rgba(17, 17, 17, 0) 100%);
  }

  .drum-shade-bottom {
    bottom: 0;
    background: linear-gradient(to top, #111111 0%, rgba(17, 17, 17, 0) 100%);
  }

  .counter-sep,
  .counter-total {
    font-size: 13px;
    font-weight: 500;
    color: #66666d;
  }

  .tour-btn-next {
    justify-self: end;
    position: relative;
    height: 38px;
    padding: 0;
    border-radius: 999px;
    border: none !important;
    outline: none !important;
    background: #ffffff;
    color: #000000;
    font-family: var(--font-sans);
    font-size: 13px;
    font-weight: 700;
    cursor: pointer;
    display: inline-grid;
    grid-template-columns: 1fr;
    grid-template-rows: 1fr;
    place-items: center;
    overflow: hidden;
    box-shadow: 0 4px 18px rgba(255, 255, 255, 0.14);
    transition:
      background-color 200ms ease,
      box-shadow 340ms cubic-bezier(0.22, 1, 0.36, 1),
      transform 180ms cubic-bezier(0.34, 1.45, 0.5, 1);
    will-change: width, transform;
  }

  .tour-btn-next.width-animated {
    transition:
      width 460ms cubic-bezier(0.22, 1, 0.36, 1),
      background-color 200ms ease,
      box-shadow 340ms cubic-bezier(0.22, 1, 0.36, 1),
      transform 180ms cubic-bezier(0.34, 1.45, 0.5, 1);
  }

  .tour-btn-next:hover {
    background: #f5f5f5;
    transform: translateY(-1px);
    box-shadow: 0 6px 24px rgba(255, 255, 255, 0.24);
  }

  .tour-btn-next:active {
    transform: scale(0.96);
  }

  .tour-btn-next.is-final {
    box-shadow: 0 6px 26px rgba(255, 255, 255, 0.26);
  }

  .tour-btn-next.is-final:hover {
    box-shadow: 0 8px 32px rgba(255, 255, 255, 0.36);
  }

  .btn-face {
    grid-area: 1 / 1;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 4px;
    width: max-content;
    white-space: nowrap;
    pointer-events: none;
    opacity: 0;
    filter: blur(5px);
    transform: translateY(4px) scale(0.9);
    transition:
      opacity 320ms cubic-bezier(0.22, 1, 0.36, 1),
      transform 420ms cubic-bezier(0.22, 1, 0.36, 1),
      filter 320ms cubic-bezier(0.22, 1, 0.36, 1),
      letter-spacing 440ms cubic-bezier(0.22, 1, 0.36, 1);
    will-change: opacity, transform, filter;
  }

  .btn-face.active {
    opacity: 1;
    filter: blur(0px);
    transform: translateY(0) scale(1);
  }

  .btn-face.next-face:not(.active) {
    transform: translateY(-4px) scale(0.9);
  }

  .btn-face.final-face {
    font-weight: 800;
    letter-spacing: 0.08em;
  }

  .btn-face.final-face.active {
    letter-spacing: 0.03em;
  }
</style>
