<script lang="ts">
  import SmillsLogo from './SmillsLogo.svelte';
  import SplashSpaceAscii from './SplashSpaceAscii.svelte';
  import { onMount, onDestroy, tick } from 'svelte';
  import {
    splashComplete,
    splashAppMount,
    splashZooming,
    splashWallpaperReady,
    splashUiReady,
    markSplashDone,
    currentView,
    cinematicPlayed,
  } from '../stores/config';
  import { hasBootDeepLink } from '../stores/deepLink';
  import { initialized } from '../stores/engine';

  const firstRun = (() => {
    try {
      return !localStorage.getItem('smills_splash_done');
    } catch {
      return true;
    }
  })();

  let stage = $state<'png' | 'text' | 'done'>('png');
  let pngOut = $state(false);
  let portalZooming = $state(false);
  let initDone = false;
  let shortFinished = false;
  let isFirstRunPortal = false;
  let shortRaf: number | null = null;

  let wsEl = $state<HTMLDivElement>();
  let vw = $state(typeof window !== 'undefined' ? window.innerWidth : 1280);
  let vh = $state(typeof window !== 'undefined' ? window.innerHeight : 800);

  let portalLayerEl = $state<SVGGElement>();
  let maskGroupEl = $state<SVGGElement>();
  let rimGroupEl = $state<SVGGElement>();
  let rimTextEl = $state<SVGTextElement>();
  let fillGroupEl = $state<SVGGElement>();
  let fillTextEl = $state<SVGTextElement>();
  let waveGradEl = $state<SVGLinearGradientElement>();

  let faceDone = $state(false);
  let faceOut = $state(false);
  let bgIn = $state(false);
  let wordIn = $state(false);
  let welcomeShift = $state(false);
  let welcomeUp = $state(false);
  let panelIn = $state(false);
  let textIn = $state(false);
  let runIn = $state(false);

  let portalLaunching = $state(false);
  let panelScrambleOut = $state(false);
  let btnCapsuleGone = $state(false);
  let flyWordActive = $state(false);
  let flyWordEl = $state<HTMLSpanElement>();
  let runBtnEl = $state<HTMLButtonElement>();
  let runLabelEl = $state<HTMLSpanElement>();

  let destroyed = false;
  let skipped = false;
  let activeAnims: Animation[] = [];
  let timers: ReturnType<typeof setTimeout>[] = [];

  const INTRO_PARAGRAPHS = [
    'Hey! Well, what can we say, this is Smills!',
    'Here you can chat with models, local or cloud. Basically, a place where using AI is actually comfortable! With a smooth UI, simple, and so on.',
    'Well, we were too lazy to write anything smart here — go and see for yourself what we put together!',
  ] as const;

  const PARAGRAPH_TOKENS = (() => {
    let globalIdx = 0;
    return INTRO_PARAGRAPHS.map((p) => {
      return p.split(' ').map((word) => {
        const idx = globalIdx;
        globalIdx += word.length + 1;
        return { text: word, idx };
      });
    });
  })();

  const TOTAL_PANEL_CHARS = PARAGRAPH_TOKENS.reduce(
    (acc, words) => acc + words.reduce((wAcc, w) => wAcc + w.text.length + 1, 0),
    0
  );

  function at(ms: number, fn: () => void) {
    timers.push(setTimeout(fn, ms));
  }

  function clearTimers() {
    timers.forEach(clearTimeout);
    timers = [];
  }

  function cancelAnims() {
    activeAnims.forEach((a) => {
      try {
        a.cancel();
      } catch {}
    });
    activeAnims = [];
  }

  function easeOutCubic(t: number): number {
    return 1 - Math.pow(1 - t, 3);
  }

  function easeBellPeak50(t: number, power = 4): number {
    if (t <= 0) return 0;
    if (t >= 1) return 1;
    const half = Math.pow(2, power - 1);
    return t < 0.5 ? half * Math.pow(t, power) : 1 - half * Math.pow(1 - t, power);
  }

  function startFirstRunIntro() {
    at(1680, () => {
      if (destroyed || skipped) return;
      faceOut = true;
    });

    at(2120, () => {
      if (destroyed || skipped) return;
      faceDone = true;
      bgIn = true;
    });

    at(2360, () => {
      if (destroyed || skipped) return;
      wordIn = true;
    });

    at(2920, () => {
      if (destroyed || skipped) return;
      welcomeShift = true;
    });

    at(3640, () => {
      if (destroyed || skipped) return;
      welcomeUp = true;
    });

    at(4220, () => {
      if (destroyed || skipped) return;
      panelIn = true;
    });

    at(4520, () => {
      if (destroyed || skipped) return;
      textIn = true;
    });

    at(5450, () => {
      if (destroyed || skipped) return;
      runIn = true;
    });
  }

  function finishShortSplash() {
    if (shortFinished) return;
    shortFinished = true;
    if (shortRaf !== null) {
      cancelAnimationFrame(shortRaf);
      shortRaf = null;
    }
    clearTimers();
    cancelAnims();
    portalZooming = false;
    stage = 'done';
    if (isFirstRunPortal) {
      markSplashDone();
    }
    if (!hasBootDeepLink()) {
      currentView.set('chat');
    }
    cinematicPlayed.set(isFirstRunPortal);
    splashWallpaperReady.set(true);
    splashUiReady.set(true);
    splashComplete.set(true);
    splashAppMount.set(false);
    splashZooming.set(false);
  }

  async function startShortPortalStage(opts: { fromFirstRun?: boolean } = {}) {
    if (destroyed || shortFinished) return;
    const fromFirstRun = Boolean(opts.fromFirstRun);
    isFirstRunPortal = fromFirstRun;
    if (fromFirstRun) {
      initDone = true;
    }
    stage = 'text';
    splashWallpaperReady.set(false);
    splashUiReady.set(false);
    splashAppMount.set(true);
    await tick();
    if (destroyed || shortFinished) return;

    if (typeof document !== 'undefined' && document.fonts) {
      await Promise.race([
        document.fonts.load('700 260px "Inter"'),
        new Promise<void>((r) => setTimeout(r, 80)),
      ]);
    }
    if (destroyed || shortFinished) return;

    const BASE_SCALE = 0.2;

    const TEXT_IN_DUR = fromFirstRun ? 0 : 440;
    const WAVE_START = fromFirstRun ? 40 : 150;
    const WAVE_DUR = fromFirstRun ? 920 : 1180;
    const WAVE_GAP = 160;
    const DIP_DUR = 290;
    const ZOOM_DUR = 640;

    const S_DIP_MIN = 0.76;
    const S_DIP_END = 0.785;
    const G_SCALE_DIP_END = BASE_SCALE * S_DIP_END;

    type Phase = 'wave' | 'dip' | 'zoom';
    let phase: Phase = 'wave';
    const startTime = performance.now();
    let phaseStart = startTime;
    let waveCycleStart = startTime + WAVE_START;
    let maskAttached = false;
    let wallpaperTriggered = false;
    let handedOff = false;

    let pivotX = 52;
    let pivotY = 26;
    let targetSvgScale = 75;

    const clamp01 = (v: number) => (v < 0 ? 0 : v > 1 ? 1 : v);
    const easeInOutCubic = (t: number) =>
      t < 0.5 ? 4 * t * t * t : 1 - Math.pow(-2 * t + 2, 3) / 2;

    const measurePivot = () => {
      let safeStemW = 34;
      let safeStemH = 100;

      if (fillTextEl) {
        try {
          const box = fillTextEl.getExtentOfChar(2);
          if (box && box.width > 0 && box.height > 0) {
            pivotX = box.x + box.width * 0.5;
            pivotY = box.y + box.height * 0.57;
            safeStemW = Math.max(24, Math.min(box.width * 0.46, 36));
            safeStemH = Math.max(75, Math.min(box.height * 0.34, 105));
          }
        } catch {}
      }

      targetSvgScale = Math.max(
        (vw * 1.45) / safeStemW,
        (vh * 1.45) / safeStemH,
        62,
      );
    };

    const applyTransform = (
      el: SVGGElement | undefined,
      x: number,
      y: number,
      gScale: number,
      px = 0,
      py = 0,
    ) => {
      if (!el) return;
      if (px === 0 && py === 0) {
        el.setAttribute(
          'transform',
          `translate(${x.toFixed(2)}, ${y.toFixed(2)}) scale(${gScale.toFixed(5)})`,
        );
      } else {
        el.setAttribute(
          'transform',
          `translate(${x.toFixed(2)}, ${y.toFixed(2)}) scale(${gScale.toFixed(5)}) translate(${(-px).toFixed(2)}, ${(-py).toFixed(2)})`,
        );
      }
    };

    const step = (now: number) => {
      if (destroyed || shortFinished) return;
      const cx = vw * 0.5;
      const cy = vh * 0.5;

      if (phase === 'wave') {
        const elapsed = now - startTime;

        if (fromFirstRun) {
          applyTransform(fillGroupEl, cx, cy, BASE_SCALE);
          if (fillGroupEl) {
            fillGroupEl.setAttribute('opacity', '1');
            fillGroupEl.style.filter = '';
          }
          if (!handedOff) {
            handedOff = true;
            requestAnimationFrame(() => {
              flyWordActive = false;
            });
          }
        } else {
          const inT = clamp01(elapsed / TEXT_IN_DUR);
          const inEase = easeOutCubic(inT);
          const yOff = 8 * (1 - inEase);
          const gScaleIn = BASE_SCALE * (0.96 + 0.04 * inEase);
          const blurPx = 6 * (1 - inEase);

          applyTransform(fillGroupEl, cx, cy + yOff, gScaleIn);
          if (fillGroupEl) {
            fillGroupEl.setAttribute('opacity', inEase.toFixed(4));
            fillGroupEl.style.filter = blurPx > 0.08 ? `blur(${blurPx.toFixed(2)}px)` : '';
          }
        }

        const waveElapsed = now - waveCycleStart;
        if (waveElapsed < 0) {
          fillTextEl?.setAttribute('fill', '#ffffff');
        } else {
          const wt = waveElapsed / WAVE_DUR;
          if (wt < 1) {
            const waveCenter = -825 + 1650 * wt;
            if (waveGradEl) {
              waveGradEl.setAttribute('x1', (waveCenter - 550).toFixed(1));
              waveGradEl.setAttribute('x2', (waveCenter + 550).toFixed(1));
            }
            fillTextEl?.setAttribute('fill', 'url(#smills-short-wave-grad)');
          } else {
            fillTextEl?.setAttribute('fill', '#ffffff');
            if (initDone && elapsed >= TEXT_IN_DUR) {
              phase = 'dip';
              phaseStart = now;
              if (fillGroupEl) {
                fillGroupEl.setAttribute('opacity', '1');
                fillGroupEl.style.filter = '';
              }
            } else if (waveElapsed >= WAVE_DUR + WAVE_GAP) {
              waveCycleStart = now;
            }
          }
        }
      } else if (phase === 'dip') {
        const dt = clamp01((now - phaseStart) / DIP_DUR);
        let visScale: number;
        if (dt < 0.78) {
          const k = easeInOutCubic(dt / 0.78);
          visScale = 1 - (1 - S_DIP_MIN) * k;
        } else {
          const k = (dt - 0.78) / 0.22;
          visScale = S_DIP_MIN + (S_DIP_END - S_DIP_MIN) * (k * k);
        }
        applyTransform(fillGroupEl, cx, cy, BASE_SCALE * visScale);

        if (dt >= 1) {
          measurePivot();
          phase = 'zoom';
          phaseStart = now;
          portalZooming = true;
          splashZooming.set(true);
        }
      } else if (phase === 'zoom') {
        const u = clamp01((now - phaseStart) / ZOOM_DUR);

        const expP = 0.12 * u + 0.88 * Math.pow(u, 1.52);
        const gScale = G_SCALE_DIP_END * Math.pow(targetSvgScale / G_SCALE_DIP_END, expP);

        const blend = easeInOutCubic(clamp01(u / 0.52));
        const anchorX = cx + G_SCALE_DIP_END * pivotX * (1 - blend);
        const anchorY = cy + G_SCALE_DIP_END * pivotY * (1 - blend);

        applyTransform(maskGroupEl, anchorX, anchorY, gScale, pivotX, pivotY);
        applyTransform(rimGroupEl, anchorX, anchorY, gScale, pivotX, pivotY);
        applyTransform(fillGroupEl, anchorX, anchorY, gScale, pivotX, pivotY);

        if (u >= 0.06 && !maskAttached) {
          maskAttached = true;
          portalLayerEl?.setAttribute('mask', 'url(#smills-short-portal-mask)');
        }

        if (u >= 0.28 && !wallpaperTriggered) {
          wallpaperTriggered = true;
          splashWallpaperReady.set(true);
        }

        let fillOp = 1;
        if (u > 0.07) {
          fillOp = 1 - easeOutCubic(clamp01((u - 0.07) / 0.22));
        }
        if (fillTextEl) {
          fillTextEl.setAttribute('fill', '#ffffff');
          fillTextEl.setAttribute('fill-opacity', fillOp.toFixed(4));
        }

        let rimOp = 0;
        if (u >= 0.05) {
          rimOp = easeOutCubic(clamp01((u - 0.05) / 0.16));
        }
        rimTextEl?.setAttribute('opacity', rimOp.toFixed(4));

        if (u >= 1) {
          finishShortSplash();
          return;
        }
      }

      shortRaf = requestAnimationFrame(step);
    };

    step(startTime);
  }

  onMount(() => {
    const syncViewport = () => {
      if (wsEl) {
        const rect = wsEl.getBoundingClientRect();
        if (rect.width > 0 && rect.height > 0) {
          vw = Math.max(1, Math.round(rect.width));
          vh = Math.max(1, Math.round(rect.height));
          return;
        }
      }
      if (typeof window !== 'undefined') {
        vw = Math.max(1, window.innerWidth);
        vh = Math.max(1, window.innerHeight);
      }
    };

    syncViewport();
    const ro = typeof ResizeObserver !== 'undefined' ? new ResizeObserver(syncViewport) : null;
    if (ro && wsEl) ro.observe(wsEl);
    window.addEventListener('resize', syncViewport);

    if (!firstRun) {
      markSplashDone();

      at(1000, () => (pngOut = true));
      at(1460, () => {
        void startShortPortalStage();
      });

      const unsub = initialized.subscribe((done) => {
        if (done) initDone = true;
      });

      at(3800, () => {
        initDone = true;
      });

      at(7200, () => {
        finishShortSplash();
      });

      return () => {
        destroyed = true;
        unsub();
        ro?.disconnect();
        window.removeEventListener('resize', syncViewport);
        if (shortRaf !== null) {
          cancelAnimationFrame(shortRaf);
          shortRaf = null;
        }
        clearTimers();
      };
    }

    startFirstRunIntro();

    return () => {
      destroyed = true;
      ro?.disconnect();
      window.removeEventListener('resize', syncViewport);
      if (shortRaf !== null) {
        cancelAnimationFrame(shortRaf);
        shortRaf = null;
      }
      clearTimers();
      cancelAnims();
    };
  });

  onDestroy(() => {
    destroyed = true;
    if (shortRaf !== null) {
      cancelAnimationFrame(shortRaf);
      shortRaf = null;
    }
    clearTimers();
    cancelAnims();
  });

  async function onRun() {
    if (portalLaunching || !runBtnEl || !runLabelEl) return;

    const labelRect = runLabelEl.getBoundingClientRect();
    const startCx = labelRect.left + labelRect.width * 0.5;
    const startCy = labelRect.top + labelRect.height * 0.5;
    const endCx = vw * 0.5;
    const endCy = vh * 0.5;
    const startScale = 13.5 / 52;

    portalLaunching = true;
    panelScrambleOut = true;
    btnCapsuleGone = true;
    flyWordActive = true;

    await tick();
    if (destroyed || !flyWordEl) return;

    const FLIGHT_DUR = 740;
    const STEPS = 44;
    const frames: Keyframe[] = [];
    for (let i = 0; i <= STEPS; i++) {
      const t = i / STEPS;
      const p = easeBellPeak50(t, 4);
      const bell = Math.sin(Math.PI * p);
      const x = startCx + (endCx - startCx) * p - 18 * bell;
      const y = startCy + (endCy - startCy) * p - 24 * bell;
      const sc = startScale + (1 - startScale) * p;
      const blur = 1.8 * bell;
      frames.push({
        offset: t,
        opacity: 1,
        transform: `translate3d(${x.toFixed(2)}px, ${y.toFixed(2)}px, 0) translate(-50%, -50%) scale(${sc.toFixed(4)})`,
        filter: `blur(${blur.toFixed(2)}px)`,
      });
    }

    const anim = flyWordEl.animate(frames, {
      duration: FLIGHT_DUR,
      easing: 'linear',
      fill: 'forwards',
    });
    activeAnims.push(anim);

    at(FLIGHT_DUR, () => {
      if (destroyed) return;
      void startShortPortalStage({ fromFirstRun: true });
    });
  }

  function onKeydown(e: KeyboardEvent) {
    if (!firstRun || e.key !== 'Escape' || portalLaunching || runIn) return;
    skipped = true;
    clearTimers();
    cancelAnims();
    faceOut = true;
    faceDone = true;
    bgIn = true;
    wordIn = true;
    welcomeShift = true;
    welcomeUp = true;
    panelIn = true;
    textIn = true;
    runIn = true;
  }
</script>

<svelte:window onkeydown={onKeydown} />

{#if stage !== 'done'}
  {#if !firstRun || stage === 'text'}
    <div
      class="ws"
      class:portal-stage={stage === 'text'}
      class:portal-zooming={portalZooming}
      bind:this={wsEl}
    >
      {#if stage === 'png'}
        <div class="ws-logo" class:out={pngOut}>
          <SmillsLogo size={112} />
        </div>
      {:else if stage === 'text'}
        <svg
          class="portal-svg"
          viewBox="0 0 {vw} {vh}"
          preserveAspectRatio="none"
          aria-hidden="true"
        >
          <defs>
            <linearGradient
              id="smills-short-wave-grad"
              bind:this={waveGradEl}
              gradientUnits="userSpaceOnUse"
              x1="-1375"
              y1="0"
              x2="-275"
              y2="0"
            >
              <stop offset="0%" stop-color="#ffffff" />
              <stop offset="32%" stop-color="#ffffff" />
              <stop offset="50%" stop-color="#6a6a6a" />
              <stop offset="68%" stop-color="#ffffff" />
              <stop offset="100%" stop-color="#ffffff" />
            </linearGradient>

            <mask
              id="smills-short-portal-mask"
              maskUnits="userSpaceOnUse"
              x="0"
              y="0"
              width={vw}
              height={vh}
            >
              <rect x="0" y="0" width={vw} height={vh} fill="white" />
              <g bind:this={maskGroupEl}>
                <text
                  class="portal-text"
                  x="0"
                  y="0"
                  text-anchor="middle"
                  dominant-baseline="central"
                  fill="black"
                >Smills</text>
              </g>
            </mask>
          </defs>

          <g bind:this={portalLayerEl}>
            <rect
              x="0"
              y="0"
              width={vw}
              height={vh}
              fill="#000000"
            />
            <g bind:this={rimGroupEl}>
              <text
                bind:this={rimTextEl}
                class="portal-text"
                x="0"
                y="0"
                text-anchor="middle"
                dominant-baseline="central"
                fill="#ffffff"
                stroke="#ffffff"
                stroke-width="14"
                stroke-linejoin="round"
                opacity="0"
              >Smills</text>
            </g>
          </g>

          <g bind:this={fillGroupEl} opacity="0">
            <text
              bind:this={fillTextEl}
              class="portal-text"
              x="0"
              y="0"
              text-anchor="middle"
              dominant-baseline="central"
              fill="#ffffff"
              fill-opacity="1"
            >Smills</text>
          </g>
        </svg>
      {/if}

      {#if flyWordActive}
        <span class="fly-portal-word" bind:this={flyWordEl} aria-hidden="true">Smills</span>
      {/if}
    </div>
  {:else}
    <div class="ws" class:launching={portalLaunching} bind:this={wsEl}>
      <SplashSpaceAscii visible={bgIn} exiting={portalLaunching} />

      {#if !faceDone}
        <div class="face-stage" class:out={faceOut} aria-hidden="true">
          <svg
            class="face-svg"
            viewBox="0 0 39 39"
            fill="none"
            width="120"
            height="120"
          >
            <defs>
              <mask id="smills-smile-reveal-mask" maskUnits="userSpaceOnUse" x="0" y="0" width="39" height="39">
                <path
                  class="face-smile-stroke"
                  d="M3.5 8.5 L4.5 19.5 L7.5 24.5 L12.5 28.5 L19.5 31 L27.5 31 L32.5 29 L35.5 26"
                  fill="none"
                  stroke="#ffffff"
                  stroke-width="10"
                  stroke-linecap="round"
                  stroke-linejoin="round"
                  pathLength="100"
                />
              </mask>
            </defs>
            <path
              class="face-left-eye"
              fill="#FFFFFF"
              d="M14 4H17V5H18V6H19V9H18V10H17V11H14V10H13V9H12V6H13V5H14Z"
            />
            <path
              class="face-right-eye"
              fill="#FFFFFF"
              d="M28 13H32V14H34V15H35V16H36V17H37V19H36V20H34V18H33V17H31V16H29V17H28V16H27V14H28Z"
            />
            <path
              class="face-smile"
              mask="url(#smills-smile-reveal-mask)"
              fill="#FFFFFF"
              d="M3 8H5V9H6V11H5V15H6V20H7V22H8V23H9V24H10V25H11V26H12V27H14V28H16V29H19V30H28V29H30V28H32V27H33V26H36V28H35V29H34V30H33V31H30V32H28V33H17V32H14V31H12V30H10V29H9V28H8V27H7V26H6V25H5V22H4V20H3V16H2V10H3Z"
            />
          </svg>
        </div>
      {/if}

      <div
        class="word"
        class:in={wordIn}
        class:shift={welcomeShift}
        class:up={welcomeUp}
        class:out={portalLaunching}
      >
        <div class="word-anim">
          <span class="word-welcome" class:in={welcomeShift}>Welcome to</span>
          <span class="word-smills">Smills</span>
        </div>
      </div>

      <div class="panel-wrap" class:in={panelIn} class:out={portalLaunching}>
        <div class="panel-pill">
          {#if textIn}
            <div class="panel-copy" class:is-out={panelScrambleOut}>
              {#each PARAGRAPH_TOKENS as words, pIdx (pIdx)}
                <p class="panel-p">
                  {#each words as word, wIdx (wIdx)}
                    <span
                      class="scramble-word"
                      style="--in-delay: {Math.round((word.idx / Math.max(1, TOTAL_PANEL_CHARS)) * 700)}ms; --out-delay: {Math.round((word.idx / Math.max(1, TOTAL_PANEL_CHARS)) * 220)}ms;"
                    >{word.text}</span>{#if wIdx < words.length - 1}{' '}{/if}
                  {/each}
                </p>
              {/each}
            </div>
          {/if}
        </div>

        <button
          class="smills-cta-btn"
          class:in={runIn}
          class:capsule-gone={btnCapsuleGone}
          bind:this={runBtnEl}
          onclick={onRun}
          aria-label="Enter Smills"
        >
          <span class="smills-cta-label" bind:this={runLabelEl}>Smills</span>
        </button>
      </div>

      {#if flyWordActive}
        <span class="fly-portal-word" bind:this={flyWordEl} aria-hidden="true">Smills</span>
      {/if}
    </div>
  {/if}
{/if}

<style>
  .ws {
    position: fixed;
    inset: 0;
    background: #000;
    z-index: 10000;
    overflow: hidden;
    border-radius: var(--win-radius, 14px);
    clip-path: inset(0 round var(--win-radius, 14px));
    -webkit-clip-path: inset(0 round var(--win-radius, 14px));
    box-shadow: none;
    border: none;
    transition: opacity 560ms cubic-bezier(0.22, 1, 0.36, 1);
  }

  .ws.portal-stage {
    background: transparent;
  }

  .ws.portal-zooming {
    pointer-events: none;
  }

  .ws-logo {
    position: absolute;
    left: 50%;
    top: 50%;
    margin: -56px 0 0 -56px;
    width: 112px;
    height: 112px;
    object-fit: contain;
    image-rendering: pixelated;
    animation: logo-in 520ms cubic-bezier(0.22, 1, 0.36, 1) both;
  }

  .ws-logo.out {
    animation: logo-out 450ms cubic-bezier(0.4, 0, 1, 1) both;
  }

  @keyframes logo-in {
    from { opacity: 0; transform: scale(0.88); filter: blur(8px); }
    to { opacity: 1; transform: scale(1); filter: blur(0); }
  }

  @keyframes logo-out {
    from { opacity: 1; transform: scale(1); filter: blur(0); }
    to { opacity: 0; transform: scale(0.96); filter: blur(6px); }
  }

  .face-stage {
    position: absolute;
    inset: 0;
    display: grid;
    place-items: center;
    pointer-events: none;
    z-index: 6;
    transition:
      opacity 440ms cubic-bezier(0.4, 0, 0.2, 1),
      transform 440ms cubic-bezier(0.4, 0, 0.2, 1),
      filter 440ms cubic-bezier(0.4, 0, 0.2, 1);
  }

  .face-stage.out {
    opacity: 0;
    transform: scale(0.94);
    filter: blur(14px);
  }

  .face-svg {
    width: 120px;
    height: 120px;
    image-rendering: pixelated;
    overflow: visible;
  }

  .face-left-eye {
    transform-box: fill-box;
    transform-origin: center;
    animation: face-eye-left 420ms cubic-bezier(0.22, 1, 0.36, 1) 0ms both;
  }

  .face-right-eye {
    transform-box: fill-box;
    transform-origin: center;
    animation: face-eye-right 380ms cubic-bezier(0.22, 1, 0.36, 1) 240ms both;
  }

  .face-smile-stroke {
    stroke-dasharray: 100;
    stroke-dashoffset: 100;
    animation: face-smile-draw 660ms cubic-bezier(0.42, 0, 0.2, 1) 480ms forwards;
  }

  @keyframes face-eye-left {
    0% {
      opacity: 0;
      transform: scale(0.68);
      filter: blur(8px);
    }
    100% {
      opacity: 1;
      transform: scale(1);
      filter: blur(0px);
    }
  }

  @keyframes face-eye-right {
    0% {
      opacity: 0;
      transform: translateY(-3px);
      filter: blur(7px);
    }
    100% {
      opacity: 1;
      transform: translateY(0);
      filter: blur(0px);
    }
  }

  @keyframes face-smile-draw {
    0% {
      stroke-dashoffset: 100;
    }
    100% {
      stroke-dashoffset: 0;
    }
  }

  .word {
    position: absolute;
    left: 50%;
    top: 50%;
    transform: translate3d(-50%, -50%, 0);
    white-space: nowrap;
    opacity: 0;
    visibility: hidden;
    pointer-events: none;
    z-index: 5;
    transition:
      transform 980ms cubic-bezier(0.35, 0, 0.18, 1),
      opacity 480ms cubic-bezier(0.4, 0, 0.2, 1),
      filter 480ms cubic-bezier(0.4, 0, 0.2, 1),
      visibility 0s linear 480ms;
  }

  .word.in {
    opacity: 1;
    visibility: visible;
    pointer-events: auto;
    transition:
      transform 980ms cubic-bezier(0.35, 0, 0.18, 1),
      opacity 10ms ease,
      filter 480ms cubic-bezier(0.4, 0, 0.2, 1),
      visibility 0s;
  }

  .word-anim {
    position: relative;
    display: inline-flex;
    align-items: baseline;
    gap: 14px;
  }

  .word.in .word-smills {
    animation: word-smills-in 720ms cubic-bezier(0.22, 1, 0.36, 1) both;
  }

  @keyframes word-smills-in {
    0% {
      opacity: 0;
      transform: scale(0.88);
      filter: blur(14px);
      letter-spacing: 8px;
    }
    100% {
      opacity: 1;
      transform: scale(1);
      filter: blur(0px);
      letter-spacing: -2px;
    }
  }

  .word.shift {
    transform: translate3d(-50%, -50%, 0);
  }

  .word.up {
    transform: translate3d(-50%, calc(-50% - 25vh), 0);
  }

  .word.out {
    opacity: 0;
    filter: blur(10px);
    visibility: hidden;
    pointer-events: none;
    transition:
      opacity 440ms cubic-bezier(0.4, 0, 0.2, 1),
      filter 440ms cubic-bezier(0.4, 0, 0.2, 1),
      transform 980ms cubic-bezier(0.35, 0, 0.18, 1),
      visibility 0s linear 440ms;
  }

  .word-smills {
    font-family: 'Inter', system-ui, sans-serif;
    font-size: 64px;
    font-weight: 800;
    letter-spacing: -2px;
    color: #fff;
    text-shadow: 0 0 34px rgba(255, 255, 255, 0.22);
    display: inline-block;
    line-height: 1;
  }

  .word-welcome {
    font-family: 'Inter', system-ui, sans-serif;
    font-size: 22px;
    font-weight: 500;
    letter-spacing: -0.3px;
    color: #8a8a8a;
    opacity: 0;
    white-space: nowrap;
    filter: blur(8px);
    transform: translateX(-14px);
    max-width: 0;
    overflow: hidden;
    transition:
      opacity 680ms cubic-bezier(0.22, 1, 0.36, 1),
      filter 680ms cubic-bezier(0.22, 1, 0.36, 1),
      transform 720ms cubic-bezier(0.22, 1, 0.36, 1),
      max-width 720ms cubic-bezier(0.22, 1, 0.36, 1);
  }

  .word-welcome.in {
    opacity: 1;
    filter: blur(0px);
    transform: translateX(0);
    max-width: 160px;
  }

  .panel-wrap {
    position: absolute;
    left: 50%;
    top: 54%;
    transform: translate(-50%, -44%) scale(0.95);
    opacity: 0;
    filter: blur(14px);
    pointer-events: none;
    z-index: 6;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 22px;
    transition:
      transform 720ms cubic-bezier(0.16, 1, 0.3, 1),
      opacity 640ms cubic-bezier(0.16, 1, 0.3, 1),
      filter 680ms cubic-bezier(0.16, 1, 0.3, 1);
  }

  .panel-wrap.in {
    transform: translate(-50%, -50%) scale(1);
    opacity: 1;
    filter: blur(0px);
    pointer-events: auto;
  }

  .panel-wrap.out {
    pointer-events: none;
  }

  .panel-wrap.out .panel-pill {
    opacity: 0;
    transform: scale(0.95);
    filter: blur(12px);
    transition:
      opacity 420ms cubic-bezier(0.4, 0, 0.2, 1),
      transform 420ms cubic-bezier(0.4, 0, 0.2, 1),
      filter 420ms cubic-bezier(0.4, 0, 0.2, 1);
  }

  .panel-pill {
    width: min(510px, 88vw);
    min-height: 158px;
    padding: 20px 24px;
    border-radius: 24px;
    border: none;
    background: rgba(14, 14, 14, 0.72);
    backdrop-filter: blur(18px);
    -webkit-backdrop-filter: blur(18px);
    box-shadow: 0 22px 64px rgba(0, 0, 0, 0.48);
    display: flex;
    flex-direction: column;
    justify-content: center;
  }

  .panel-copy {
    display: flex;
    flex-direction: column;
    gap: 12px;
    font-family: var(--font-sans);
    font-size: 14px;
    line-height: 1.58;
    color: #ebebeb;
    user-select: none;
  }

  .panel-p {
    margin: 0;
  }

  .scramble-word {
    display: inline-block;
    white-space: nowrap;
    will-change: opacity, filter, transform;
    animation: sp-letter-in 380ms cubic-bezier(0.22, 1, 0.36, 1) var(--in-delay) both;
  }

  .panel-copy.is-out .scramble-word {
    animation: sp-letter-out 240ms cubic-bezier(0.4, 0, 0.2, 1) var(--out-delay) both;
  }

  @keyframes sp-letter-in {
    0% {
      opacity: 0;
      filter: blur(3.5px);
      transform: translateY(3px);
    }
    100% {
      opacity: 1;
      filter: blur(0px);
      transform: translateY(0);
    }
  }

  @keyframes sp-letter-out {
    0% {
      opacity: 1;
      filter: blur(0px);
      transform: translateY(0);
    }
    100% {
      opacity: 0;
      filter: blur(3.5px);
      transform: translateY(-2.5px);
    }
  }

  .smills-cta-btn {
    height: 36px;
    padding: 0 22px;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    border: none;
    outline: none;
    border-radius: 999px;
    background: #ffffff;
    color: #000000;
    font-family: var(--font-sans);
    font-size: 13.5px;
    font-weight: 700;
    letter-spacing: -0.2px;
    cursor: pointer;
    box-shadow: 0 4px 20px rgba(255, 255, 255, 0.22);
    opacity: 0;
    transform: translateY(8px) scale(0.92);
    filter: blur(8px);
    pointer-events: none;
    transition:
      opacity 460ms cubic-bezier(0.22, 1, 0.36, 1),
      transform 460ms cubic-bezier(0.22, 1, 0.36, 1),
      filter 460ms cubic-bezier(0.22, 1, 0.36, 1),
      box-shadow 180ms ease;
  }

  .smills-cta-btn.in {
    opacity: 1;
    transform: translateY(0) scale(1);
    filter: blur(0px);
    pointer-events: auto;
  }

  .smills-cta-btn.in:hover {
    transform: translateY(-1px) scale(1.03);
    box-shadow: 0 6px 28px rgba(255, 255, 255, 0.38);
  }

  .smills-cta-btn.in:active {
    transform: scale(0.96);
  }

  .smills-cta-btn.capsule-gone {
    background: transparent;
    box-shadow: none;
    pointer-events: none;
    transition: background 180ms ease, box-shadow 180ms ease;
  }

  .smills-cta-btn.capsule-gone .smills-cta-label {
    opacity: 0;
  }

  .smills-cta-label {
    display: inline-block;
    line-height: 1;
  }

  .fly-portal-word {
    position: fixed;
    left: 0;
    top: 0;
    z-index: 20;
    font-family: 'Inter', 'Segoe UI', system-ui, sans-serif;
    font-size: 52px;
    font-weight: 700;
    letter-spacing: -2px;
    line-height: 1;
    color: #ffffff;
    white-space: nowrap;
    pointer-events: none;
    user-select: none;
    transform-origin: center center;
    will-change: transform, filter;
  }

  .portal-svg {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    display: block;
    user-select: none;
    pointer-events: none;
  }

  .portal-text {
    font-family: 'Inter', 'Segoe UI', system-ui, sans-serif;
    font-size: 260px;
    font-weight: 700;
    font-synthesis: none;
    letter-spacing: -10px;
    text-rendering: geometricPrecision;
    shape-rendering: geometricPrecision;
  }
</style>
