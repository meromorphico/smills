<script lang="ts">
  import { onMount, onDestroy, tick } from 'svelte';
  import { get } from 'svelte/store';
  import { fade, fly } from 'svelte/transition';
  import { cubicOut } from 'svelte/easing';
  import { chatStore, activeConversation, activeChatProjectId, isGenerating, chatTitling, deriveTitle, chatResetNonce } from '../stores/chat';
  import { findUserProject } from '../stores/projects';
  import { appConfig, currentView, cloudModel, webSearchConfig, loadWebSearchConfig, shellAnimating } from '../stores/config';
  import { engine, loadedCtx, deferCtxRingIntro } from '../stores/engine';
  import { deferPlaceholderIntro, splashComplete, entranceAnimationsFinished } from '../stores/config';
  import {
    showNotchNotice,
    showNotchFromError,
    clearNotchByTag,
  } from '../stores/statusNotch';
  import ResponseStats from './ResponseStats.svelte';
  import WebSearch from './WebSearch.svelte';
  import WebFetch from './WebFetch.svelte';
  import FileTypeIcon from './FileTypeIcon.svelte';
  import ChatFileDrawer from './ChatFileDrawer.svelte';
  import CalculatorBlock from './CalculatorBlock.svelte';
  import Markdown from './Markdown.svelte';
  import Icon from './Icon.svelte';
  import ArrowPlaneMorph from './ArrowPlaneMorph.svelte';
  import PopoverTray from './PopoverTray.svelte';
  import { animateScrollToBottom, type SmoothScrollHandle } from '../utils/smoothScroll';
  import { formatShortTime, formatFullDateTime } from '../utils/timeFormat';
  import { evaluateMath } from '../math';
  import {
    type SearchToken,
    insertSearchToken,
    reconcileSearchTokens,
    removeSearchToken,
    buildBackdropSegments,
    getTrimmedSearchRanges,
    buildSentMessageSegments,
  } from '../searchToken';
  import type { ChatAttachment, ChatMessage, RealStats, StreamTokenEvent, StreamStats, WebSource, WebSearchRun, WebFetchRun, CalculatorRun, ThinkingBlock } from '../types';
  import { splitThink, renderInlineMarkdown, renderMarkdown, prepareStreamingSource } from '../markdown';
  import { openrouterStore } from '../stores/openrouterStore.svelte';
  import { groqStore } from '../stores/groqStore.svelte';
  import { geminiStore } from '../stores/geminiStore.svelte';
  import ModelSelect from './ModelSelect.svelte';
  import ContextRing from './ContextRing.svelte';
  import ScramblePlaceholder from './ScramblePlaceholder.svelte';
  import MicButton from './MicButton.svelte';
  import ThinkingControl from './ThinkingControl.svelte';
  import { getThinkingRequestParams } from '../stores/thinking';
  import {
    modelSettings,
    oneShotWebSearch,
    oneShotClearNonce,
    getEffectiveChatTools,
    buildSmillsSystemPrompt,
    assembleFullChatSystemPrompt,
    buildSamplingPayload,
    getSamplingSupportMap,
    setActiveSettingsChatId,
  } from '../stores/modelSettings';
  import {
    initChatStreamListeners,
    registerChatUiCallbacks,
    unregisterChatUiCallbacks,
    thinkingStartStore,
    thinkingDurStore,
    liveTokensStore,
    firstTokenTsStore,
    reasoningOpenStore,
    stoppedTypedStore,
    batchBuffersStore,
    buildCleanChatHistory,
    startChatGeneration,
    regenerateChatMessage,
    stopChatGeneration,
    typeStoppedText,
  } from '../stores/chatStream';
  import DictationMirror from './DictationMirror.svelte';
  import VoiceDictationOverlay from './VoiceDictationOverlay.svelte';
  import SttModelPopover from './SttModelPopover.svelte';
  import { DictationController } from '../audio/dictationController.svelte';
  import type { Unsubscriber } from 'svelte/store';

  interface RagChunk {
    id: number;
    source: string;
    content: string;
    start_char: number;
    end_char: number;
  }

  const MAX_ATTACHMENTS = 10;
  const ALL_ACCEPT_EXTS = '.png,.jpg,.jpeg,.webp,.gif,.bmp,.mp4,.webm,.mov,.mkv,.avi,.m4v,.mp3,.wav,.ogg,.m4a,.flac,.aac,.opus,.pdf,.txt,.md,.csv,.tsv,.json,.jsonl,.xml,.yaml,.yml,.toml,.ini,.env,.log,.sql,.py,.js,.jsx,.ts,.tsx,.svelte,.vue,.html,.css,.scss,.rs,.go,.java,.kt,.c,.cpp,.h,.hpp,.cs,.php,.rb,.sh,.bat,.ps1';

  function extOf(name: string): string {
    const i = name.lastIndexOf('.');
    return i === -1 ? '' : name.slice(i + 1).toLowerCase();
  }

  function fmtBytes(n: number): string {
    if (n >= 1024 * 1024) return `${(n / (1024 * 1024)).toFixed(1)} MB`;
    if (n >= 1024) return `${(n / 1024).toFixed(1)} KB`;
    return `${n} B`;
  }


  const HERO_PHRASES = [
    "What's going on?!",
    "What brought you here?",
    "My prompts will die with my hard drive",
    "Local models are the best thing in the world!",
    "Wait, this runs without internet?!",
    "Will an NVIDIA GT 720 run this?",
    "Smills? What even is that?",
    "Why did I even download this?",
    "No SMS, no sign-ups, no loans",
    "Are we sure we don't need the neighbor's Wi-Fi?",
    "Wait, how does this even work?",
    "Why does my PC case smell like fresh barbecue?",
    "OOM? Owls Operating Mice?",
    "Mom, look, I'm a datacenter now!",
    "Can my toaster run a 2.8T model?",
    "My cooling fans just reached orbital velocity...",
  ];

  let phraseQueue = $state<string[]>([]);
  let currentPhrase = $state('');
  let currentPhraseChars = $state<{ ch: string; key: number }[]>([]);
  let phraseKeyCounter = 0;
  let heroPhraseTimer: ReturnType<typeof setInterval> | null = null;
  let phraseExitTimer: ReturnType<typeof setTimeout> | null = null;
  let phraseExiting = $state(false);

  function shufflePhrases(arr: string[]): string[] {
    const copy = [...arr];
    for (let i = copy.length - 1; i > 0; i--) {
      const j = Math.floor(Math.random() * (i + 1));
      [copy[i], copy[j]] = [copy[j], copy[i]];
    }
    return copy;
  }

  function advanceHeroPhrase() {
    phraseExiting = true;
    if (phraseExitTimer) clearTimeout(phraseExitTimer);
    phraseExitTimer = setTimeout(() => {
      phraseExitTimer = null;
      if (phraseQueue.length === 0) {
        phraseQueue = shufflePhrases(HERO_PHRASES);
      }
      const next = phraseQueue.shift() || HERO_PHRASES[0];
      currentPhrase = next;
      currentPhraseChars = next.split('').map(ch => ({
        ch,
        key: ++phraseKeyCounter,
      }));
      phraseExiting = false;
    }, 450);
  }

  function initHeroPhrases() {
    if (phraseExitTimer) {
      clearTimeout(phraseExitTimer);
      phraseExitTimer = null;
    }
    phraseQueue = shufflePhrases(HERO_PHRASES);
    const first = phraseQueue.shift() || HERO_PHRASES[0];
    currentPhrase = first;
    currentPhraseChars = first.split('').map(ch => ({
      ch,
      key: ++phraseKeyCounter,
    }));
    phraseExiting = false;
  }

  let inputText = $state('');
  let chatContainerEl = $state<HTMLDivElement | null>(null);
  let heroPhraseContainerEl = $state<HTMLDivElement | null>(null);
  let heroPillEl = $state<HTMLDivElement | null>(null);
  let dockedAreaEl = $state<HTMLDivElement | null>(null);
  let dockedPillEl = $state<HTMLDivElement | null>(null);
  let messagesEl = $state<HTMLDivElement>();
  let textareaEl = $state<HTMLTextAreaElement>();
  let fileInput = $state<HTMLInputElement>();

  let skipChatMessagesBlur = $state(false);
  let heroEnterIds = $state<Record<string, 'user' | 'assistant'>>({});
  let leavingHeroPhrase = $state<{
    chars: { ch: string; key: number }[];
    top: number;
    left: number;
    width: number;
    height: number;
  } | null>(null);
  let leavingPhraseTimer: ReturnType<typeof setTimeout> | null = null;

  let showScrollBottom = $state(false);
  let chatCanScrollTop = $state(false);
  let chatCanScrollBottom = $state(false);
  let scrollBtnLaunching = $state(false);
  let scrollFlightDone = false;
  let scrollAnimDone = false;
  let activeSmoothScroll: SmoothScrollHandle | null = null;
  let scrollBtnTimer0: ReturnType<typeof setTimeout> | null = null;
  let scrollBtnTimer1: ReturnType<typeof setTimeout> | null = null;

  let attachments = $state<ChatAttachment[]>([]);
  let drawerAttachment = $state<ChatAttachment | null>(null);
  let isDraggingOver = $state(false);
  let dragEnterDepth = 0;
  let lazyMediaUrls = $state<Record<string, string>>({});
  const pendingMediaLoads = new Set<string>();


  let lastConvId: string | null | undefined = undefined;
  let lastResetNonce: number | undefined = undefined;
  $effect(() => {
    const id = $activeConversation?.id ?? null;
    const nonce = $chatResetNonce;
    if ((lastConvId !== undefined && id !== lastConvId) || (lastResetNonce !== undefined && nonce !== lastResetNonce)) {
      clearNotchByTag('chat-notice');
      cancelSmoothScroll();
      showScrollBottom = false;
      scrollBtnLaunching = false;
      scrollFlightDone = false;
      scrollAnimDone = false;
      skipChatMessagesBlur = false;
      heroEnterIds = {};
      leavingHeroPhrase = null;
      void tick().then(() => updateScrollBottomState());
    }
    lastConvId = id;
    lastResetNonce = nonce;
  });

  $effect(() => {
    if ($engine.running || $cloudModel) {
      clearNotchByTag('no-model');
    }
  });

  $effect(() => {
    setActiveSettingsChatId($activeConversation?.id ?? null);
  });


  let mirrorEl = $state<HTMLElement | null>(null);
  let caretAnchorEl = $state<HTMLElement | null>(null);
  let dictationOverlay = $state<{ spawnCharSparks: (el: HTMLElement) => void } | null>(null);
  let sizerEl = $state<HTMLDivElement | null>(null);
  let taStageEl = $state<HTMLDivElement | null>(null);
  let taHeight = $state(34);
  let taCanScroll = $state(false);

  function syncTextareaHeight() {
    if (!sizerEl) return;
    const raw = sizerEl.scrollHeight;
    taCanScroll = raw > 220;
    taHeight = Math.min(220, Math.max(34, raw));
  }

  $effect(() => {
    inputText;
    dictation.isOverlayActive;
    sizerEl;
    syncTextareaHeight();
  });

  $effect(() => {
    const el = taStageEl;
    if (!el) return;
    let raf = 0;
    const ro = new ResizeObserver(() => {
      if (get(shellAnimating)) return;
      if (raf) return;
      raf = requestAnimationFrame(() => {
        raf = 0;
        syncTextareaHeight();
      });
    });
    ro.observe(el);
    return () => {
      if (raf) cancelAnimationFrame(raf);
      ro.disconnect();
    };
  });

  const dictation = new DictationController({
    getInputText: () => inputText,
    setInputText: (next) => {
      inputText = next;
    },
    onTextUpdated: () => {
      void tick().then(() => syncTextareaHeight());
    },
    onError: (msg) => {
      if (msg) {
        showNotchFromError(msg, 'voice', { tag: 'voice-error' });
      } else {
        clearNotchByTag('voice-error');
      }
    },
  });

  let justStopped = false;
  let stopCooldownTimer: ReturnType<typeof setTimeout> | null = null;

  function markStopCooldown() {
    justStopped = true;
    if (stopCooldownTimer) clearTimeout(stopCooldownTimer);
    stopCooldownTimer = setTimeout(() => {
      justStopped = false;
    }, 800);
  }

  const canSend = $derived(inputText.trim().length > 0 || attachments.length > 0);
  const isSendActive = $derived(canSend || $isGenerating);

  let arrowReturning = $state(false);
  let arrowReturnTimer: ReturnType<typeof setTimeout> | null = null;
  let prevGenerating = false;

  $effect(() => {
    const gen = $isGenerating;
    if (prevGenerating && !gen) {
      arrowReturning = true;
      if (arrowReturnTimer) clearTimeout(arrowReturnTimer);
      arrowReturnTimer = setTimeout(() => {
        arrowReturning = false;
        arrowReturnTimer = null;
      }, 480);
    }
    prevGenerating = gen;
  });

  function handleSendBtnClick() {
    if ($isGenerating) {
      handleStop();
    } else if (inputText.trim()) {
      if (dictation.isDictating) dictation.abortAndFlush();
      handleSend();
    }
  }


  let nowTick = $state(Date.now());
  let ticker: ReturnType<typeof setInterval> | null = null;


  let actionStage = $state<Record<string, { switcher: boolean; copy: boolean; regen: boolean }>>({});
  let actionTimers = new Map<string, ReturnType<typeof setTimeout>[]>();
  let copyDone = $state<Record<string, boolean>>({});
  let regenSpinning = $state<Record<string, boolean>>({});
  let fadingMsg = $state<Record<string, boolean>>({});
  let switchingMsg = $state<Record<string, boolean>>({});


  const finishedActionIds = new Set<string>();
  const finishedStoppedIds = new Set<string>();
  let instantActions = $state<Record<string, boolean>>({});
  let instantStopped = $state<Record<string, boolean>>({});


  let userActionsVisible = $state<Record<string, boolean>>({});
  let userActionTimers = new Map<string, ReturnType<typeof setTimeout>[]>();
  let editedFlash = $state<Record<string, boolean>>({});
  let userTimeHoverId = $state<string | null>(null);

  function closeUserTimeOnOutsidePointer(e: PointerEvent) {
    if (!userTimeHoverId) return;
    const target = e.target as HTMLElement | null;
    if (!target?.closest('.ua-time-wrap')) {
      userTimeHoverId = null;
    }
  }


  let editingId = $state<string | null>(null);
  let editDraft = $state('');
  let editTextareaEl = $state<HTMLTextAreaElement>();

  let invokeFn: ((cmd: string, args?: Record<string, unknown>) => Promise<unknown>) | null = null;

  $effect(() => {
    if (!$isGenerating) {
      if (ticker) {
        clearInterval(ticker);
        ticker = null;
      }
      return;
    }
    nowTick = Date.now();
    ticker = setInterval(() => (nowTick = Date.now()), 250);
    return () => {
      if (ticker) {
        clearInterval(ticker);
        ticker = null;
      }
    };
  });

  $effect(() => {
    const emptyChat = !$activeConversation?.messages?.length && $currentView === 'chat';
    if (!emptyChat) {
      if (heroPhraseTimer) {
        clearInterval(heroPhraseTimer);
        heroPhraseTimer = null;
      }
      if (phraseExitTimer) {
        clearTimeout(phraseExitTimer);
        phraseExitTimer = null;
      }
      phraseExiting = false;
      return;
    }
    if (!currentPhrase) initHeroPhrases();
    if (!$splashComplete || !$entranceAnimationsFinished) {
      if (heroPhraseTimer) {
        clearInterval(heroPhraseTimer);
        heroPhraseTimer = null;
      }
      return;
    }
    if (!heroPhraseTimer) heroPhraseTimer = setInterval(advanceHeroPhrase, 5000);
    return () => {
      if (heroPhraseTimer) {
        clearInterval(heroPhraseTimer);
        heroPhraseTimer = null;
      }
    };
  });

  onMount(() => {
    let disposed = false;
    let unlistenRoundUsage: (() => void) | null = null;
    import('@tauri-apps/api/event')
      .then(({ listen }) =>
        listen<any>('stream-round-usage', e => {
          if (disposed) return;
          const p = e.payload;
          if (p?.mode === 'code') return;
          if (typeof p?.prompt_tokens === 'number') liveChatRoundPromptTokens = p.prompt_tokens;
          if (typeof p?.cached_tokens === 'number') liveChatRoundCachedTokens = p.cached_tokens;
          if (typeof p?.tool_output_tokens === 'number') liveChatToolOutputTokens = p.tool_output_tokens;
          if (typeof p?.tool_call_tokens === 'number') liveChatToolCallTokens = p.tool_call_tokens;
        }),
      )
      .then(u => {
        if (disposed) u();
        else unlistenRoundUsage = u;
      })
      .catch(() => {});

    import('@tauri-apps/api/core')
      .then(core => {
        invokeFn = core.invoke;
      })
      .catch(() => {
        invokeFn = null;
      });

    const unsub: Unsubscriber = chatStore.subscribe(s => {
      if (s.conversations.length === 0) chatStore.newConversation();
    });
    openrouterStore.ensureInitialized();
    void loadWebSearchConfig();
    initHeroPhrases();


    if ($activeConversation?.messages) {
      for (const m of $activeConversation.messages) {
        if (m && m.role === 'assistant' && !m.isStreaming) {
          finishedActionIds.add(m.id);
          instantActions[m.id] = true;
          actionStage[m.id] = { switcher: true, copy: true, regen: true };
        }
      }
    }

    void initChatStreamListeners();
    registerChatUiCallbacks({
      scrollToBottom,
      scrollReasoning,
      markBulbStopping,
    });

    return () => {
      disposed = true;
      unsub();
      unregisterChatUiCallbacks();
      if (ticker) clearInterval(ticker);
      if (heroPhraseTimer) clearInterval(heroPhraseTimer);
    };
  });

  onDestroy(() => {
    unregisterChatUiCallbacks();
    cancelSmoothScroll();
    if (arrowReturnTimer) clearTimeout(arrowReturnTimer);
    if (leavingPhraseTimer) clearTimeout(leavingPhraseTimer);
    if (phraseExitTimer) clearTimeout(phraseExitTimer);
    if (scrollBtnTimer0) clearTimeout(scrollBtnTimer0);
    if (scrollBtnTimer1) clearTimeout(scrollBtnTimer1);
    if (ticker) clearInterval(ticker);
    if (heroPhraseTimer) clearInterval(heroPhraseTimer);
    dictation.destroy();
    actionTimers.forEach(list => list.forEach(clearTimeout));
    userActionTimers.forEach(list => list.forEach(clearTimeout));
    oneShotWebSearch.set(false);
  });

  $effect(() => {
    const el = messagesEl;
    if (!el) return;
    const onManualScroll = () => cancelSmoothScroll();
    el.addEventListener('wheel', onManualScroll, { passive: true });
    el.addEventListener('touchstart', onManualScroll, { passive: true });
    let raf = 0;
    const ro = new ResizeObserver(() => {
      if (get(shellAnimating)) return;
      if (raf) return;
      raf = requestAnimationFrame(() => {
        raf = 0;
        updateScrollBottomState();
      });
    });
    ro.observe(el);
    updateScrollBottomState();
    return () => {
      if (raf) cancelAnimationFrame(raf);
      el.removeEventListener('wheel', onManualScroll);
      el.removeEventListener('touchstart', onManualScroll);
      ro.disconnect();
    };
  });

  let wasShellAnimating = false;
  $effect(() => {
    const anim = $shellAnimating;
    if (wasShellAnimating && !anim) {
      syncTextareaHeight();
      updateScrollBottomState();
    }
    wasShellAnimating = anim;
  });


  $effect(() => {
    const conv = $activeConversation;
    if (!conv || !Array.isArray(conv.messages)) return;
    for (const m of conv.messages) {
      if (m && m.role === 'assistant' && !m.isStreaming && !actionStage[m.id]) {
        scheduleActions(m);
      }
    }
  });


  function estimateTokens(text: string): number {
    if (!text || typeof text !== 'string') return 0;
    let ascii = 0;
    let nonAscii = 0;
    for (let i = 0; i < text.length; i++) {
      if (text.charCodeAt(i) < 128) ascii++;
      else nonAscii++;
    }
    return Math.ceil(ascii / 3.85 + nonAscii / 2.9);
  }

  let ctxBreakdown = $state<{
    systemTokens: number;
    smillsSystemTokens: number;
    userSystemTokens: number;
    toolsTokens: number;
    msgMap: Record<string, { content: number; reasoning: number }>;
  }>({
    systemTokens: 0,
    smillsSystemTokens: 0,
    userSystemTokens: 0,
    toolsTokens: 0,
    msgMap: {},
  });

  let ctxBreakdownSeq = 0;
  let ctxBreakdownTimer: ReturnType<typeof setTimeout> | null = null;

  const effectiveEnabledTools = $derived(
    getEffectiveChatTools($modelSettings, $webSearchConfig.enabled, $oneShotWebSearch),
  );
  const currentSmillsPrompt = $derived(buildSmillsSystemPrompt(effectiveEnabledTools));

  $effect(() => {
    const running = $engine.running;
    const runningModel = $engine.running_model;
    const cloud = $cloudModel;
    const wsEnabled = $webSearchConfig.enabled;
    const userSysPrompt = $modelSettings.systemPrompt;
    const toolsEnabled = $modelSettings.toolsEnabled;
    const toolsSig = JSON.stringify($modelSettings.tools);
    const oneShot = $oneShotWebSearch;
    const ms = {
      ...$modelSettings,
      systemPrompt: userSysPrompt,
      toolsEnabled,
      tools: JSON.parse(toolsSig),
    };
    const enabledTools = getEffectiveChatTools(ms, wsEnabled, oneShot);
    const smillsPrompt = buildSmillsSystemPrompt(enabledTools);
    const conv = $activeConversation;
    const projId = conv?.projectId ?? $activeChatProjectId;
    const proj = findUserProject(projId);
    const combinedUserPrompt = [userSysPrompt.trim(), proj?.instructions?.trim() || '']
      .filter(Boolean)
      .join('\n\n');
    const msgs = conv?.messages ?? [];
    const sig = msgs
      .map(m => `${m.id}:${m.content?.length ?? 0}:${m.reasoning?.length ?? 0}:${m.isStreaming ? 1 : 0}`)
      .join('|');

    if (!running && !cloud) return;
    if (!invokeFn) return;

    const payloadMsgs = msgs
      .filter(m => m && m.role !== 'system')
      .map(m => ({
        id: m.id,
        role: m.role,
        content: m.content || '',
        reasoning: m.reasoning || '',
      }));

    if (ctxBreakdownTimer) clearTimeout(ctxBreakdownTimer);
    const seq = ++ctxBreakdownSeq;
    const delay = msgs.some(m => m.isStreaming) ? 400 : 240;
    ctxBreakdownTimer = setTimeout(() => {
      void (async () => {
        try {
          const rep = await invoke<{
            system_tokens: number;
            smills_system_tokens: number;
            user_system_tokens: number;
            tools_tokens: number;
            message_tokens: Array<{
              id: string;
              role: string;
              content_tokens: number;
              reasoning_tokens: number;
            }>;
          }>('get_context_breakdown', {
            mode: 'chat',
            webSearchEnabled: wsEnabled,
            web_search_enabled: wsEnabled,
            systemPrompt: smillsPrompt,
            system_prompt: smillsPrompt,
            userSystemPrompt: combinedUserPrompt,
            user_system_prompt: combinedUserPrompt,
            enabledTools,
            enabled_tools: enabledTools,
            messages: payloadMsgs,
            cloudModel: cloud || null,
            cloud_model: cloud || null,
          });
          if (seq !== ctxBreakdownSeq) return;
          const nextMap: Record<string, { content: number; reasoning: number }> = {};
          for (const mt of rep.message_tokens) {
            nextMap[mt.id] = { content: mt.content_tokens, reasoning: mt.reasoning_tokens };
          }
          ctxBreakdown = {
            systemTokens: rep.system_tokens,
            smillsSystemTokens: rep.smills_system_tokens ?? rep.system_tokens,
            userSystemTokens: rep.user_system_tokens ?? 0,
            toolsTokens: enabledTools.length === 0 ? 0 : rep.tools_tokens,
            msgMap: nextMap,
          };
        } catch {}
      })();
    }, delay);

    void runningModel;
    void sig;
  });

  const smillsSystemTokens = $derived(
    ctxBreakdown.smillsSystemTokens > 0
      ? ctxBreakdown.smillsSystemTokens
      : estimateTokens(currentSmillsPrompt) + 4,
  );

  const userSystemTokens = $derived(
    ctxBreakdown.systemTokens > 0
      ? ctxBreakdown.userSystemTokens
      : ($modelSettings.systemPrompt.trim() ? estimateTokens($modelSettings.systemPrompt.trim()) : 0),
  );

  const systemTokens = $derived(smillsSystemTokens + userSystemTokens);

  const toolsTokens = $derived(effectiveEnabledTools.length === 0 ? 0 : ctxBreakdown.toolsTokens);

  function getMediaProcessingLabel(messages: ChatMessage[], msgIdx: number): string | null {
    const prev = msgIdx > 0 ? messages[msgIdx - 1] : null;
    if (!prev || prev.role !== 'user' || !Array.isArray(prev.attachments) || prev.attachments.length === 0) {
      return null;
    }
    const imgCount = prev.attachments.filter(a => a.kind === 'image').length;
    if (imgCount === 1) return 'Looking at image';
    if (imgCount > 1) return 'Looking at images';
    const vidCount = prev.attachments.filter(a => a.kind === 'video').length;
    if (vidCount === 1) return 'Watching video';
    if (vidCount > 1) return 'Watching videos';
    const audCount = prev.attachments.filter(a => a.kind === 'audio').length;
    if (audCount >= 1) return 'Listening to audio';
    return null;
  }

  function estimateAttachmentTokens(att: ChatAttachment): number {
    if (att.kind === 'image') return 1280;
    if (att.kind === 'audio') return 1500;
    if (att.kind === 'video') return 3000;
    if (att.textContent) return estimateTokens(att.textContent);
    if (Array.isArray(att.chunks) && att.chunks.length > 0) {
      return att.chunks.reduce((s, ch) => s + estimateTokens(ch.content), 0);
    }
    return Math.ceil((att.sizeBytes || 0) / 4);
  }

  const userTokens = $derived.by(() => {
    let total = 0;
    const conv = $activeConversation;
    if (conv && Array.isArray(conv.messages)) {
      for (const m of conv.messages) {
        if (!m || m.role !== 'user') continue;
        const cached = ctxBreakdown.msgMap[m.id];
        if (cached) {
          total += cached.content;
        } else if (m.content) {
          total += estimateTokens(m.content) + 4;
        }
        if (Array.isArray(m.attachments)) {
          for (const att of m.attachments) {
            total += estimateAttachmentTokens(att);
          }
        }
      }
    }
    for (const a of attachments) {
      if (!a) continue;
      total += estimateAttachmentTokens(a);
    }
    return total;
  });

  const modelTokenSplit = $derived.by(() => {
    let answer = 0;
    let thinking = 0;
    const conv = $activeConversation;
    if (conv && Array.isArray(conv.messages)) {
      for (const m of conv.messages) {
        if (!m || m.role !== 'assistant') continue;
        const cached = ctxBreakdown.msgMap[m.id];
        let msgReasoning = cached
          ? cached.reasoning
          : m.reasoning
            ? estimateTokens(m.reasoning)
            : 0;
        let msgAnswer = cached
          ? cached.content
          : m.content
            ? estimateTokens(m.content) + 4
            : 0;
        if (!m.isStreaming && m.stats?.completion_tokens && m.stats.completion_tokens > 0) {
          const totalComp = m.stats.completion_tokens;
          if (!m.content || !m.content.trim()) {
            msgAnswer = 0;
            msgReasoning = Math.max(msgReasoning, totalComp);
          } else if (msgReasoning > 0) {
            msgAnswer = Math.max(0, totalComp - msgReasoning);
          } else {
            msgAnswer = totalComp;
          }
        }
        answer += msgAnswer;
        thinking += msgReasoning;
      }
    }
    return { answer, thinking };
  });

  let liveChatRoundPromptTokens = $state(0);
  let liveChatRoundCachedTokens = $state(0);
  let liveChatToolOutputTokens = $state(0);
  let liveChatToolCallTokens = $state(0);

  $effect(() => {
    void $activeConversation?.id;
    if (($activeConversation?.messages?.length ?? 0) === 0) {
      liveChatRoundPromptTokens = 0;
      liveChatRoundCachedTokens = 0;
      liveChatToolOutputTokens = 0;
      liveChatToolCallTokens = 0;
    }
  });

  function estimateChatToolOutputTokens(msg: ChatMessage): number {
    let total = 0;
    if (msg.webSearches) {
      for (const ws of msg.webSearches) {
        if (ws.results) {
          for (const r of ws.results) {
            total += estimateTokens(`${r.title ?? ''} ${r.url ?? ''} ${r.snippet ?? ''} ${r.date ?? ''}`);
          }
        }
        if (ws.subResults) {
          for (const sr of ws.subResults) {
            for (const r of sr.results ?? []) {
              total += estimateTokens(`${r.title ?? ''} ${r.url ?? ''} ${r.snippet ?? ''} ${r.date ?? ''}`);
            }
          }
        }
      }
    }
    if (msg.webFetches) {
      for (const wf of msg.webFetches) {
        if (wf.content) total += estimateTokens(wf.content);
      }
    }
    if (msg.calculators) {
      for (const calc of msg.calculators) {
        if (calc.result) total += estimateTokens(calc.result);
      }
    }
    return total;
  }

  function estimateChatToolCallTokens(msg: ChatMessage): number {
    let total = 0;
    if (msg.webSearches) {
      for (const ws of msg.webSearches) {
        if (ws.query) total += estimateTokens(ws.query);
        if (ws.queries) {
          for (const q of ws.queries) total += estimateTokens(q);
        }
      }
    }
    if (msg.webFetches) {
      for (const wf of msg.webFetches) {
        if (wf.url) total += estimateTokens(wf.url);
      }
    }
    if (msg.calculators) {
      for (const calc of msg.calculators) {
        if (calc.expression) total += estimateTokens(calc.expression);
      }
    }
    return total;
  }

  const storedChatToolOutputTokens = $derived.by(() => {
    let total = 0;
    for (const m of $activeConversation?.messages ?? []) {
      total += estimateChatToolOutputTokens(m);
    }
    return total;
  });

  const storedChatToolCallTokens = $derived.by(() => {
    let total = 0;
    for (const m of $activeConversation?.messages ?? []) {
      total += estimateChatToolCallTokens(m);
    }
    return total;
  });

  const rawAnswerTokens = $derived(Math.max(modelTokenSplit.answer, liveChatToolCallTokens, storedChatToolCallTokens));
  const thinkingTokens = $derived(modelTokenSplit.thinking);
  const latestAssistantWithStats = $derived.by(() => {
    const msgs = $activeConversation?.messages ?? [];
    for (let i = msgs.length - 1; i >= 0; i--) {
      const m = msgs[i];
      if (m.role === 'assistant' && m.stats && m.stats.prompt_tokens > 0) return m;
    }
    return null;
  });
  const lastPromptTokens = $derived(latestAssistantWithStats?.stats?.prompt_tokens ?? 0);
  const lastCachedTokens = $derived(latestAssistantWithStats?.stats?.cached_tokens ?? 0);
  const toolOutputTokens = $derived(
    liveChatToolOutputTokens > 0
      ? liveChatToolOutputTokens
      : Math.max(
          storedChatToolOutputTokens,
          (latestAssistantWithStats?.stats as any)?.last_round_tool_output_tokens ?? 0,
        ),
  );
  const lastRoundPromptTokens = $derived(
    liveChatRoundPromptTokens > 0
      ? liveChatRoundPromptTokens
      : ((latestAssistantWithStats?.stats as any)?.last_round_prompt_tokens ?? lastPromptTokens),
  );
  const rawLastRoundCachedTokens = $derived(
    liveChatRoundPromptTokens > 0
      ? liveChatRoundCachedTokens
      : ((latestAssistantWithStats?.stats as any)?.last_round_cached_tokens ?? lastCachedTokens),
  );
  const rawContextUsed = $derived(systemTokens + toolsTokens + toolOutputTokens + userTokens + rawAnswerTokens + thinkingTokens);
  const contextGap = $derived(
    lastRoundPromptTokens > rawContextUsed && attachments.length === 0
      ? lastRoundPromptTokens - rawContextUsed
      : 0,
  );
  const answerTokens = $derived(rawAnswerTokens + contextGap);
  const contextUsed = $derived(systemTokens + toolsTokens + toolOutputTokens + userTokens + answerTokens + thinkingTokens);
  const lastRoundCachedTokens = $derived(Math.min(rawLastRoundCachedTokens, contextUsed));

  $effect(() => {
    const cm = ($cloudModel || '').trim();
    if (!cm) return;
    if (cm.startsWith('groq:')) {
      void groqStore.ensureInitialized();
    } else if (cm.startsWith('gemini:')) {
      void geminiStore.ensureInitialized();
    } else {
      void openrouterStore.ensureInitialized();
    }
  });

  const contextMax = $derived.by(() => {
    const cm = ($cloudModel || '').trim();
    if (cm) {
      if (cm.startsWith('groq:')) {
        const id = cm.slice(5).trim();
        const found = groqStore.models.find(m => m.id === id);
        return found?.context_length || 131072;
      }
      if (cm.startsWith('gemini:')) {
        const id = cm.slice(7).trim();
        const found = geminiStore.models.find(m => m.id === id);
        return found?.context_length || 1048576;
      }
      const id = cm.startsWith('openrouter:') ? cm.slice(11).trim() : cm;
      const found = openrouterStore.models.find(m => m.id === id);
      return found?.context_length || 128000;
    }
    return $loadedCtx || 8192;
  });
  const contextPct = $derived(Math.min(99.9, (contextUsed / Math.max(1, contextMax)) * 100));
  function fmtTokens(n: number): string {
    if (n >= 1_000_000) {
      const m = n / 1_000_000;
      return (Number.isInteger(m) ? m.toFixed(0) : m.toFixed(1)) + 'M';
    }
    if (n >= 100_000) return Math.round(n / 1000) + 'K';
    if (n >= 1000) return (n / 1000).toFixed(1) + 'K';
    return String(n);
  }
  const contextLabel = $derived(`${fmtTokens(contextUsed)} / ${fmtTokens(contextMax)} (${contextPct.toFixed(1)}%)`);

  function toggleThinking(id: string) {
    reasoningOpenStore.update(r => ({ ...r, [id]: !r[id] }));
  }

  function formatDuration(ms: number): string {
    const s = Math.max(1, Math.round(ms / 1000));
    if (s < 60) return `${s}s`;
    const m = Math.floor(s / 60);
    const r = s % 60;
    return r === 0 ? `${m}m` : `${m}m ${r}s`;
  }


  function thinkingDurationMs(msg: ChatMessage): number {
    const stored = $thinkingDurStore[msg.id];
    if (stored !== undefined) return stored;
    const start = $thinkingStartStore[msg.id] ?? msg.timestamp;
    return Math.max(nowTick - start, 1000);
  }


  function showThinkingHeader(msg: ChatMessage): boolean {
    return !!msg.reasoning;
  }


  function isThinkingActive(msg: ChatMessage): boolean {
    if (!msg.isStreaming) return false;
    if ($thinkingDurStore[msg.id] !== undefined) return false;
    if (msg.content) return false;
    if (msg.webSearches && msg.webSearches.length > 0) return false;
    return true;
  }


  function revealActions(msg: ChatMessage) {
    if (msg.isStreaming) return;
    if (actionStage[msg.id]?.regen) return;
    actionTimers.get(msg.id)?.forEach(clearTimeout);
    actionTimers.delete(msg.id);

    if (!msg.attempts && $activeConversation) {
      chatStore.ensureAttempts($activeConversation.id, msg.id);
    }

    finishedActionIds.add(msg.id);
    const total = msg.attempts?.length ?? 1;
    const hasSwitcher = total > 1;
    const timers: ReturnType<typeof setTimeout>[] = [];

    if (hasSwitcher) {
      actionStage[msg.id] = { switcher: true, copy: false, regen: false };
      timers.push(setTimeout(() => {
        actionStage[msg.id] = { switcher: true, copy: true, regen: false };
      }, 160));
      timers.push(setTimeout(() => {
        actionStage[msg.id] = { switcher: true, copy: true, regen: true };
      }, 320));
    } else {
      actionStage[msg.id] = { switcher: false, copy: true, regen: false };
      timers.push(setTimeout(() => {
        actionStage[msg.id] = { switcher: false, copy: true, regen: true };
      }, 180));
    }
    actionTimers.set(msg.id, timers);
  }

  function scheduleActions(msg: ChatMessage) {
    if (msg.isStreaming) return;

    if (finishedActionIds.has(msg.id)) {
      instantActions[msg.id] = true;
      actionStage[msg.id] = { switcher: true, copy: true, regen: true };
      return;
    }
    if (actionTimers.has(msg.id)) return;

    if (!msg.attempts) {
      if ($activeConversation) chatStore.ensureAttempts($activeConversation.id, msg.id);
      return;
    }


    const fallbackTimer = setTimeout(() => revealActions(msg), 2600);
    actionTimers.set(msg.id, [fallbackTimer]);
  }

  function handleAttemptSwitch(msg: ChatMessage, dir: number) {
    if (!msg.attempts || !$activeConversation) return;
    const cur = msg.attemptIndex ?? 0;
    const total = msg.attempts.length;
    const next = Math.max(0, Math.min(total - 1, cur + dir));
    if (next === cur) return;
    switchingMsg[msg.id] = true;
    setTimeout(() => {
      chatStore.switchAttempt($activeConversation!.id, msg.id, next);
      setTimeout(() => (switchingMsg[msg.id] = false), 120);
    }, 140);
  }

  async function handleCopy(msg: ChatMessage) {
    if (copyDone[msg.id]) return;
    try {
      await navigator.clipboard.writeText(msg.content);
    } catch {

      const ta = document.createElement('textarea');
      ta.value = msg.content;
      document.body.appendChild(ta);
      ta.select();
      document.execCommand('copy');
      ta.remove();
    }
    copyDone[msg.id] = true;
    setTimeout(() => (copyDone[msg.id] = false), 1800);
  }


  function onUserEnter(id: string) {
    (userActionTimers.get(id) ?? []).forEach(clearTimeout);
    userActionTimers.delete(id);
    if (userActionsVisible[id]) return;
    userActionTimers.set(id, [setTimeout(() => (userActionsVisible[id] = true), 300)]);
  }

  function onUserLeave(id: string) {
    if (userTimeHoverId === id) userTimeHoverId = null;
    (userActionTimers.get(id) ?? []).forEach(clearTimeout);
    userActionTimers.delete(id);
    if (!userActionsVisible[id]) return;
    userActionTimers.set(id, [setTimeout(() => (userActionsVisible[id] = false), 300)]);
  }

  function startEdit(msg: ChatMessage) {
    if ($isGenerating) return;
    editingId = msg.id;
    editDraft = msg.content;
    void tick().then(() => {
      if (!editTextareaEl) return;
      editTextareaEl.focus();
      editTextareaEl.setSelectionRange(editDraft.length, editDraft.length);
    });
  }

  function cancelEdit() {
    editingId = null;
    editDraft = '';
  }

  function editKeydown(e: KeyboardEvent) {
    if (e.key === 'Escape') {
      e.preventDefault();
      cancelEdit();
      return;
    }
    if (e.key === 'Enter' && !e.shiftKey) {
      e.preventDefault();
      const msg = $activeConversation?.messages.find(m => m.id === editingId);
      if (msg) void saveEdit(msg);
    }
  }

  function handleUserVersionSwitch(msg: ChatMessage, dir: number) {
    if (!msg.userVersions || !$activeConversation) return;
    const cur = msg.userVersionIndex ?? (msg.userVersions.length - 1);
    const total = msg.userVersions.length;
    const next = Math.max(0, Math.min(total - 1, cur + dir));
    if (next === cur) return;
    const conv = $activeConversation;
    chatStore.switchUserVersion(conv.id, msg.id, next);
    const v = msg.userVersions[next];
    if (v && v.attempt !== undefined) {
      const idx = conv.messages.findIndex(m => m.id === msg.id);
      const assistant = conv.messages.slice(idx + 1).find(m => m.role === 'assistant');
      if (assistant && assistant.attempts && v.attempt < assistant.attempts.length) {
        chatStore.switchAttempt(conv.id, assistant.id, v.attempt);
      }
    }
  }


  function computeNextAttempt(a?: ChatMessage): number {
    if (!a?.attempts) return 1;
    const last = a.attempts[a.attempts.length - 1];
    const same = !!last && last.content === a.content && last.reasoning === a.reasoning;
    return same ? a.attempts.length : a.attempts.length + 1;
  }

  async function saveEdit(msg: ChatMessage) {
    const conv = $activeConversation;
    if (!conv || $isGenerating || editingId !== msg.id) return;
    const draft = editDraft.trim();
    if (!draft || draft === msg.content) { cancelEdit(); return; }
    const idx = conv.messages.findIndex(m => m.id === msg.id);
    const assistant = conv.messages.slice(idx + 1).find(m => m.role === 'assistant');
    chatStore.editUserMessage(conv.id, msg.id, draft, {
      prevAttempt: assistant?.attemptIndex ?? 0,
      nextAttempt: computeNextAttempt(assistant),
    });
    cancelEdit();
    editedFlash[msg.id] = true;
    setTimeout(() => delete editedFlash[msg.id], 750);
    if (assistant) await handleRegenerate(assistant, true);
  }

  async function handleRegenerate(msg: ChatMessage, fromEdit = false) {
    if ($isGenerating || !msg || ! $activeConversation) return;

    if (!fromEdit) {
      regenSpinning[msg.id] = true;
      await new Promise(r => setTimeout(r, 320));
      regenSpinning[msg.id] = false;
    } else {
      await new Promise(r => setTimeout(r, 240));
    }

    fadingMsg[msg.id] = true;
    await new Promise(r => setTimeout(r, 420));

    const conv = $activeConversation;
    const idx = conv.messages.findIndex(m => m.id === msg.id);
    let userPrompt = '';
    let targetUserMsg: ChatMessage | null = null;
    for (let i = idx - 1; i >= 0; i--) {
      if (conv.messages[i].role === 'user') {
        targetUserMsg = conv.messages[i];
        userPrompt = targetUserMsg.content;
        break;
      }
    }
    if (!userPrompt) { fadingMsg[msg.id] = false; return; }

    const userEl = document.querySelector(`[data-msg-id="${conv.messages[idx-1]?.id}"]`) as HTMLElement | null;
    if (userEl) userEl.scrollIntoView({ behavior: 'smooth', block: 'center' });
    else scrollToBottom(true);
    await new Promise(r => setTimeout(r, 350));

    chatStore.prepareRegenerate(conv.id, msg.id);
    fadingMsg[msg.id] = false;

    actionTimers.get(msg.id)?.forEach(clearTimeout);
    actionTimers.delete(msg.id);
    delete actionStage[msg.id];
    delete instantActions[msg.id];
    finishedActionIds.delete(msg.id);

    const cutoff = conv.messages.findIndex(m => m.id === msg.id);
    const slice = cutoff === -1 ? conv.messages : conv.messages.slice(0, cutoff);
    const history = buildCleanChatHistory(slice);
    const usedWebSearch = Boolean(targetUserMsg?.searchRanges?.length && $webSearchConfig.enabled);
    const turnEnabledTools = getEffectiveChatTools($modelSettings, $webSearchConfig.enabled, usedWebSearch);
    const cloud = usingCloud() ? ($cloudModel || '').trim() : '';
    const openrouterId = cloud.startsWith('openrouter:') ? cloud.slice(11).trim() : '';
    const openrouterSupportedParams = openrouterId
      ? openrouterStore.models.find(m => m.id === openrouterId)?.supported_parameters ?? null
      : null;
    const turnSampling = buildSamplingPayload(
      $modelSettings.sampling,
      getSamplingSupportMap(cloud || null, openrouterSupportedParams),
    );
    const smillsPrompt = buildSmillsSystemPrompt(turnEnabledTools);
    const fullSystemPrompt = assembleFullChatSystemPrompt(smillsPrompt, $modelSettings.systemPrompt);
    history.unshift({ role: 'system', content: fullSystemPrompt });
    if (usedWebSearch) {
      appendWebSearchDirective(history);
    }

    await regenerateChatMessage({
      convId: conv.id,
      assistantId: msg.id,
      history,
      cloud,
      enabledTools: turnEnabledTools,
      sampling: turnSampling,
    });
  }

  function appendWebSearchDirective(msgs: Array<{ role: string; content: unknown }>) {
    const directive =
      "The user explicitly attached a Web Search directive to this message. You MUST use the web_search or web_search_multi tool to search the internet before answering if the user's request contains any searchable question, topic, fact, or entity. However, if the user's message does not contain anything meaningful to search for (e.g., pure greeting or non-informational chatter), simply ignore the web search directive and respond normally without calling search tools.";
    for (let i = msgs.length - 1; i >= 0; i--) {
      if (msgs[i]?.role === 'user') {
        if (typeof msgs[i].content === 'string') {
          msgs[i] = { ...msgs[i], content: `${msgs[i].content}\n\n${directive}` };
        } else if (Array.isArray(msgs[i].content)) {
          msgs[i] = {
            ...msgs[i],
            content: [...(msgs[i].content as unknown[]), { type: 'text', text: `\n\n${directive}` }],
          };
        }
        break;
      }
    }
  }

  async function invoke<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
    if (!invokeFn) throw new Error('Desktop app required');
    return (await invokeFn(cmd, args)) as T;
  }

  function shortenModelName(fileName: string | null): string {
    if (!fileName) return 'No Model';
    const name = fileName.replace(/\.gguf$/i, '');
    if (name.length > 20) {
      return name.slice(0, 18) + '...';
    }
    return name;
  }


  let plusMenuOpen = $state<'hero' | 'docked' | null>(null);
  let popoverDirection = $state<'down' | 'up'>('down');
  let searchTokens = $state<SearchToken[]>([]);
  let nextSearchTokenId = 1;
  let prevInputText = '';
  let savedCursorPos = $state<number | null>(null);
  let hoveredSearchTokenId = $state<number | null>(null);
  let backdropEl = $state<HTMLDivElement | null>(null);
  let heroBackdropEl = $state<HTMLDivElement | null>(null);

  const hasActiveSearchToken = $derived(searchTokens.some(t => !t.dissolving));
  const webSearchActive = $derived(hasActiveSearchToken);
  const backdropSegments = $derived(buildBackdropSegments(inputText, searchTokens));

  $effect(() => {
    oneShotWebSearch.set(hasActiveSearchToken && $webSearchConfig.enabled);
  });

  let prevClearNonce = 0;
  $effect(() => {
    const n = $oneShotClearNonce;
    if (n !== prevClearNonce) {
      prevClearNonce = n;
      if (searchTokens.length > 0) {
        let txt = inputText;
        let toks = [...searchTokens];
        while (toks.length > 0) {
          const res = removeSearchToken(txt, toks, toks[0].id);
          txt = res.text;
          toks = res.tokens;
        }
        inputText = txt;
        prevInputText = txt;
        searchTokens = [];
        hoveredSearchTokenId = null;
        autoResize();
      }
    }
  });

  $effect(() => {
    if (!$webSearchConfig.enabled && searchTokens.length > 0) {
      searchTokens = [];
    }
  });

  $effect(() => {
    if (!inputText) {
      prevInputText = '';
      if (searchTokens.length > 0) searchTokens = [];
      hoveredSearchTokenId = null;
    }
  });

  function togglePlusMenu(mode: 'hero' | 'docked', e: MouseEvent) {
    e.stopPropagation();
    if (plusMenuOpen === mode) {
      plusMenuOpen = null;
      return;
    }
    savedCursorPos = textareaEl?.selectionStart ?? inputText.length;
    const btn = e.currentTarget as HTMLElement;
    const rect = btn.getBoundingClientRect();
    const spaceBelow = window.innerHeight - rect.bottom;
    popoverDirection = spaceBelow >= 85 ? 'down' : 'up';
    plusMenuOpen = mode;
  }

  function handleUploadFiles() {
    plusMenuOpen = null;
    pickFile();
  }

  async function handleToggleWebSearch() {
    if (!$webSearchConfig.enabled) return;
    plusMenuOpen = null;
    const pos = savedCursorPos ?? textareaEl?.selectionStart ?? inputText.length;
    savedCursorPos = null;
    const res = insertSearchToken(inputText, pos, searchTokens, nextSearchTokenId++);
    inputText = res.text;
    prevInputText = res.text;
    searchTokens = res.tokens;
    await tick();
    syncTextareaHeight();
    if (textareaEl) {
      textareaEl.focus();
      textareaEl.setSelectionRange(res.caretPos, res.caretPos);
    }
  }

  function handleComposerInput() {
    if (inputText !== prevInputText) {
      const res = reconcileSearchTokens(prevInputText, inputText, searchTokens);
      prevInputText = inputText;
      searchTokens = res.tokens;
      for (const id of res.newlyDissolvedIds) {
        setTimeout(() => {
          searchTokens = searchTokens.filter(t => t.id !== id);
        }, 320);
      }
    }
    syncTextareaHeight();
  }

  function syncBackdropScroll() {
    if (!textareaEl) return;
    if (backdropEl) backdropEl.scrollTop = textareaEl.scrollTop;
    if (heroBackdropEl) heroBackdropEl.scrollTop = textareaEl.scrollTop;
  }

  function findHitSearchTokenId(e: MouseEvent): number | null {
    const bd = backdropEl ?? heroBackdropEl;
    if (!bd || searchTokens.length === 0) return null;
    const pills = bd.querySelectorAll<HTMLElement>('[data-search-token-id]');
    for (const pill of pills) {
      if (pill.classList.contains('dissolving')) continue;
      const r = pill.getBoundingClientRect();
      if (e.clientX >= r.left && e.clientX <= r.right && e.clientY >= r.top && e.clientY <= r.bottom) {
        const id = Number(pill.dataset.searchTokenId);
        return Number.isFinite(id) ? id : null;
      }
    }
    return null;
  }

  function handleComposerMouseMove(e: MouseEvent) {
    hoveredSearchTokenId = findHitSearchTokenId(e);
  }

  async function handleComposerClick(e: MouseEvent) {
    if (!textareaEl || textareaEl.selectionStart !== textareaEl.selectionEnd) return;
    const hitId = findHitSearchTokenId(e);
    if (hitId === null) return;
    e.preventDefault();
    const res = removeSearchToken(inputText, searchTokens, hitId);
    inputText = res.text;
    prevInputText = res.text;
    searchTokens = res.tokens;
    hoveredSearchTokenId = null;
    await tick();
    syncTextareaHeight();
    if (textareaEl) {
      textareaEl.focus();
      textareaEl.setSelectionRange(res.caretPos, res.caretPos);
    }
  }

  function handleWindowClick(e: MouseEvent) {
    const target = e.target as HTMLElement | null;
    if (plusMenuOpen) {
      if (!target?.closest('.attach-wrap')) {
        plusMenuOpen = null;
      }
    }
    if (dictation.popoverOpen) {
      if (!target?.closest('[data-stt-popover="true"]') && !target?.closest('.mic-btn')) {
        dictation.closePopover();
      }
    }
  }


  let previewImage = $state<{ url: string; name: string; kind: 'image' | 'video' } | null>(null);
  let zoomLevel = $state(1);

  function getAttachmentMediaUrl(att: ChatAttachment): string | undefined {
    if (att.previewUrl) return att.previewUrl;
    if (att.storagePath && lazyMediaUrls[att.storagePath]) {
      return lazyMediaUrls[att.storagePath];
    }
    if (att.storagePath && !pendingMediaLoads.has(att.storagePath)) {
      const sp = att.storagePath;
      pendingMediaLoads.add(sp);
      invoke<string>('read_chat_attachment_media_url', { storagePath: sp })
        .then(url => {
          lazyMediaUrls = { ...lazyMediaUrls, [sp]: url };
        })
        .catch(() => {})
        .finally(() => {
          pendingMediaLoads.delete(sp);
        });
    }
    return undefined;
  }

  async function openMediaPreview(att: ChatAttachment) {
    let url = att.previewUrl || (att.storagePath ? lazyMediaUrls[att.storagePath] : undefined);
    if (!url && att.storagePath) {
      try {
        url = await invoke<string>('read_chat_attachment_media_url', { storagePath: att.storagePath });
        lazyMediaUrls = { ...lazyMediaUrls, [att.storagePath]: url };
      } catch (e) {
        showNotchFromError(String(e), 'attach', { tag: 'chat-notice' });
        return;
      }
    }
    if (!url) return;
    zoomLevel = 1;
    previewImage = { url, name: att.name, kind: att.kind === 'video' ? 'video' : 'image' };
  }

  function openAttachmentViewer(att: ChatAttachment) {
    if (att.kind === 'image' || att.kind === 'video') {
      void openMediaPreview(att);
      return;
    }
    drawerAttachment = att;
  }

  function closeImagePreview() {
    previewImage = null;
    zoomLevel = 1;
  }

  function zoomInPreview() {
    zoomLevel = Math.min(3.2, Math.round((zoomLevel + 0.35) * 100) / 100);
  }

  function zoomOutPreview() {
    zoomLevel = Math.max(0.5, Math.round((zoomLevel - 0.35) * 100) / 100);
  }

  function fileToBase64(file: File): Promise<string> {
    return new Promise((resolve, reject) => {
      const reader = new FileReader();
      reader.onload = () => resolve(String(reader.result || ''));
      reader.onerror = () => reject(new Error('Failed to read file'));
      reader.readAsDataURL(file);
    });
  }

  async function addSavedAttachment(saved: ChatAttachment) {
    if (attachments.length >= MAX_ATTACHMENTS) {
      showNotchNotice(
        'Too many attachments',
        `You can attach up to ${MAX_ATTACHMENTS} files per message.`,
        { kind: 'error', tag: 'chat-notice' }
      );
      return;
    }
    if (attachments.some(a => a.name === saved.name && a.sizeBytes === saved.sizeBytes)) {
      showNotchNotice(
        'File already attached',
        `"${saved.name}" is already added to this message.`,
        { kind: 'error', tag: 'chat-notice' }
      );
      return;
    }
    if (saved.kind === 'text' && saved.textContent && saved.textContent.length > 24_000) {
      try {
        saved.chunks = await invoke<RagChunk[]>('chunk_document', {
          content: saved.textContent,
          source: saved.name,
          chunkSize: 1000,
          overlap: 200,
        });
      } catch {
        saved.chunks = chunkLocally(saved.textContent, saved.name);
      }
    }
    clearNotchByTag('chat-notice');
    attachments = [...attachments, saved];
  }

  async function attachFromFile(file: File, fallbackName?: string) {
    if (attachments.length >= MAX_ATTACHMENTS) {
      showNotchNotice(
        'Too many attachments',
        `You can attach up to ${MAX_ATTACHMENTS} files per message.`,
        { kind: 'error', tag: 'chat-notice' }
      );
      return;
    }
    const name = fallbackName || file.name || `attachment_${Date.now().toString().slice(-4)}`;
    try {
      const dataUrl = await fileToBase64(file);
      const saved = await invoke<ChatAttachment>('save_chat_attachment', {
        fileName: name,
        bytesBase64: dataUrl,
      });
      await addSavedAttachment(saved);
    } catch (e) {
      showNotchFromError(String(e), 'attach', { tag: 'chat-notice' });
    }
  }

  async function handlePaste(e: ClipboardEvent) {
    const clipboardData = e.clipboardData;
    if (!clipboardData) return;

    const items = Array.from(clipboardData.items || []);
    const files = Array.from(clipboardData.files || []);
    const handledFiles: File[] = [];

    for (const item of items) {
      if (item.kind === 'file') {
        const f = item.getAsFile();
        if (f) handledFiles.push(f);
      }
    }
    if (handledFiles.length === 0 && files.length > 0) {
      handledFiles.push(...files);
    }
    if (handledFiles.length === 0) return;

    e.preventDefault();
    for (const file of handledFiles) {
      if (attachments.length >= MAX_ATTACHMENTS) break;
      const isGenericImg = file.type.startsWith('image/') && (!file.name || file.name === 'image.png');
      const fallback = isGenericImg ? `image_${Date.now().toString().slice(-4)}.png` : undefined;
      await attachFromFile(file, fallback);
    }
  }

  function handleDragEnter(e: DragEvent) {
    if (!e.dataTransfer?.types?.includes('Files')) return;
    e.preventDefault();
    dragEnterDepth++;
    isDraggingOver = true;
  }

  function handleDragOver(e: DragEvent) {
    if (!e.dataTransfer?.types?.includes('Files')) return;
    e.preventDefault();
    if (e.dataTransfer) e.dataTransfer.dropEffect = 'copy';
  }

  function handleDragLeave(e: DragEvent) {
    if (!e.dataTransfer?.types?.includes('Files')) return;
    e.preventDefault();
    dragEnterDepth = Math.max(0, dragEnterDepth - 1);
    if (dragEnterDepth === 0) {
      isDraggingOver = false;
    }
  }

  async function handleDrop(e: DragEvent) {
    if (!e.dataTransfer?.files?.length) {
      dragEnterDepth = 0;
      isDraggingOver = false;
      return;
    }
    e.preventDefault();
    dragEnterDepth = 0;
    isDraggingOver = false;
    const dropped = Array.from(e.dataTransfer.files);
    for (const file of dropped) {
      if (attachments.length >= MAX_ATTACHMENTS) break;
      await attachFromFile(file);
    }
  }

  async function pickFile() {
    try {
      const picked = await invoke<string[]>('pick_chat_attachments');
      if (!Array.isArray(picked) || picked.length === 0) return;
      for (const p of picked) {
        if (attachments.length >= MAX_ATTACHMENTS) break;
        await attachFromPath(p);
      }
    } catch {
      fileInput?.click();
    }
  }

  async function attachFromPath(filePath: string) {
    try {
      const saved = await invoke<ChatAttachment>('save_chat_attachment', {
        sourcePath: filePath,
      });
      await addSavedAttachment(saved);
    } catch (e) {
      showNotchFromError(String(e), 'attach', { tag: 'chat-notice' });
    }
  }

  async function onFileChosen(event: Event) {
    const input = event.target as HTMLInputElement;
    const files = Array.from(input.files || []);
    input.value = '';
    for (const file of files) {
      if (attachments.length >= MAX_ATTACHMENTS) break;
      await attachFromFile(file);
    }
  }

  function chunkLocally(content: string, source: string): RagChunk[] {
    const size = 1000;
    const step = size - 200;
    const result: RagChunk[] = [];
    for (let start = 0, id = 0; start < content.length; start += step, id++) {
      const text = content.slice(start, start + size);
      if (!text.trim()) break;
      result.push({ id, source, content: text, start_char: start, end_char: start + text.length });
    }
    return result;
  }

  function removeAttachment(id: string) {
    attachments = attachments.filter(a => a.id !== id);
    if (drawerAttachment?.id === id) {
      drawerAttachment = null;
    }
  }

  async function prepareAttachmentsForSend(query: string, list: ChatAttachment[]): Promise<ChatAttachment[]> {
    const dynamicLimit = Math.max(24_000, Math.floor(contextMax * 4 * 0.3));
    const prepared: ChatAttachment[] = [];
    for (const att of list) {
      if (att.kind === 'text' && att.textContent && att.textContent.length > dynamicLimit && att.chunks && att.chunks.length > 0) {
        let top: RagChunk[] = [];
        try {
          const rustResult = await invoke<{ chunks: RagChunk[] }>('search_chunks', {
            query: query || att.name,
            chunks: att.chunks,
            topK: 4,
          });
          top = rustResult.chunks;
        } catch {
          top = att.chunks.slice(0, 4);
        }
        const head = att.textContent.slice(0, 2000);
        const excerpts = top.map(c => c.content).join('\n---\n');
        prepared.push({
          ...att,
          textContent: `[File excerpt — full size: ${att.sizeLabel}, ${att.lineCount ?? 0} lines]\n\n[Beginning of file]\n${head}\n\n[Most relevant excerpts]\n${excerpts}`,
        });
      } else {
        prepared.push(att);
      }
    }
    return prepared;
  }


  function nearBottom(): boolean {
    if (!messagesEl) return true;
    return messagesEl.scrollHeight - messagesEl.scrollTop - messagesEl.clientHeight < 90;
  }

  function cancelSmoothScroll() {
    if (scrollBtnTimer0) {
      clearTimeout(scrollBtnTimer0);
      scrollBtnTimer0 = null;
    }
    if (scrollBtnTimer1) {
      clearTimeout(scrollBtnTimer1);
      scrollBtnTimer1 = null;
    }
    if (activeSmoothScroll) {
      activeSmoothScroll.cancel();
      activeSmoothScroll = null;
    }
    if (scrollBtnLaunching) {
      scrollBtnLaunching = false;
      scrollFlightDone = false;
      scrollAnimDone = false;
      updateScrollBottomState();
    }
  }

  function updateScrollBottomState() {
    if (!messagesEl) {
      showScrollBottom = false;
      chatCanScrollTop = false;
      chatCanScrollBottom = false;
      return;
    }
    const dist = messagesEl.scrollHeight - messagesEl.scrollTop - messagesEl.clientHeight;
    chatCanScrollTop = messagesEl.scrollTop > 4;
    chatCanScrollBottom = dist > 4;
    if (scrollBtnLaunching) return;
    if (dist > 110) {
      showScrollBottom = true;
    } else if (dist < 40) {
      showScrollBottom = false;
    }
  }

  function tryDismissScrollBtn() {
    if (scrollFlightDone && scrollAnimDone) {
      showScrollBottom = false;
    }
  }

  function scrollBtnBlurIn(node: HTMLElement, { duration = 240 }: { duration?: number } = {}) {
    return {
      duration,
      easing: cubicOut,
      css: (t: number) =>
        `opacity: ${t}; filter: blur(${((1 - t) * 6).toFixed(2)}px); transform: translateY(${((1 - t) * 8).toFixed(2)}px) scale(${(0.88 + 0.12 * t).toFixed(3)});`,
    };
  }

  function scrollBtnBlurOut(node: HTMLElement, { duration = 300 }: { duration?: number } = {}) {
    return {
      duration,
      easing: cubicOut,
      css: (t: number) =>
        `opacity: ${t}; filter: blur(${((1 - t) * 8).toFixed(2)}px); transform: translateY(${((1 - t) * 14).toFixed(2)}px) scale(${(0.84 + 0.16 * t).toFixed(3)}); pointer-events: none;`,
    };
  }

  function handleScrollBottomClick() {
    if (!messagesEl || scrollBtnLaunching) return;
    cancelSmoothScroll();
    scrollBtnLaunching = true;
    scrollFlightDone = false;
    scrollAnimDone = false;

    if (scrollBtnTimer0) clearTimeout(scrollBtnTimer0);
    if (scrollBtnTimer1) clearTimeout(scrollBtnTimer1);


    scrollBtnTimer0 = setTimeout(() => {
      scrollBtnTimer0 = null;
      if (!messagesEl) return;
      activeSmoothScroll = animateScrollToBottom(messagesEl, {
        durationMs: 440,
        onComplete: () => {
          activeSmoothScroll = null;
          scrollAnimDone = true;
          tryDismissScrollBtn();
        },
      });
    }, 255);


    scrollBtnTimer1 = setTimeout(() => {
      scrollBtnTimer1 = null;
      scrollFlightDone = true;
      tryDismissScrollBtn();
    }, 640);
  }

  let scrollScheduled = false;


  function scrollToBottom(force = false) {
    if (!messagesEl) return;
    if (!force && !nearBottom()) {
      updateScrollBottomState();
      return;
    }
    if (scrollScheduled) return;
    scrollScheduled = true;
    requestAnimationFrame(() => {
      scrollScheduled = false;
      if (messagesEl) {
        messagesEl.scrollTop = messagesEl.scrollHeight;
        updateScrollBottomState();
      }
    });
  }


  function scrollReasoning(msgId: string) {
    const el = document.getElementById(`think-${msgId}`);
    if (el) el.scrollTop = el.scrollHeight;
    const all = document.querySelectorAll('.think-scroll');
    if (all.length > 0) {
      const last = all[all.length - 1] as HTMLElement;
      last.scrollTop = last.scrollHeight;
    }
  }

  let activeBulbAnims = $state<Record<string, boolean>>({});
  let stoppingBulbAnims = $state<Record<string, boolean>>({});

  function handleBulbIteration(blockId: string) {
    if (stoppingBulbAnims[blockId]) {
      activeBulbAnims[blockId] = false;
      stoppingBulbAnims[blockId] = false;
    }
  }

  function markBulbStopping(blockId: string) {
    if (activeBulbAnims[blockId]) {
      stoppingBulbAnims[blockId] = true;
      setTimeout(() => {
        if (stoppingBulbAnims[blockId]) {
          activeBulbAnims[blockId] = false;
          stoppingBulbAnims[blockId] = false;
        }
      }, 2450);
    }
  }

  $effect(() => {
    if (!$isGenerating || !$activeConversation?.messages) return;
    for (const m of $activeConversation.messages) {
      if (!m?.isStreaming) continue;
      if (m.thinkingBlocks) {
        for (const tb of m.thinkingBlocks) {
          if (tb.isStreaming && !activeBulbAnims[tb.id]) {
            activeBulbAnims[tb.id] = true;
          }
        }
      }
      if (m.reasoning && !m.content && !activeBulbAnims[`${m.id}-tb-legacy`]) {
        activeBulbAnims[`${m.id}-tb-legacy`] = true;
      }
    }
  });


  function freezeThinking(msgId: string) {
    if ($activeConversation) {
      chatStore.freezeActiveThinking($activeConversation.id, msgId);
      const curMsg = $activeConversation.messages.find(m => m.id === msgId);
      if (curMsg?.thinkingBlocks) {
        for (const tb of curMsg.thinkingBlocks) {
          markBulbStopping(tb.id);
        }
      }
      markBulbStopping(`${msgId}-tb-legacy`);
    }
    markBulbStopping(`${msgId}-tb-legacy`);
    if ($thinkingDurStore[msgId] === undefined) {
      const start = $thinkingStartStore[msgId];
      thinkingDurStore.update(d => ({
        ...d,
        [msgId]: start !== undefined ? Math.max(1000, Date.now() - start) : 1000,
      }));
    }
  }


  function usingCloud(): boolean {
    return !!$cloudModel;
  }


  function getMessageSegments(msg: ChatMessage) {
    const hasSearches = Boolean(msg.webSearches && msg.webSearches.length > 0);
    const hasFetches = Boolean(msg.webFetches && msg.webFetches.length > 0);
    const hasCalculators = Boolean(msg.calculators && msg.calculators.length > 0);
    const hasThinkBlocks = Boolean(msg.thinkingBlocks && msg.thinkingBlocks.length > 0);
    const hasLegacyReasoning = Boolean(!hasThinkBlocks && msg.reasoning);

    if (!hasSearches && !hasFetches && !hasCalculators && !hasThinkBlocks && !hasLegacyReasoning) {
      return [{ type: 'text' as const, content: msg.content || '' }];
    }

    type NonTextEntry =
      | { type: 'think'; block: ThinkingBlock; startedAt: number; textBefore: string }
      | { type: 'web_search'; run: WebSearchRun; startedAt: number; textBefore: string }
      | { type: 'web_fetch'; run: WebFetchRun; startedAt: number; textBefore: string }
      | { type: 'calculator'; run: CalculatorRun; startedAt: number; textBefore: string };

    const items: NonTextEntry[] = [];
    if (hasThinkBlocks) {
      for (const tb of msg.thinkingBlocks!) {
        items.push({
          type: 'think',
          block: tb,
          startedAt: tb.startedAt,
          textBefore: '',
        });
      }
    } else if (hasLegacyReasoning) {
      const isLegacyStreaming = Boolean(msg.isStreaming && !msg.content);
      items.push({
        type: 'think',
        block: {
          id: `${msg.id}-tb-legacy`,
          content: msg.reasoning || '',
          startedAt: $thinkingStartStore[msg.id] ?? (msg.timestamp - 1000),
          durationMs: thinkingDurationMs(msg),
          isStreaming: isLegacyStreaming,
        },
        startedAt: $thinkingStartStore[msg.id] ?? (msg.timestamp - 1000),
        textBefore: '',
      });
    }
    if (hasSearches) {
      const seenSearches = new Set<string>();
      for (const ws of msg.webSearches!) {
        const id = ws.id || `${ws.query}-${ws.startedAt}`;
        if (seenSearches.has(id)) continue;
        seenSearches.add(id);
        items.push({
          type: 'web_search',
          run: ws,
          startedAt: ws.startedAt,
          textBefore: ws.textBefore ?? '',
        });
      }
    }
    if (hasFetches) {
      const seenFetches = new Set<string>();
      for (const wf of msg.webFetches!) {
        const hasUrl = Boolean(
          (wf.url && wf.url.trim().length > 0) ||
          (wf.displayUrl && wf.displayUrl.trim().length > 0)
        );
        if (!hasUrl) continue;
        const id = wf.id || wf.url;
        if (seenFetches.has(id)) continue;
        seenFetches.add(id);
        items.push({
          type: 'web_fetch',
          run: wf,
          startedAt: wf.startedAt,
          textBefore: wf.textBefore ?? '',
        });
      }
    }

    if (hasCalculators) {
      const seenCalcs = new Set<string>();
      for (const calc of msg.calculators!) {
        const id = calc.id || `${calc.expression}-${calc.startedAt}`;
        if (seenCalcs.has(id)) continue;
        seenCalcs.add(id);
        items.push({
          type: 'calculator',
          run: calc,
          startedAt: calc.startedAt,
          textBefore: calc.textBefore ?? '',
        });
      }
    }

    items.sort((a, b) => a.startedAt - b.startedAt);

    const segments: Array<
      | { type: 'text'; content: string }
      | { type: 'web_search'; run: WebSearchRun }
      | { type: 'web_fetch'; run: WebFetchRun }
      | { type: 'think'; block: ThinkingBlock }
      | { type: 'calculator'; run: CalculatorRun }
    > = [];
    const full = msg.content || '';

    let currentIdx = 0;
    for (const entry of items) {
      const before = entry.textBefore || '';
      if (before && before.length > currentIdx) {
        const textChunk = before.slice(currentIdx);
        if (textChunk.trim()) {
          segments.push({ type: 'text', content: textChunk });
        }
        if (before.length <= full.length && full.startsWith(before)) {
          currentIdx = before.length;
        }
      }
      if (entry.type === 'web_search') {
        segments.push({ type: 'web_search', run: entry.run });
      } else if (entry.type === 'web_fetch') {
        segments.push({ type: 'web_fetch', run: entry.run });
      } else if (entry.type === 'calculator') {
        segments.push({ type: 'calculator', run: entry.run });
      } else if (entry.type === 'think') {
        segments.push({ type: 'think', block: entry.block });
      }
    }

    const remaining = full.slice(currentIdx);
    if (remaining.trim() || (msg.isStreaming && $batchBuffersStore[msg.id])) {
      segments.push({ type: 'text', content: remaining });
    }
    return segments;
  }

  async function handleSend() {
    const text = inputText.trim();
    if ((!text && attachments.length === 0) || $isGenerating) return;

    clearNotchByTag('chat-notice');
    clearNotchByTag('no-model');
    if (!usingCloud() && !$engine.running) {
      if ($engine.binary_found) {
        showNotchNotice(
          'No AI model is active',
          'Click "Select Model" below or open Models on the left to start one.',
          { kind: 'error', tag: 'no-model' }
        );
      } else {
        showNotchNotice(
          'Local AI engine is missing',
          'Open Settings -> Dependencies to install the local runner with one click.',
          { kind: 'error', tag: 'no-model' }
        );
      }
      return;
    }

    if (attachments.some(a => a.kind === 'image' || a.kind === 'video' || a.kind === 'audio')) {
      try {
        const cloudArg = usingCloud() ? ($cloudModel || '').trim() : null;
        const mods = await invoke<string[]>('get_model_modalities', {
          cloudModel: cloudArg,
          cloud_model: cloudArg,
        });
        if (attachments.some(a => a.kind === 'image') && !mods.includes('image')) {
          showNotchFromError(
            usingCloud()
              ? 'Selected cloud model does not support image input. Switch to a vision-capable model.'
              : 'Current local model has no vision projector (mmproj) loaded. Add the matching mmproj-*.gguf file or switch to a cloud vision model.',
            'attach',
            { tag: 'chat-notice' }
          );
          return;
        }
        if (attachments.some(a => a.kind === 'video') && !mods.includes('video')) {
          showNotchFromError(
            'Selected model does not support video input. Switch to Google Gemini or an OpenRouter multimodal model.',
            'attach',
            { tag: 'chat-notice' }
          );
          return;
        }
        if (attachments.some(a => a.kind === 'audio') && !mods.includes('audio')) {
          showNotchFromError(
            'Selected model does not support audio input. Switch to Google Gemini or an OpenRouter audio-capable model.',
            'attach',
            { tag: 'chat-notice' }
          );
          return;
        }
      } catch {}
    }

    if (!$activeConversation) {
      chatStore.newConversation();
      await tick();
    }
    const activeId = $activeConversation!.id;

    const wasEmptyHero = !hasMessages;
    let startPillRect: DOMRect | null = null;
    const userMsgId = crypto.randomUUID();
    const assistantMsgId = crypto.randomUUID();
    if (wasEmptyHero) {
      startPillRect = heroPillEl?.getBoundingClientRect() ?? null;
      const cRect = chatContainerEl?.getBoundingClientRect();
      const pRect = heroPhraseContainerEl?.getBoundingClientRect();
      if (cRect && pRect && currentPhraseChars.length > 0) {
        leavingHeroPhrase = {
          chars: currentPhraseChars.map(c => ({ ...c })),
          top: pRect.top - cRect.top,
          left: pRect.left - cRect.left,
          width: pRect.width,
          height: pRect.height,
        };
        if (leavingPhraseTimer) clearTimeout(leavingPhraseTimer);
        leavingPhraseTimer = setTimeout(() => {
          leavingHeroPhrase = null;
          leavingPhraseTimer = null;
        }, 320);
      }
      skipChatMessagesBlur = true;
      heroEnterIds = {
        [userMsgId]: 'user',
        [assistantMsgId]: 'assistant',
      };
    }


    const pendingAttachments = [...attachments];
    attachments = [];
    const preparedAttachments = pendingAttachments.length > 0
      ? await prepareAttachmentsForSend(text, pendingAttachments)
      : [];

    const searchRanges = getTrimmedSearchRanges(inputText, searchTokens);
    const userMsg: ChatMessage = {
      id: userMsgId,
      role: 'user',
      content: text,
      timestamp: Date.now(),
      ...(preparedAttachments.length > 0 ? { attachments: preparedAttachments } : {}),
      ...(searchRanges.length > 0 ? { searchRanges } : {}),
    };
    const usedWebSearch = hasActiveSearchToken && $webSearchConfig.enabled;
    const turnEnabledTools = getEffectiveChatTools($modelSettings, $webSearchConfig.enabled, usedWebSearch);
    const activeCloud = usingCloud() ? ($cloudModel || '').trim() : '';
    const openrouterId = activeCloud.startsWith('openrouter:') ? activeCloud.slice(11).trim() : '';
    const openrouterSupportedParams = openrouterId
      ? openrouterStore.models.find(m => m.id === openrouterId)?.supported_parameters ?? null
      : null;
    const turnSampling = buildSamplingPayload(
      $modelSettings.sampling,
      getSamplingSupportMap(activeCloud || null, openrouterSupportedParams),
    );
    const smillsPrompt = buildSmillsSystemPrompt(turnEnabledTools);
    const fullSystemPrompt = assembleFullChatSystemPrompt(smillsPrompt, $modelSettings.systemPrompt);
    chatStore.addMessage(activeId, userMsg);
    inputText = '';
    prevInputText = '';
    searchTokens = [];
    hoveredSearchTokenId = null;
    autoResize();
    await tick();
    scrollToBottom(true);

    if (wasEmptyHero && startPillRect && dockedAreaEl && dockedPillEl) {
      const endPillRect = dockedPillEl.getBoundingClientRect();
      const dx =
        startPillRect.left +
        startPillRect.width / 2 -
        (endPillRect.left + endPillRect.width / 2);
      const dy = startPillRect.bottom - endPillRect.bottom;
      const sx = startPillRect.width / Math.max(1, endPillRect.width);
      const midScaleX = 1 - (1 - sx) * 0.5;

      dockedAreaEl.getAnimations().forEach(a => a.cancel());
      dockedAreaEl.style.transformOrigin = 'center bottom';
      dockedAreaEl.animate(
        [
          {
            transform: `translate3d(${dx}px, ${dy}px, 0) scaleX(${sx}) scaleY(1)`,
            easing: 'cubic-bezier(0.32, 0.04, 0.65, 0.25)',
          },
          {
            transform: `translate3d(${dx * 0.94}px, ${dy * 0.94}px, 0) scaleX(${1 - (1 - sx) * 0.94}) scaleY(1.008)`,
            offset: 0.14,
            easing: 'cubic-bezier(0.42, 0, 0.85, 0.42)',
          },
          {
            transform: `translate3d(${dx * 0.14}px, ${dy * 0.14}px, 0) scaleX(${midScaleX * 0.992}) scaleY(1.024)`,
            offset: 0.56,
            easing: 'cubic-bezier(0.22, 1, 0.36, 1)',
          },
          {
            transform: 'translate3d(0, 6px, 0) scaleX(1.012) scaleY(0.976)',
            offset: 0.79,
            easing: 'cubic-bezier(0.34, 1.4, 0.5, 1)',
          },
          {
            transform: 'translate3d(0, -1.8px, 0) scaleX(0.997) scaleY(1.005)',
            offset: 0.91,
            easing: 'cubic-bezier(0.22, 1, 0.36, 1)',
          },
          {
            transform: 'translate3d(0, 0, 0) scaleX(1) scaleY(1)',
          },
        ],
        {
          duration: 640,
          fill: 'none',
        },
      );
    }


    chatStore.setGenerating(true);
    const assistantStartTs = Date.now();
    const assistantMsg: ChatMessage = {
      id: assistantMsgId,
      role: 'assistant',
      content: '',
      timestamp: assistantStartTs,
      isStreaming: true,
    };
    chatStore.addMessage(activeId, assistantMsg);
    await tick();
    scrollToBottom(true);

    try {
      const { emit } = await import('@tauri-apps/api/event');
      await emit('smills-stream-start', {
        source: 'chat',
        conversationId: activeId,
        userMsg,
        assistantMsg,
        assistantMsgId,
        assistantStartTs,
        title: $activeConversation?.title || 'New Chat',
      });
    } catch {}

    const payload = buildCleanChatHistory($activeConversation!.messages);
    if (preparedAttachments.length > 0) {
      chatStore.setMessageSources(activeId, assistantMsgId, preparedAttachments.map(a => a.name));
    }
    payload.unshift({ role: 'system', content: fullSystemPrompt });
    if (usedWebSearch) {
      appendWebSearchDirective(payload);
    }

    const cloud = usingCloud() ? ($cloudModel || '').trim() : '';
    await startChatGeneration({
      convId: activeId,
      assistantMsgId,
      assistantStartTs,
      payload,
      cloud,
      enabledTools: turnEnabledTools,
      sampling: turnSampling,
    });
  }

  function pickPrompt(promptText: string) {
    inputText = promptText;
    autoResize();
    textareaEl?.focus();
  }


  async function handleStop() {
    if (!$isGenerating) return;
    markStopCooldown();
    await stopChatGeneration();
  }

  $effect(() => {
    const conv = $activeConversation;
    if (!conv || !Array.isArray(conv.messages)) return;
    for (const m of conv.messages) {
      if (!m) continue;
      if (m.wasStopped && $stoppedTypedStore[m.id] === undefined) {
        if (finishedStoppedIds.has(m.id)) {
          instantStopped[m.id] = true;
          stoppedTypedStore.update(s => ({ ...s, [m.id]: 'The generation was stopped by you!' }));
          continue;
        }
        finishedStoppedIds.add(m.id);
        setTimeout(() => typeStoppedText(m.id), 180);
        stoppedTypedStore.update(s => ({ ...s, [m.id]: '' }));
      }
      if (!m.wasStopped && $stoppedTypedStore[m.id] !== undefined && !m.isStreaming) {
        if (m.content === '' && m.reasoning === undefined) {
          stoppedTypedStore.update(s => {
            const next = { ...s };
            delete next[m.id];
            return next;
          });
        }
      }
    }
  });


  function currentRotAngle(el: HTMLElement): number {
    const t = getComputedStyle(el).transform;
    const m = t === 'none' ? new DOMMatrixReadOnly() : new DOMMatrixReadOnly(t);
    return Math.atan2(m.b, m.a) * (180 / Math.PI);
  }

  function spinPlus(e: MouseEvent, entering: boolean) {
    const rotor = (e.currentTarget as HTMLElement).querySelector('.plus-rotor') as HTMLElement | null;
    if (!rotor) return;
    type WithAnim = HTMLElement & { _plusAnim?: Animation };
    (rotor as WithAnim)._plusAnim?.cancel();

    const JAM = 'cubic-bezier(.34, 1.56, .64, 1)';
    const SOFT = 'cubic-bezier(.45, 0, .55, 1)';

    let kf: Keyframe[];
    if (entering) {
      const a0 = ((currentRotAngle(rotor) % 360) + 360) % 360;
      kf =
        a0 === 0
          ? [
              { transform: 'rotate(0deg)', easing: SOFT },
              { transform: 'rotate(-10deg)', offset: 0.35, easing: JAM },
              { transform: 'rotate(96deg)', offset: 0.82, easing: SOFT },
              { transform: 'rotate(90deg)' }
            ]
          : [
              { transform: `rotate(${a0}deg)`, easing: JAM },
              { transform: 'rotate(96deg)', offset: 0.82, easing: SOFT },
              { transform: 'rotate(90deg)' }
            ];
    } else {
      const s = currentRotAngle(rotor);


      let end = s > 0 ? Math.ceil(s / 360) * 360 : 0;
      if (end - s < 150) end += 360;
      const travel = end - s;
      kf = [
        { transform: `rotate(${s}deg)`, easing: 'cubic-bezier(.25, 0, .25, 1)' },
        { transform: `rotate(${end + 4}deg)`, offset: 0.9, easing: SOFT },
        { transform: `rotate(${end}deg)` }
      ];
      const anim = rotor.animate(kf, { duration: 320 + Math.round(travel * 1.5), fill: 'forwards' });
      (rotor as WithAnim)._plusAnim = anim;
      return;
    }

    const anim = rotor.animate(kf, { duration: entering ? 520 : 600, fill: 'forwards' });
    (rotor as WithAnim)._plusAnim = anim;
  }


  function autoResize() {
    syncTextareaHeight();
  }

  function handleKeydown(e: KeyboardEvent) {
    if (e.key === 'Enter' && !e.shiftKey) {
      e.preventDefault();
      if (dictation.isDictating && inputText.trim()) {
        dictation.abortAndFlush();
      }
      handleSend();
    }
  }

  const hasMessages = $derived(
    !!$activeConversation && Array.isArray($activeConversation.messages) && $activeConversation.messages.length > 0
  );
</script>

<svelte:window
  onpointerdown={closeUserTimeOnOutsidePointer}
  onkeydown={(e: KeyboardEvent) => {
    if (e.key === 'Escape') {
      if (previewImage) {
        closeImagePreview();
        return;
      }
      if (plusMenuOpen) plusMenuOpen = null;
      if (dictation.popoverOpen) dictation.closePopover();
      if (dictation.state === 'listening') void dictation.stopAndFinalize();
      else if (dictation.state === 'loading') dictation.abortAndFlush();
    }
  }}
  onclick={handleWindowClick}
/>

<div class="chat-split-shell" class:has-drawer={!!drawerAttachment}>
<div
  class="chat-container"
  bind:this={chatContainerEl}
  ondragenter={handleDragEnter}
  ondragover={handleDragOver}
  ondragleave={handleDragLeave}
  ondrop={handleDrop}
  role="region"
  aria-label="Chat workspace"
>
  {#if isDraggingOver}
    <div class="chat-drop-overlay" transition:fade={{ duration: 120 }}>
      <div class="chat-drop-box">
        <Icon name="file" size={24} strokeWidth={1.8} />
        <span>Drop files, images, audio or video to attach</span>
      </div>
    </div>
  {/if}
  {#if leavingHeroPhrase}
    <div
      class="chat-hero-phrase-container leaving-hero-phrase"
      style="top: {leavingHeroPhrase.top}px; left: {leavingHeroPhrase.left}px; width: {leavingHeroPhrase.width}px; min-height: {leavingHeroPhrase.height}px;"
      aria-hidden="true"
    >
      <div class="chat-hero-phrase">
        {#each leavingHeroPhrase.chars as item (item.key)}
          <span class="hero-char-static">{item.ch === ' ' ? '\u00A0' : item.ch}</span>
        {/each}
      </div>
    </div>
  {/if}
  {#if hasMessages && $activeConversation && Array.isArray($activeConversation.messages)}
    <div
      class="chat-messages"
      class:no-tab-blur={skipChatMessagesBlur}
      class:fade-top={chatCanScrollTop}
      class:fade-bot={chatCanScrollBottom}
      bind:this={messagesEl}
      onscroll={updateScrollBottomState}
    >
      {#each $activeConversation.messages as msg, msgIdx (msg.id)}
        {#if msg.role === 'user'}
          <div
            class="message user"
            class:hero-enter-user={heroEnterIds[msg.id] === 'user'}
            data-msg-id={msg.id}
          >
            <div
              class="user-stack"
              onmouseenter={() => onUserEnter(msg.id)}
              onmouseleave={() => onUserLeave(msg.id)}
            >
              {#if msg.attachments && msg.attachments.length > 0}
                {@const mediaAtts = msg.attachments.filter(a => a.kind === 'image' || a.kind === 'video')}
                {@const fileAtts = msg.attachments.filter(a => a.kind !== 'image' && a.kind !== 'video')}
                <div class="msg-attachments">
                  {#if mediaAtts.length > 0}
                    <div class="msg-media-row">
                      {#each mediaAtts as att (att.id)}
                        {@const mediaUrl = getAttachmentMediaUrl(att)}
                        <button
                          type="button"
                          class="msg-media-thumb"
                          onclick={() => openAttachmentViewer(att)}
                          title={att.name}
                          aria-label="Preview {att.name}"
                        >
                          {#if att.kind === 'image' && mediaUrl}
                            <img src={mediaUrl} alt={att.name} draggable="false" />
                          {:else if att.kind === 'video' && mediaUrl}
                            <video src={mediaUrl} muted playsinline preload="metadata"></video>
                            <span class="media-play-badge"><Icon name="play" size={11} strokeWidth={2.2} /></span>
                          {:else}
                            <span class="media-placeholder"><Icon name="file" size={16} /></span>
                          {/if}
                        </button>
                      {/each}
                    </div>
                  {/if}
                  {#if fileAtts.length > 0}
                    <div class="msg-file-row">
                      {#each fileAtts as att (att.id)}
                        <button
                          type="button"
                          class="msg-file-chip"
                          onclick={() => openAttachmentViewer(att)}
                          title="Open {att.name}"
                        >
                          {#if att.kind === 'audio'}
                            <span class="msg-file-icon"><Icon name="mic" size={13} strokeWidth={1.9} /></span>
                          {:else}
                            <FileTypeIcon fileName={att.name} ext={att.ext} />
                          {/if}
                          <span class="msg-file-name">{att.name}</span>
                        </button>
                      {/each}
                    </div>
                  {/if}
                </div>
              {/if}
              {#if editingId === msg.id}
                <div class="user-pill editing">
                  <div class="auto-grow-wrap">
                    <span class="auto-grow-ghost" aria-hidden="true">{editDraft + '\u200B'}</span>
                    <textarea
                      class="auto-grow-textarea"
                      bind:this={editTextareaEl}
                      bind:value={editDraft}
                      rows="1"
                      cols="1"
                      onkeydown={editKeydown}
                      spellcheck="false"
                      aria-label="Edit message"
                    ></textarea>
                  </div>
                </div>
              {:else if msg.content && msg.content.trim().length > 0}
                <div class="user-pill" class:flash={!!editedFlash[msg.id]}>
                  {#if msg.searchRanges?.length}
                    {#each buildSentMessageSegments(msg.content, msg.searchRanges) as seg, idx (idx)}{#if seg.isSearch}<span class="sent-search-tag"><Icon name="globe" size={13} strokeWidth={2.1} /><span>{seg.text}</span></span>{:else}{seg.text}{/if}{/each}
                  {:else}
                    {msg.content}
                  {/if}
                </div>
              {/if}

              <div
                class="user-actions"
                class:in={!!userActionsVisible[msg.id] || editingId === msg.id}
                class:is-editing={editingId === msg.id}
              >

                <div class="ua-set ua-normal" class:hidden={editingId === msg.id}>
                  <button
                    type="button"
                    class="ua-btn in-1"
                    onclick={() => startEdit(msg)}
                    aria-label="Edit prompt"
                    title="Edit"
                  >
                    <Icon name="pencil" size={13} />
                  </button>
                  <button
                    type="button"
                    class="ua-btn in-2"
                    onclick={() => handleCopy(msg)}
                    aria-label="Copy prompt"
                    title="Copy"
                  >
                    <span class="copy-icon-wrap" class:copied={!!copyDone[msg.id]}>
                      <span class="icon-copy"><Icon name="copy" size={13} /></span>
                      <span class="icon-check"><Icon name="check" size={13} /></span>
                    </span>
                  </button>
                  {#if msg.userVersions && msg.userVersions.length > 1}
                    {@const curVer = (msg.userVersionIndex ?? (msg.userVersions.length - 1)) + 1}
                    {@const totalVer = msg.userVersions.length}
                    <div class="user-version-switcher">
                      <button
                        type="button"
                        class="attempt-arrow"
                        disabled={curVer <= 1}
                        onclick={() => handleUserVersionSwitch(msg, -1)}
                        aria-label="Previous version"
                      >
                        <Icon name="chevron" size={12} />
                      </button>
                      <span class="attempt-label">{curVer}/{totalVer}</span>
                      <button
                        type="button"
                        class="attempt-arrow next"
                        disabled={curVer >= totalVer}
                        onclick={() => handleUserVersionSwitch(msg, 1)}
                        aria-label="Next version"
                      >
                        <Icon name="chevron" size={12} />
                      </button>
                    </div>
                  {/if}
                  {#if msg.timestamp}
                    <div
                      class="ua-time-wrap in-3"
                      class:is-open={userTimeHoverId === msg.id}
                      role="group"
                      aria-label="Message timestamp"
                      onmouseenter={() => (userTimeHoverId = msg.id)}
                      onmouseleave={() => {
                        if (userTimeHoverId === msg.id) userTimeHoverId = null;
                      }}
                    >
                      <span class="ua-time">{formatShortTime(msg.timestamp)}</span>
                      <div class="ua-time-popover" aria-hidden={userTimeHoverId !== msg.id}>
                        <span class="ua-time-popover-text">{formatFullDateTime(msg.timestamp)}</span>
                      </div>
                    </div>
                  {/if}
                </div>


                <div class="ua-set ua-edit" class:active={editingId === msg.id}>
                  <button
                    type="button"
                    class="ua-btn edit-confirm"
                    onclick={() => saveEdit(msg)}
                    aria-label="Save edit"
                    title="Save (Enter)"
                  >
                    <Icon name="check" size={13} strokeWidth={2.4} />
                  </button>
                  <button
                    type="button"
                    class="ua-btn edit-cancel"
                    onclick={cancelEdit}
                    aria-label="Cancel edit"
                    title="Cancel (Esc)"
                  >
                    <Icon name="close" size={13} strokeWidth={2.4} />
                  </button>
                </div>
              </div>
            </div>
          </div>
        {:else if msg.role === 'assistant'}
          <div
            class="message assistant"
            class:hero-enter-asst={heroEnterIds[msg.id] === 'assistant'}
            data-msg-id={msg.id}
          >
            <div class="message-wrapper assistant-wrapper" class:fading={!!fadingMsg[msg.id]} class:switching={!!switchingMsg[msg.id]}>
              {#if (msg.calculators && msg.calculators.length > 0) || (msg.webSearches && msg.webSearches.length > 0) || (msg.webFetches && msg.webFetches.length > 0) || (msg.thinkingBlocks && msg.thinkingBlocks.length > 0) || msg.reasoning || msg.content || (msg.isStreaming && Boolean($batchBuffersStore[msg.id]))}
                {@const segments = getMessageSegments(msg)}
                <div class="assistant-answer" class:streaming={!!msg.isStreaming}>
                  {#each segments as seg, idx (seg.type === 'calculator' ? `calc-${seg.run.id || idx}-${idx}` : seg.type === 'web_search' ? `search-${seg.run.id || idx}-${idx}` : seg.type === 'web_fetch' ? `fetch-${seg.run.id || idx}-${idx}` : seg.type === 'think' ? `think-${seg.block.id || idx}-${idx}` : `txt-${idx}`)}
                    {#if seg.type === 'think'}
                      {@const isBulbActive = seg.block.isStreaming || Boolean(activeBulbAnims[seg.block.id])}
                      {@const bulbClipId = `bulb-clip-${seg.block.id.replace(/[^a-zA-Z0-9_-]/g, '_')}`}
                      <div class="think-segment" class:streaming={seg.block.isStreaming}>
                        <button
                          class="think-head"
                          class:active={seg.block.isStreaming}
                          aria-expanded={Boolean($reasoningOpenStore[seg.block.id] ?? $reasoningOpenStore[msg.id])}
                          onclick={() => toggleThinking(seg.block.id)}
                          aria-label="Toggle thinking"
                        >
                          <span class="think-icon" class:liquid-fill={isBulbActive}>
                            <svg
                              width="14"
                              height="14"
                              viewBox="0 0 24 24"
                              fill="none"
                              stroke="currentColor"
                              stroke-width="1.7"
                              stroke-linecap="round"
                              stroke-linejoin="round"
                              class="bulb-svg-anim"
                              aria-hidden="true"
                            >
                              <defs>
                                <clipPath id={bulbClipId}>
                                  <path d="M12 3a6.5 6.5 0 0 0-3.7 11.8c.7.5 1.2 1.3 1.2 2.2h5c0-.9.5-1.7 1.2-2.2A6.5 6.5 0 0 0 12 3z" />
                                </clipPath>
                              </defs>

                              <path d="M9 18h6" />
                              <path d="M10 21h4" />
                              <path d="M12 3a6.5 6.5 0 0 0-3.7 11.8c.7.5 1.2 1.3 1.2 2.2h5c0-.9.5-1.7 1.2-2.2A6.5 6.5 0 0 0 12 3z" />

                              {#if isBulbActive}
                                <g clip-path={`url(#${bulbClipId})`}>
                                  <rect
                                    class="bulb-liquid"
                                    x="2"
                                    y="2"
                                    width="20"
                                    height="20"
                                    onanimationiteration={() => handleBulbIteration(seg.block.id)}
                                  />
                                </g>
                              {/if}
                            </svg>
                          </span>
                          {#if seg.block.isStreaming}
                            <span class="think-label wave">Thinking</span>
                            <span class="think-timer">
                              {formatDuration(nowTick - seg.block.startedAt)}
                            </span>
                          {:else}
                            <span class="think-label done">Thought for {formatDuration(seg.block.durationMs ?? 1000)}</span>
                          {/if}
                          <span class="think-chevron" class:open={Boolean($reasoningOpenStore[seg.block.id] ?? $reasoningOpenStore[msg.id])}>
                            <Icon name="chevron" size={13} />
                          </span>
                        </button>

                        <div class="think-body" class:open={Boolean($reasoningOpenStore[seg.block.id] ?? $reasoningOpenStore[msg.id])}>
                          <div class="think-clip">
                            <div class="think-scroll" id="think-{seg.block.id}">
                              <Markdown
                                source={seg.block.isStreaming ? prepareStreamingSource(seg.block.content) : seg.block.content}
                                streaming={seg.block.isStreaming}
                              />
                            </div>
                          </div>
                        </div>
                      </div>
                    {:else if seg.type === 'web_search'}
                      <div class="web-search-segment">
                        <WebSearch run={seg.run} />
                      </div>
                    {:else if seg.type === 'web_fetch'}
                      {#if (seg.run.url && seg.run.url.trim()) || (seg.run.displayUrl && seg.run.displayUrl.trim())}
                        <div class="web-fetch-segment">
                          <WebFetch run={seg.run} />
                        </div>
                      {/if}
                    {:else if seg.type === 'calculator'}
                      <div class="calculator-segment">
                        <CalculatorBlock calc={seg.run} />
                      </div>
                    {:else if seg.type === 'text'}
                      {#if (seg.content && seg.content.trim().length > 0) || (msg.isStreaming && idx === segments.length - 1 && $batchBuffersStore[msg.id]?.trim())}
                        <div class="markdown-stream-fade">
                          <Markdown
                            source={msg.isStreaming && idx === segments.length - 1
                              ? prepareStreamingSource(seg.content + ($batchBuffersStore[msg.id] ?? ''))
                              : seg.content}
                            streaming={msg.isStreaming && idx === segments.length - 1}
                          />
                        </div>
                      {/if}
                    {/if}
                  {/each}
                  {#if msg.isStreaming && (!msg.content || !msg.content.trim()) && (!$batchBuffersStore[msg.id] || !$batchBuffersStore[msg.id].trim()) && (!msg.thinkingBlocks || !msg.thinkingBlocks.some(b => b.isStreaming))}
                    {@const mediaLabel = getMediaProcessingLabel($activeConversation.messages, msgIdx)}
                    {#if mediaLabel}
                      <div class="media-looking-wrap" transition:fade={{ duration: 220 }}>
                        <span class="think-label wave">{mediaLabel}</span>
                      </div>
                    {:else}
                      <div class="typing-dots-wrap">
                        <span class="typing-dots"><span></span><span></span><span></span></span>
                      </div>
                    {/if}
                  {/if}
                </div>
              {:else if msg.isStreaming}
                {@const mediaLabel = getMediaProcessingLabel($activeConversation.messages, msgIdx)}
                <div class="assistant-answer">
                  {#if mediaLabel}
                    <div class="media-looking-wrap" transition:fade={{ duration: 220 }}>
                      <span class="think-label wave">{mediaLabel}</span>
                    </div>
                  {:else}
                    <div class="typing-dots-wrap">
                      <span class="typing-dots"><span></span><span></span><span></span></span>
                    </div>
                  {/if}
                </div>
              {/if}

              <div class="stats-actions-row">
                {#key msg.timestamp}
                  {@const prevMsg = msgIdx > 0 ? $activeConversation.messages[msgIdx - 1] : null}
                  {@const sentTs = prevMsg?.role === 'user' ? prevMsg.timestamp : msg.timestamp}
                  <ResponseStats
                    streaming={!!msg.isStreaming}
                    startTs={msg.timestamp}
                    {sentTs}
                    firstTokenTs={$firstTokenTsStore[msg.id] ?? null}
                    tokens={$liveTokensStore[msg.id] ?? 0}
                    stats={msg.stats ?? null}
                    isCloud={usingCloud()}
                    onMerged={() => revealActions(msg)}
                  />
                {/key}
                {#if !msg.isStreaming}
                  {#if msg.attempts && msg.attempts.length > 1 && actionStage[msg.id]?.switcher}
                    <div class="attempt-switcher" class:jelly-drop={!instantActions[msg.id]}>
                      <button
                        class="attempt-arrow"
                        disabled={(msg.attemptIndex ?? 0) === 0}
                        onclick={() => handleAttemptSwitch(msg, -1)}
                        aria-label="Previous attempt"
                      >
                        <Icon name="chevron" size={12} />
                      </button>
                      <span class="attempt-label">{(msg.attemptIndex ?? 0) + 1}/{msg.attempts.length}</span>
                      <button
                        class="attempt-arrow next"
                        disabled={(msg.attemptIndex ?? 0) === msg.attempts.length - 1}
                        onclick={() => handleAttemptSwitch(msg, 1)}
                        aria-label="Next attempt"
                      >
                        <Icon name="chevron" size={12} />
                      </button>
                    </div>
                  {/if}
                  {#if actionStage[msg.id]?.copy}
                    <button class="inline-action" class:jelly-drop={!instantActions[msg.id]} onclick={() => handleCopy(msg)} aria-label="Copy">
                      <span class="copy-icon-wrap" class:copied={!!copyDone[msg.id]}>
                        <span class="icon-copy"><Icon name="copy" size={15} /></span>
                        <span class="icon-check"><Icon name="check" size={15} /></span>
                      </span>
                    </button>
                  {/if}
                    {#if actionStage[msg.id]?.regen}
                    <button
                      class="inline-action"
                      class:jelly-drop={!instantActions[msg.id]}
                      class:spinning={!!regenSpinning[msg.id]}
                      onclick={() => handleRegenerate(msg)}
                      aria-label="Regenerate"
                    >
                      <Icon name="regenerate" size={16} />
                    </button>
                  {/if}
                {/if}
              </div>
              {#if msg.wasStopped && !msg.isStreaming}
                <div class="stopped-info">
                  <span class="stopped-icon" class:jelly-drop={!instantStopped[msg.id]}><Icon name="info" size={13} /></span>
                  <span class="stopped-text">{$stoppedTypedStore[msg.id] ?? ''}</span>
                </div>
              {/if}
            </div>
          </div>
        {/if}
      {/each}
    </div>

    <div class="input-area docked-mode" bind:this={dockedAreaEl}>
      <div class="docked-composer-wrap">
        {#if showScrollBottom}
          <button
            type="button"
            class="scroll-bottom-btn"
            class:launching={scrollBtnLaunching}
            onclick={handleScrollBottomClick}
            in:scrollBtnBlurIn={{ duration: 240 }}
            out:scrollBtnBlurOut={{ duration: 300 }}
            onoutroend={() => {
              scrollBtnLaunching = false;
              scrollFlightDone = false;
              scrollAnimDone = false;
              updateScrollBottomState();
            }}
            aria-label="Scroll to bottom"
            title="Scroll to bottom"
          >
            <span class="scroll-bottom-morph">
              <ArrowPlaneMorph
                direction="down"
                launching={scrollBtnLaunching}
                ready={true}
                size={18}
                strokeWidth={2.2}
              />
            </span>
          </button>
        {/if}
        <div class="input-pill zcode" class:has-attachments={attachments.length > 0} bind:this={dockedPillEl}>
        <VoiceDictationOverlay
          bind:this={dictationOverlay}
          phase={dictation.visualPhase}
          elapsedSecs={dictation.elapsedSecs}
          getLevel={dictation.getLevel}
          {mirrorEl}
          {caretAnchorEl}
          onSettled={dictation.onOverlaySettled}
        />
        <SttModelPopover open={dictation.popoverOpen} onClose={dictation.closePopover} />
        {#if attachments.length > 0}
          <div class="attach-tray">
            {#each attachments as att (att.id)}
              {#if att.kind === 'image' || att.kind === 'video'}
                {@const mediaUrl = getAttachmentMediaUrl(att)}
                <div
                  class="attach-media-tile"
                  in:fly={{ y: 8, duration: 220, easing: cubicOut }}
                  out:fade={{ duration: 120 }}
                  role="button"
                  tabindex="0"
                  onclick={() => openAttachmentViewer(att)}
                  onkeydown={(e) => {
                    if (e.key === 'Enter') openAttachmentViewer(att);
                  }}
                  title={att.name}
                >
                  {#if att.kind === 'image' && mediaUrl}
                    <img class="attach-media-thumb" src={mediaUrl} alt={att.name} draggable="false" />
                  {:else if att.kind === 'video' && mediaUrl}
                    <video class="attach-media-thumb" src={mediaUrl} muted playsinline preload="metadata"></video>
                    <span class="media-play-badge"><Icon name="play" size={10} strokeWidth={2.2} /></span>
                  {:else}
                    <span class="attach-media-fallback"><Icon name="file" size={16} /></span>
                  {/if}
                  <button
                    type="button"
                    class="attach-tile-remove"
                    onclick={(e) => {
                      e.stopPropagation();
                      removeAttachment(att.id);
                    }}
                    aria-label="Remove {att.name}"
                    title="Remove"
                  >
                    <Icon name="close" size={10} strokeWidth={2.4} />
                  </button>
                </div>
              {:else}
                <div
                  class="attach-chip"
                  in:fly={{ y: 8, duration: 220, easing: cubicOut }}
                  out:fade={{ duration: 120 }}
                  role="button"
                  tabindex="0"
                  onclick={() => openAttachmentViewer(att)}
                  onkeydown={(e) => {
                    if (e.key === 'Enter') openAttachmentViewer(att);
                  }}
                  title="Open {att.name}"
                >
                  {#if att.kind === 'audio'}
                    <span class="attach-chip-icon"><Icon name="mic" size={13} strokeWidth={1.8} /></span>
                  {:else}
                    <span class="attach-chip-icon"><FileTypeIcon fileName={att.name} ext={att.ext} /></span>
                  {/if}
                  <span class="attach-chip-name">{att.name}</span>
                  <button
                    type="button"
                    class="attach-chip-remove"
                    onclick={(e) => {
                      e.stopPropagation();
                      removeAttachment(att.id);
                    }}
                    aria-label="Remove {att.name}"
                    title="Remove"
                  >
                    <Icon name="close" size={11} strokeWidth={2} />
                  </button>
                </div>
              {/if}
            {/each}
          </div>
        {/if}
        <div class="ta-stage" bind:this={taStageEl}>
          <div
            class="ta-sizer"
            class:is-dictating={dictation.isOverlayActive}
            bind:this={sizerEl}
            aria-hidden="true"
          >{inputText + '\u200B'}</div>
          {#if searchTokens.length > 0 && !dictation.isOverlayActive}
            <div
              class="ta-backdrop"
              style="height: {taHeight}px;"
              bind:this={backdropEl}
              aria-hidden="true"
            >{#each backdropSegments as seg, i (seg.token ? `st-${seg.token.id}` : `txt-${i}`)}{#if seg.token}<span
                  class="search-token-pill"
                  class:hovered={hoveredSearchTokenId === seg.token.id && !seg.token.dissolving}
                  class:dissolving={!!seg.token.dissolving}
                  data-search-token-id={seg.token.id}
                >{seg.text}</span>{:else}{seg.text}{/if}{/each}</div>
          {/if}
          <ScramblePlaceholder visible={inputText.length === 0 && !dictation.isOverlayActive && !$deferPlaceholderIntro} isCloud={Boolean($cloudModel)} />
          <textarea
            class="input-textarea"
            class:is-dictating={dictation.isOverlayActive}
            class:has-search-tokens={searchTokens.length > 0 && !dictation.isOverlayActive}
            class:token-hover={hoveredSearchTokenId !== null}
            class:can-scroll={taCanScroll}
            style="height: {taHeight}px;"
            bind:this={textareaEl}
            bind:value={inputText}
            placeholder=""
            rows="1"
            onfocus={() => { if (dictation.visualPhase === 'settling') dictation.abortAndFlush(); }}
            oninput={handleComposerInput}
            onscroll={syncBackdropScroll}
            onmousemove={handleComposerMouseMove}
            onmouseleave={() => (hoveredSearchTokenId = null)}
            onclick={handleComposerClick}
            onkeydown={handleKeydown}
            onpaste={handlePaste}
          ></textarea>
          <DictationMirror
            phase={dictation.visualPhase}
            baseText={dictation.baseText}
            words={dictation.words}
            bind:mirrorEl
            bind:caretAnchorEl
            onCharPop={(el) => dictationOverlay?.spawnCharSparks(el)}
          />
        </div>
        <div class="input-bottom">
          <div class="input-left" class:is-dictating={dictation.isOverlayActive}>
            <div class="attach-wrap">
              <button
                class="icon-btn attach-btn"
                class:active={plusMenuOpen === 'docked'}
                onclick={(e) => togglePlusMenu('docked', e)}
                onmouseenter={(e) => spinPlus(e, true)}
                onmouseleave={(e) => spinPlus(e, false)}
                aria-label="Attach or search tools"
              >
                <span class="plus-rotor"><Icon name="plus" size={16} /></span>
              </button>
              {#if plusMenuOpen === 'docked'}
                <PopoverTray
                  class="plus-popover-menu {popoverDirection === 'down' ? 'open-down' : 'open-up'}"
                  direction={popoverDirection === 'down' ? 'down' : 'up'}
                  align="start"
                >
                  <button class="plus-menu-btn" data-popover-item onclick={handleUploadFiles}>
                    <span class="popover-icon-box clip-anim-box">
                      <Icon name="paperclip" size={15} />
                    </span>
                    <span class="plus-menu-label">Upload photos or files</span>
                  </button>
                  <button
                    class="plus-menu-btn"
                    class:active-item={webSearchActive && $webSearchConfig.enabled}
                    class:disabled-item={!$webSearchConfig.enabled}
                    data-popover-item
                    disabled={!$webSearchConfig.enabled}
                    title={!$webSearchConfig.enabled ? 'Enable in Settings -> General' : 'Toggle web search'}
                    onclick={handleToggleWebSearch}
                  >
                    <span class="popover-icon-box globe-anim-box">
                      <Icon name="globe" size={15} />
                    </span>
                    <span class="plus-menu-label">Web search</span>
                    {#if !$webSearchConfig.enabled}
                      <span class="popover-item-hint">Off</span>
                    {:else if webSearchActive}
                      <span class="popover-item-check"><Icon name="check" size={13} /></span>
                    {/if}
                  </button>
                </PopoverTray>
              {/if}
            </div>
              <ModelSelect />
          </div>
          <div class="input-right">
            {#if ($cloudModel || $engine.running) && !$deferCtxRingIntro}
              <ContextRing
                used={contextUsed}
                max={contextMax}
                pct={contextPct}
                label={contextLabel}
                {systemTokens}
                {smillsSystemTokens}
                {userSystemTokens}
                {toolsTokens}
                {toolOutputTokens}
                {userTokens}
                {answerTokens}
                {thinkingTokens}
                {lastPromptTokens}
                {lastCachedTokens}
                {lastRoundPromptTokens}
                {lastRoundCachedTokens}
              />
            {/if}
            <ThinkingControl
              cloudModel={$cloudModel}
              localModel={$engine.running ? $engine.running_model : null}
              disabled={$isGenerating}
            />
            <MicButton
              state={dictation.state}
              disabled={$isGenerating}
              onClick={() => dictation.handleMicClick($isGenerating)}
              onContextMenu={dictation.handleMicContextMenu}
            />
            <button
              class="icon-btn send"
              class:ready={isSendActive}
              class:generating={$isGenerating}
              class:returning={arrowReturning}
              onclick={handleSendBtnClick}
              disabled={!isSendActive}
              aria-label={$isGenerating ? 'Stop' : 'Send'}
            >
              <span class="send-morph">
                <span class="morph-arrow" class:hidden={$isGenerating}>
                  <ArrowPlaneMorph
                    direction="up"
                    launching={$isGenerating}
                    returning={arrowReturning}
                    ready={isSendActive}
                    size={18}
                    strokeWidth={2.2}
                  />
                </span>
                <span class="morph-stop" class:visible={$isGenerating}>
                  <span class="stop-shape"></span>
                </span>
              </span>
            </button>
          </div>
        </div>
        <input
          type="file"
          accept={ALL_ACCEPT_EXTS}
          multiple
          style="display: none"
          bind:this={fileInput}
          onchange={onFileChosen}
        />
        </div>
      </div>
    </div>
  {:else}

    <div class="chat-hero-centered">
      <div class="chat-hero-phrase-container" class:exiting={phraseExiting} bind:this={heroPhraseContainerEl}>
        <div class="chat-hero-phrase" aria-live="polite">
          {#each currentPhraseChars as item, idx (item.key)}
            <span
              class="hero-char"
              style="--char-idx: {idx}; --char-delay: {idx * 20}ms"
            >{item.ch === ' ' ? '\u00A0' : item.ch}</span>
          {/each}
        </div>
      </div>

      <div class="input-area hero-input">
        <div class="input-pill zcode" class:has-attachments={attachments.length > 0} bind:this={heroPillEl}>
          <VoiceDictationOverlay
            bind:this={dictationOverlay}
            phase={dictation.visualPhase}
            elapsedSecs={dictation.elapsedSecs}
            getLevel={dictation.getLevel}
            {mirrorEl}
            {caretAnchorEl}
            onSettled={dictation.onOverlaySettled}
          />
          <SttModelPopover open={dictation.popoverOpen} onClose={dictation.closePopover} />
          {#if attachments.length > 0}
            <div class="attach-tray">
              {#each attachments as att (att.id)}
                {#if att.kind === 'image' || att.kind === 'video'}
                  {@const mediaUrl = getAttachmentMediaUrl(att)}
                  <div
                    class="attach-media-tile"
                    in:fly={{ y: 8, duration: 220, easing: cubicOut }}
                    out:fade={{ duration: 120 }}
                    role="button"
                    tabindex="0"
                    onclick={() => openAttachmentViewer(att)}
                    onkeydown={(e) => {
                      if (e.key === 'Enter') openAttachmentViewer(att);
                    }}
                    title={att.name}
                  >
                    {#if att.kind === 'image' && mediaUrl}
                      <img class="attach-media-thumb" src={mediaUrl} alt={att.name} draggable="false" />
                    {:else if att.kind === 'video' && mediaUrl}
                      <video class="attach-media-thumb" src={mediaUrl} muted playsinline preload="metadata"></video>
                      <span class="media-play-badge"><Icon name="play" size={10} strokeWidth={2.2} /></span>
                    {:else}
                      <span class="attach-media-fallback"><Icon name="file" size={16} /></span>
                    {/if}
                    <button
                      type="button"
                      class="attach-tile-remove"
                      onclick={(e) => {
                        e.stopPropagation();
                        removeAttachment(att.id);
                      }}
                      aria-label="Remove {att.name}"
                      title="Remove"
                    >
                      <Icon name="close" size={10} strokeWidth={2.4} />
                    </button>
                  </div>
                {:else}
                  <div
                    class="attach-chip"
                    in:fly={{ y: 8, duration: 220, easing: cubicOut }}
                    out:fade={{ duration: 120 }}
                    role="button"
                    tabindex="0"
                    onclick={() => openAttachmentViewer(att)}
                    onkeydown={(e) => {
                      if (e.key === 'Enter') openAttachmentViewer(att);
                    }}
                    title="Open {att.name}"
                  >
                    {#if att.kind === 'audio'}
                      <span class="attach-chip-icon"><Icon name="mic" size={13} strokeWidth={1.8} /></span>
                    {:else}
                      <span class="attach-chip-icon"><FileTypeIcon fileName={att.name} ext={att.ext} /></span>
                    {/if}
                    <span class="attach-chip-name">{att.name}</span>
                    <button
                      type="button"
                      class="attach-chip-remove"
                      onclick={(e) => {
                        e.stopPropagation();
                        removeAttachment(att.id);
                      }}
                      aria-label="Remove {att.name}"
                      title="Remove"
                    >
                      <Icon name="close" size={11} strokeWidth={2} />
                    </button>
                  </div>
                {/if}
              {/each}
            </div>
          {/if}
          <div class="ta-stage" bind:this={taStageEl}>
            <div
              class="ta-sizer"
              class:is-dictating={dictation.isOverlayActive}
              bind:this={sizerEl}
              aria-hidden="true"
            >{inputText + '\u200B'}</div>
            {#if searchTokens.length > 0 && !dictation.isOverlayActive}
              <div
                class="ta-backdrop"
                style="height: {taHeight}px;"
                bind:this={heroBackdropEl}
                aria-hidden="true"
              >{#each backdropSegments as seg, i (seg.token ? `st-${seg.token.id}` : `txt-${i}`)}{#if seg.token}<span
                    class="search-token-pill"
                    class:hovered={hoveredSearchTokenId === seg.token.id && !seg.token.dissolving}
                    class:dissolving={!!seg.token.dissolving}
                    data-search-token-id={seg.token.id}
                  >{seg.text}</span>{:else}{seg.text}{/if}{/each}</div>
            {/if}
            <ScramblePlaceholder visible={inputText.length === 0 && !dictation.isOverlayActive && !$deferPlaceholderIntro} isCloud={Boolean($cloudModel)} />
            <textarea
              class="input-textarea"
              class:is-dictating={dictation.isOverlayActive}
              class:has-search-tokens={searchTokens.length > 0 && !dictation.isOverlayActive}
              class:token-hover={hoveredSearchTokenId !== null}
              class:can-scroll={taCanScroll}
              style="height: {taHeight}px;"
              bind:this={textareaEl}
              bind:value={inputText}
              placeholder=""
              rows="1"
              onfocus={() => { if (dictation.visualPhase === 'settling') dictation.abortAndFlush(); }}
              oninput={handleComposerInput}
              onscroll={syncBackdropScroll}
              onmousemove={handleComposerMouseMove}
              onmouseleave={() => (hoveredSearchTokenId = null)}
              onclick={handleComposerClick}
              onkeydown={handleKeydown}
              onpaste={handlePaste}
            ></textarea>
            <DictationMirror
              phase={dictation.visualPhase}
              baseText={dictation.baseText}
              words={dictation.words}
              bind:mirrorEl
              bind:caretAnchorEl
              onCharPop={(el) => dictationOverlay?.spawnCharSparks(el)}
            />
          </div>
          <div class="input-bottom">
            <div class="input-left" class:is-dictating={dictation.isOverlayActive}>
              <div class="attach-wrap">
                <button
                  class="icon-btn attach-btn"
                  class:active={plusMenuOpen === 'hero'}
                  onclick={(e) => togglePlusMenu('hero', e)}
                  onmouseenter={(e) => spinPlus(e, true)}
                  onmouseleave={(e) => spinPlus(e, false)}
                  aria-label="Attach or search tools"
                >
                  <span class="plus-rotor"><Icon name="plus" size={16} /></span>
                </button>
                {#if plusMenuOpen === 'hero'}
                  <PopoverTray
                    class="plus-popover-menu {popoverDirection === 'down' ? 'open-down' : 'open-up'}"
                    direction={popoverDirection === 'down' ? 'down' : 'up'}
                    align="start"
                  >
                    <button class="plus-menu-btn" data-popover-item onclick={handleUploadFiles}>
                      <span class="popover-icon-box clip-anim-box">
                        <Icon name="paperclip" size={15} />
                      </span>
                      <span class="plus-menu-label">Upload photos or files</span>
                    </button>
                    <button
                      class="plus-menu-btn"
                      class:active-item={webSearchActive && $webSearchConfig.enabled}
                      class:disabled-item={!$webSearchConfig.enabled}
                      data-popover-item
                      disabled={!$webSearchConfig.enabled}
                      title={!$webSearchConfig.enabled ? 'Enable in Settings -> General' : 'Toggle web search'}
                      onclick={handleToggleWebSearch}
                    >
                      <span class="popover-icon-box globe-anim-box">
                        <Icon name="globe" size={15} />
                      </span>
                      <span class="plus-menu-label">Web search</span>
                      {#if !$webSearchConfig.enabled}
                        <span class="popover-item-hint">Off</span>
                      {:else if webSearchActive}
                        <span class="popover-item-check"><Icon name="check" size={13} /></span>
                      {/if}
                    </button>
                  </PopoverTray>
                {/if}
              </div>
              <ModelSelect />
            </div>
            <div class="input-right">
              {#if ($cloudModel || $engine.running) && !$deferCtxRingIntro}
                <ContextRing
                  used={contextUsed}
                  max={contextMax}
                  pct={contextPct}
                  label={contextLabel}
                  {systemTokens}
                  {smillsSystemTokens}
                  {userSystemTokens}
                  {toolsTokens}
                  {toolOutputTokens}
                  {userTokens}
                  {answerTokens}
                  {thinkingTokens}
                  {lastPromptTokens}
                  {lastCachedTokens}
                  {lastRoundPromptTokens}
                  {lastRoundCachedTokens}
                />
              {/if}
              <ThinkingControl
              cloudModel={$cloudModel}
              localModel={$engine.running ? $engine.running_model : null}
              disabled={$isGenerating}
            />
            <MicButton
                state={dictation.state}
                disabled={$isGenerating}
                onClick={() => dictation.handleMicClick($isGenerating)}
                onContextMenu={dictation.handleMicContextMenu}
              />
              <button
                class="icon-btn send"
                class:ready={isSendActive}
                class:generating={$isGenerating}
                class:returning={arrowReturning}
                onclick={handleSendBtnClick}
                disabled={!isSendActive}
                aria-label={$isGenerating ? 'Stop' : 'Send'}
              >
                <span class="send-morph">
                  <span class="morph-arrow" class:hidden={$isGenerating}>
                    <ArrowPlaneMorph
                      direction="up"
                      launching={$isGenerating}
                      returning={arrowReturning}
                      ready={isSendActive}
                      size={18}
                      strokeWidth={2.2}
                    />
                  </span>
                  <span class="morph-stop" class:visible={$isGenerating}>
                    <span class="stop-shape"></span>
                  </span>
                </span>
              </button>
            </div>
          </div>
          <input
            type="file"
            accept={ALL_ACCEPT_EXTS}
          multiple
            style="display: none"
            bind:this={fileInput}
            onchange={onFileChosen}
          />
        </div>
      </div>
    </div>
  {/if}

  {#if previewImage}
    <div
      class="image-preview-overlay"
      transition:fade={{ duration: 180 }}
      onclick={(e) => {
        if (e.target === e.currentTarget) closeImagePreview();
      }}
      role="dialog"
      aria-modal="true"
      aria-label="Media preview"
      tabindex="-1"
    >
      <div class="image-preview-stage">
        <div class="image-preview-viewport">
          {#if previewImage.kind === 'video'}
            <video
              class="image-preview-img"
              src={previewImage.url}
              controls
              autoplay
            ></video>
          {:else}
            <img
              class="image-preview-img"
              style="transform: scale({zoomLevel});"
              src={previewImage.url}
              alt={previewImage.name}
            />
          {/if}
        </div>

        <div class="image-preview-bar">
          {#if previewImage.kind === 'image'}
            <button
              class="preview-action-btn preview-btn-zoom"
              onclick={zoomOutPreview}
              disabled={zoomLevel <= 0.5}
              aria-label="Zoom out"
              title="Zoom out"
            >
              <span class="preview-btn-icon"><Icon name="zoomOut" size={17} strokeWidth={1.8} /></span>
            </button>
            <button
              class="preview-action-btn preview-btn-zoom"
              onclick={zoomInPreview}
              disabled={zoomLevel >= 3.2}
              aria-label="Zoom in"
              title="Zoom in"
            >
              <span class="preview-btn-icon"><Icon name="zoomIn" size={17} strokeWidth={1.8} /></span>
            </button>
            <span class="preview-bar-div"></span>
          {/if}
          <button
            class="preview-action-btn preview-btn-close"
            onclick={closeImagePreview}
            aria-label="Close preview"
            title="Close"
          >
            <span class="preview-btn-icon"><Icon name="close" size={17} strokeWidth={2} /></span>
          </button>
        </div>
      </div>
    </div>
  {/if}
</div>
<div class="chat-drawer-pane" class:is-open={!!drawerAttachment} aria-hidden={!drawerAttachment}>
  <div class="chat-drawer-inner">
    {#if drawerAttachment}
      <ChatFileDrawer attachment={drawerAttachment} onClose={() => (drawerAttachment = null)} />
    {/if}
  </div>
</div>
</div>

<style>
  .chat-split-shell {
    flex: 1;
    display: flex;
    flex-direction: row;
    min-width: 0;
    min-height: 0;
    overflow: hidden;
  }

  .chat-container {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    overflow: hidden;
    position: relative;
  }

  .chat-drawer-pane {
    width: 0;
    opacity: 0;
    height: 100%;
    flex-shrink: 0;
    overflow: hidden;
    pointer-events: none;
    transition: width 360ms cubic-bezier(0.22, 1, 0.36, 1), opacity 240ms ease;
  }

  .chat-drawer-pane.is-open {
    width: clamp(340px, 44%, 640px);
    opacity: 1;
    pointer-events: auto;
  }

  .chat-drawer-inner {
    width: 100%;
    min-width: 340px;
    height: 100%;
  }

  .chat-drop-overlay {
    position: absolute;
    inset: 12px;
    z-index: 90;
    border-radius: 16px;
    background: rgba(16, 16, 18, 0.84);
    border: 1.5px dashed rgba(255, 255, 255, 0.28);
    display: flex;
    align-items: center;
    justify-content: center;
    pointer-events: none;
  }

  :global(.light-theme) .chat-drop-overlay {
    background: rgba(245, 245, 247, 0.9);
    border-color: rgba(0, 0, 0, 0.24);
  }

  .chat-drop-box {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 10px;
    color: rgba(255, 255, 255, 0.88);
    font-size: 14px;
    font-weight: 500;
  }

  :global(.light-theme) .chat-drop-box {
    color: rgba(0, 0, 0, 0.82);
  }

  .msg-attachments {
    display: flex;
    flex-direction: column;
    align-items: flex-end;
    gap: 6px;
    margin-bottom: 6px;
    max-width: 100%;
  }

  .msg-media-row {
    display: flex;
    flex-wrap: wrap;
    justify-content: flex-end;
    gap: 6px;
  }

  .msg-media-thumb {
    position: relative;
    width: 58px;
    height: 58px;
    padding: 0;
    border: none;
    border-radius: 12px;
    overflow: hidden;
    background: rgba(255, 255, 255, 0.06);
    cursor: pointer;
    transition: transform 0.14s ease, opacity 0.14s ease;
  }

  .msg-media-thumb:hover {
    transform: translateY(-1px);
  }

  .msg-media-thumb img,
  .msg-media-thumb video {
    width: 100%;
    height: 100%;
    object-fit: cover;
    display: block;
  }

  .msg-file-row {
    display: flex;
    flex-wrap: wrap;
    justify-content: flex-end;
    gap: 6px;
  }

  .msg-file-chip {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    height: 24px;
    padding: 0 9px 0 7px;
    border-radius: 9999px;
    border: none;
    background: rgba(36, 36, 36, 0.56);
    color: #f0f0f0;
    font-size: 11.5px;
    font-weight: 500;
    cursor: pointer;
    max-width: 220px;
    transition: background 0.14s ease, transform 0.12s ease;
  }

  .msg-file-chip:hover {
    background: rgba(54, 54, 54, 0.72);
    transform: translateY(-1px);
  }

  :global(.light-theme) .msg-file-chip {
    background: rgba(238, 238, 238, 0.72);
    color: #18181b;
  }

  :global(.light-theme) .msg-file-chip:hover {
    background: rgba(224, 224, 224, 0.9);
  }

  .msg-file-icon {
    display: inline-flex;
    align-items: center;
    color: #a1a1aa;
  }

  .msg-file-name {
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .chat-messages {
    flex: 1;
    overflow-y: auto;
    overflow-anchor: none;
    padding: 48px 24px 148px;
    display: flex;
    flex-direction: column;
    gap: 20px;
    --scroll-fade-top: 0px;
    --scroll-fade-bot: 0px;
    -webkit-mask-image: linear-gradient(
      to bottom,
      transparent 0px,
      rgba(0, 0, 0, 0.35) calc(var(--scroll-fade-top) * 0.42),
      #000 var(--scroll-fade-top),
      #000 calc(100% - var(--scroll-fade-bot)),
      rgba(0, 0, 0, 0.35) calc(100% - var(--scroll-fade-bot) * 0.42),
      transparent 100%
    );
    mask-image: linear-gradient(
      to bottom,
      transparent 0px,
      rgba(0, 0, 0, 0.35) calc(var(--scroll-fade-top) * 0.42),
      #000 var(--scroll-fade-top),
      #000 calc(100% - var(--scroll-fade-bot)),
      rgba(0, 0, 0, 0.35) calc(100% - var(--scroll-fade-bot) * 0.42),
      transparent 100%
    );
    transition:
      all 0.4s var(--ease),
      --scroll-fade-top 280ms cubic-bezier(0.16, 1, 0.3, 1),
      --scroll-fade-bot 280ms cubic-bezier(0.16, 1, 0.3, 1);
  }

  .chat-messages.fade-top {
    --scroll-fade-top: 38px;
  }

  .chat-messages.fade-bot {
    --scroll-fade-bot: 96px;
  }


  .chat-hero-centered {
    flex: 1;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 12px;
    padding: 86px 24px 30px;
  }

  .chat-hero-centered .chat-hero-phrase-container {
    animation: tab-blur-in 760ms cubic-bezier(0.16, 1, 0.3, 1) 240ms both;
  }

  .chat-messages {
    animation: tab-blur-in 740ms cubic-bezier(0.16, 1, 0.3, 1) 60ms both;
  }

  .chat-messages.no-tab-blur {
    animation: none;
  }

  .message.hero-enter-user {
    animation: hero-first-user-in 420ms cubic-bezier(0.22, 1, 0.36, 1) 230ms both;
  }

  .message.hero-enter-asst {
    animation: hero-first-assistant-in 420ms cubic-bezier(0.22, 1, 0.36, 1) 390ms both;
  }

  @keyframes hero-first-user-in {
    0% {
      opacity: 0;
      filter: blur(7px);
      transform: translateY(14px) scale(0.975);
    }
    100% {
      opacity: 1;
      filter: blur(0px);
      transform: translateY(0) scale(1);
    }
  }

  @keyframes hero-first-assistant-in {
    0% {
      opacity: 0;
      filter: blur(6px);
      transform: translateY(10px);
    }
    100% {
      opacity: 1;
      filter: blur(0px);
      transform: translateY(0);
    }
  }

  .leaving-hero-phrase {
    position: absolute;
    z-index: 4;
    pointer-events: none;
    margin: 0;
    animation: leaving-phrase-dissolve 300ms cubic-bezier(0.22, 1, 0.36, 1) both !important;
  }

  .hero-char-static {
    display: inline-block;
  }

  @keyframes leaving-phrase-dissolve {
    0% {
      opacity: 1;
      transform: translateY(0) scale(1);
      filter: blur(0px);
    }
    100% {
      opacity: 0;
      transform: translateY(-10px) scale(0.96);
      filter: blur(11px);
    }
  }

  :global(.view-layer.is-leaving) .chat-hero-phrase-container,
  :global(.view-layer.is-leaving) .chat-messages,
  :global(.view-layer.is-leaving) .hero-input .input-textarea,
  :global(.view-layer.is-leaving) .hero-input .input-bottom,
  :global(.view-layer.is-leaving) .hero-input .attach-tray,
  :global(.view-layer.is-leaving) .hero-input .ta-backdrop,
  :global(.view-layer.is-leaving) .docked-mode {
    animation: tab-blur-out 320ms cubic-bezier(0.4, 0, 0.2, 1) both !important;
  }

  :global(.view-layer.is-leaving) .hero-input .input-pill {
    animation: pill-frost-out 340ms cubic-bezier(0.4, 0, 0.2, 1) both !important;
  }

  :global(.light-theme) :global(.view-layer.is-leaving) .hero-input .input-pill {
    animation: pill-frost-out-light 340ms cubic-bezier(0.4, 0, 0.2, 1) both !important;
  }

  .chat-hero-phrase-container {
    display: flex;
    align-items: center;
    justify-content: center;
    text-align: center;
    max-width: 800px;
    min-height: 48px;
    padding: 0 16px;
    position: relative;
    user-select: none;
  }

  .chat-hero-phrase-container.exiting {
    animation: hero-phrase-blur-out 420ms cubic-bezier(0.22, 1, 0.36, 1) both !important;
    pointer-events: none;
  }

  @keyframes hero-phrase-blur-out {
    0% {
      opacity: 1;
      transform: translateY(0) scale(1);
      filter: blur(0px);
    }
    100% {
      opacity: 0;
      transform: translateY(-8px) scale(0.97);
      filter: blur(10px);
    }
  }

  .chat-hero-phrase {
    font-size: 24px;
    font-weight: 700;
    letter-spacing: -0.4px;
    color: var(--chat-text, #ffffff);
    text-shadow: var(--chat-text-shadow, 0 0 24px rgba(255, 255, 255, 0.18));
    line-height: 1.35;
    display: inline-flex;
    flex-wrap: wrap;
    justify-content: center;
  }

  .hero-char {
    display: inline-block;
    animation: hero-char-wave 0.78s cubic-bezier(0.16, 1, 0.3, 1) both;
    animation-delay: calc(240ms + var(--char-delay, 0ms));
  }

  @keyframes hero-char-wave {
    0% {
      opacity: 0;
      transform: translateY(14px) scale(0.85);
      filter: blur(8px);
    }
    60% {
      transform: translateY(-2px) scale(1.04);
      filter: blur(0px);
    }
    100% {
      opacity: 1;
      transform: translateY(0) scale(1);
      filter: blur(0px);
    }
  }

  .hero-input {
    width: 100%;
    max-width: 760px;
    padding: 0;
  }

  .hero-input .input-pill {
    max-width: 760px;
    margin: 0 auto;
    animation: pill-frost-in 760ms cubic-bezier(0.16, 1, 0.3, 1) 0ms both;
  }

  :global(.light-theme) .hero-input .input-pill {
    animation: pill-frost-in-light 760ms cubic-bezier(0.16, 1, 0.3, 1) 0ms both;
  }

  .hero-input .input-textarea,
  .hero-input .input-bottom {
    animation: tab-blur-in 720ms cubic-bezier(0.16, 1, 0.3, 1) 120ms both;
  }


  .message {
    display: flex;
    max-width: 780px;
    width: 100%;
    margin: 0 auto;
    animation: msg-slide-in 0.35s var(--ease) both;
  }

  @keyframes msg-slide-in {
    from { opacity: 0; transform: translateY(12px); }
    to { opacity: 1; transform: translateY(0); }
  }

  .message.user {
    flex-direction: row;
    justify-content: flex-end;
  }

  .user-pill {
    width: fit-content;

    max-width: 546px;
    padding: 10px 16px;
    border-radius: 20px;
    border-bottom-right-radius: 7px;
    background: rgba(36, 36, 36, 0.52);
    backdrop-filter: blur(10px);
    -webkit-backdrop-filter: blur(10px);
    border: none;
    color: #f2f2f2;
    text-shadow: 0 1px 2px rgba(0, 0, 0, 0.45);
    font-size: 14px;
    line-height: 1.55;
    user-select: text;
    white-space: pre-wrap;
    word-break: break-word;
    overflow-wrap: anywhere;
    box-shadow: 0 4px 20px rgba(0, 0, 0, 0.22);
    transition: background 0.3s ease;
  }

  :global(.light-theme) .user-pill {
    background: rgba(238, 238, 238, 0.72);
    color: #121212;
    text-shadow: none;
  }


  .user-stack {
    position: relative;
    display: flex;
    flex-direction: column;
    align-items: flex-end;
    max-width: 100%;
    min-width: 0;
  }

  .user-pill.flash {
    animation: pill-flash 750ms var(--ease) both;
  }

  @keyframes pill-flash {
    0% { background: #222222; }
    100% { background: #141414; }
  }

  .user-pill.editing {
    position: relative;
    cursor: text;
  }

  .auto-grow-wrap {
    display: inline-grid;
    grid-template-columns: minmax(0, 1fr);
    min-width: 0;
    vertical-align: top;
  }

  .auto-grow-ghost,
  .auto-grow-textarea {
    grid-area: 1 / 1;
    font: inherit;
    font-size: 14px;
    line-height: 1.55;
    white-space: pre-wrap;
    word-break: break-word;
    overflow-wrap: anywhere;
    padding: 0;
    margin: 0;
    box-sizing: border-box;
  }

  .auto-grow-ghost {
    visibility: hidden;
    pointer-events: none;
    user-select: none;
    min-height: 1.55em;
  }

  .auto-grow-textarea {
    min-width: 0;
    min-height: 0;
    width: 100%;
    height: 100%;
    background: transparent;
    border: none;
    outline: none;
    resize: none;
    color: #ededed;
    caret-color: #ffffff;
    overflow: hidden;
  }

  .user-actions {
    position: absolute;
    top: calc(100% + 4px);
    right: 2px;
    display: flex;
    align-items: center;
    z-index: 2;
    pointer-events: none;
    opacity: 0;
    transform: translateY(-4px) scale(0.96);
    filter: blur(3px);
    transition:
      opacity 320ms cubic-bezier(0.22, 1, 0.36, 1),
      transform 340ms cubic-bezier(0.22, 1, 0.36, 1),
      filter 300ms ease;
  }

  .user-actions.in {
    opacity: 1;
    pointer-events: auto;
    transform: translateY(0) scale(1);
    filter: blur(0px);
    transition:
      opacity 120ms ease,
      transform 120ms ease,
      filter 120ms ease;
  }

  .ua-set {
    display: flex;
    align-items: center;
    gap: 8px;
    transition: transform 180ms cubic-bezier(0.2, 0.9, 0.3, 1), opacity 180ms ease;
  }

  .ua-normal {
    transform: scale(1);
    opacity: 1;
    pointer-events: auto;
  }

  .ua-normal.hidden {
    transform: scale(0);
    opacity: 0;
    pointer-events: none;
    position: absolute;
    right: 0;
  }

  .ua-edit {
    transform: scale(0);
    opacity: 0;
    pointer-events: none;
    position: absolute;
    right: 0;
    gap: 10px;
  }

  .ua-edit.active {
    transform: scale(1);
    opacity: 1;
    pointer-events: auto;
    position: static;
  }

  .ua-btn {
    width: 20px;
    height: 20px;
    display: flex;
    align-items: center;
    justify-content: center;
    border: none;
    background: none;
    color: var(--chat-text-dim, rgba(255, 255, 255, 0.82));
    filter: var(--chat-icon-shadow, drop-shadow(0 1px 2px rgba(0, 0, 0, 0.75)));
    cursor: pointer;
    padding: 0;
    transition: color var(--t-fast), transform 140ms ease;
  }


  .user-actions.in .ua-normal:not(.hidden) .ua-time-wrap,
  .user-actions.in .ua-normal:not(.hidden) .ua-btn {
    animation: jelly-drop 620ms cubic-bezier(0.34, 1.56, 0.64, 1) both;
  }

  .user-actions.in .ua-normal:not(.hidden) .ua-btn.in-2 {
    animation-delay: 55ms;
  }

  .user-actions.in .ua-normal:not(.hidden) .user-version-switcher {
    animation: jelly-drop 620ms cubic-bezier(0.34, 1.56, 0.64, 1) both;
    animation-delay: 100ms;
  }

  .user-actions.in .ua-normal:not(.hidden) .ua-time-wrap.in-3 {
    animation-delay: 115ms;
  }

  .ua-time-wrap {
    position: relative;
    height: 20px;
    display: inline-flex;
    align-items: center;
    margin-left: -2px;
  }

  .ua-time {
    display: inline-flex;
    align-items: center;
    font-family: var(--font-sans);
    font-size: 10.5px;
    font-weight: 500;
    line-height: 1;
    letter-spacing: 0.01em;
    color: var(--chat-text-dim, rgba(255, 255, 255, 0.78));
    text-shadow: var(--chat-text-shadow, 0 1px 3px rgba(0, 0, 0, 0.75));
    white-space: nowrap;
    cursor: default;
    padding: 1px 2px 0;
    border-radius: 999px;
    transition: color 180ms ease;
    font-variant-numeric: tabular-nums;
  }

  .ua-time-wrap.is-open .ua-time {
    color: var(--chat-text, #ffffff);
  }


  .ua-time-popover {
    position: absolute;
    top: calc(100% + 6px);
    right: 0;
    padding: 4px 9px;
    border-radius: 999px;
    border: none;
    outline: none;
    background: rgba(16, 16, 16, 0.90);
    backdrop-filter: blur(18px);
    -webkit-backdrop-filter: blur(18px);
    box-shadow: 0 8px 22px rgba(0, 0, 0, 0.48);
    white-space: nowrap;
    pointer-events: none;
    opacity: 0;
    transform: translateY(-4px) scale(0.92);
    transform-origin: top right;
    filter: blur(6px);
    z-index: 320;

    transition:
      opacity 240ms cubic-bezier(0.4, 0, 0.2, 1) 65ms,
      transform 260ms cubic-bezier(0.4, 0, 0.2, 1) 65ms,
      filter 240ms ease 65ms;
  }

  :global(.light-theme) .ua-time-popover {
    background: rgba(246, 246, 246, 0.94);
    box-shadow: 0 6px 18px rgba(0, 0, 0, 0.14);
  }

  .ua-time-popover-text {
    display: inline-block;
    font-family: var(--font-sans);
    font-size: 10.5px;
    font-weight: 600;
    line-height: 1.2;
    color: var(--text, #f4f4f4);
    font-variant-numeric: tabular-nums;
    opacity: 0;
    filter: blur(5px);
    transform: translateY(2px);

    transition:
      opacity 170ms ease 0ms,
      filter 180ms ease 0ms,
      transform 180ms ease 0ms;
  }

  .ua-time-wrap.is-open .ua-time-popover {
    opacity: 1;
    transform: translateY(0) scale(1);
    filter: blur(0px);

    transition:
      opacity 260ms cubic-bezier(0.22, 1, 0.36, 1) 0ms,
      transform 340ms cubic-bezier(0.34, 1.45, 0.64, 1) 0ms,
      filter 260ms ease 0ms;
  }

  .ua-time-wrap.is-open .ua-time-popover-text {
    opacity: 1;
    filter: blur(0px);
    transform: translateY(0);

    transition:
      opacity 300ms cubic-bezier(0.22, 1, 0.36, 1) 95ms,
      filter 320ms cubic-bezier(0.22, 1, 0.36, 1) 95ms,
      transform 300ms cubic-bezier(0.22, 1, 0.36, 1) 95ms;
  }


  .ua-edit.active .ua-btn {
    opacity: 1;
    pointer-events: auto;
    transform: none;
    animation: none;
  }

  .ua-btn:hover {
    color: var(--chat-text, #ffffff);
  }

  .ua-btn:active {
    transform: scale(0.92);
  }

  .user-version-switcher {
    display: inline-flex;
    align-items: center;
    gap: 3px;
    margin-left: 2px;
  }

  .user-version-switcher .attempt-arrow {
    width: 16px;
    height: 16px;
    display: flex;
    align-items: center;
    justify-content: center;
    border: none;
    background: none;
    color: var(--text-faint);
    cursor: pointer;
    padding: 0;
    transition: color var(--t-fast), opacity var(--t-fast);
  }

  .user-version-switcher .attempt-arrow:hover:not(:disabled) {
    color: #fff;
  }

  .user-version-switcher .attempt-arrow:disabled {
    opacity: 0.28;
    cursor: default;
  }

  .user-version-switcher .attempt-arrow.next {
    transform: rotate(-90deg);
  }

  .user-version-switcher .attempt-arrow:not(.next) {
    transform: rotate(90deg);
  }

  .user-version-switcher .attempt-label {
    font-family: var(--font-mono);
    font-size: 11.5px;
    font-weight: 600;
    color: #8e8e93;
    min-width: 24px;
    text-align: center;
    font-variant-numeric: tabular-nums;
  }

  .message.assistant {
    justify-content: flex-start;
  }

  .assistant-wrapper {
    width: 100%;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .assistant-answer {
    color: var(--chat-text, #ffffff);
    user-select: text;
    padding: 2px 2px;
    text-shadow: var(--chat-text-shadow, 0 1px 3px rgba(0, 0, 0, 0.85), 0 0 12px rgba(0, 0, 0, 0.5));
  }

  .assistant-answer.streaming {
    line-height: 1.75;
  }

  .media-looking-wrap {
    display: inline-flex;
    align-items: center;
    padding: 4px 0;
  }

  .typing-dots-wrap {
    display: flex;
    align-items: center;
    padding: 6px 2px 4px;
  }

  .web-search-segment,
  .web-fetch-segment {
    margin: 3px 0;
  }

  .stream-batched {
    display: block;
    white-space: normal;
    word-break: break-word;
  }

  .fade-batch {
    display: inline;
    animation: fadeBatch 380ms cubic-bezier(0.22, 1, 0.36, 1) both;
  }

  .fade-batch.block {
    display: block;
    margin: 0.7em 0;
  }

  .fade-batch.pending {
    opacity: 0.7;
  }

  .code-batch {
    display: block;
    font-family: var(--font-mono);
    font-size: 12.5px;
    line-height: 1.6;
    background: var(--bg-card);
    border: 1px solid var(--line);
    border-radius: 8px;
    padding: 12px 14px;
    margin: 0.7em 0;
    white-space: pre-wrap;
    overflow-x: auto;
  }

  @keyframes fadeBatch {
    from { opacity: 0; transform: translateY(6px); filter: blur(1px); }
    to { opacity: 1; transform: translateY(0); filter: blur(0); }
  }

  .markdown-stream-fade {
    animation: markdownFade 220ms var(--ease) both;
  }

  @keyframes markdownFade {
    from { opacity: 0.94; }
    to { opacity: 1; }
  }


  .think-segment {
    margin: 3px 0;
  }

  .think-head {
    display: flex;
    align-items: center;
    gap: 7px;
    width: fit-content;
    max-width: 100%;
    padding: 4px 6px;
    margin-left: -6px;
    border: none;
    border-radius: 10px;
    background: none;
    cursor: pointer;
    user-select: none;
    transition: background var(--t-fast);
    animation: think-in 240ms var(--ease);
  }

  @keyframes think-in {
    from { opacity: 0; transform: translateY(5px) scale(0.98); }
    to { opacity: 1; transform: translateY(0) scale(1); }
  }

  .think-head:hover { background: rgba(255, 255, 255, 0.04); }

  .think-icon {
    display: flex;
    align-items: center;
    color: rgba(255, 255, 255, 0.85);
    filter: drop-shadow(0 1px 2px rgba(0, 0, 0, 0.6));
    transition: color var(--t-fast);
  }

  .think-head.active .think-icon { color: #ffffff; }

  :global(.light-theme) .think-icon {
    color: rgba(0, 0, 0, 0.75);
    filter: none;
  }


  .bulb-liquid {
    fill: #ffffff;
    opacity: 0.88;
    transform-origin: bottom center;
    animation: bulbLiquidCycle 2.4s cubic-bezier(0.4, 0, 0.2, 1) infinite;
  }

  @keyframes bulbLiquidCycle {
    0% {

      transform: translateY(18px) scaleY(0);
      opacity: 0.3;
    }
    45% {

      transform: translateY(0px) scaleY(1);
      opacity: 0.95;
    }
    58% {

      transform: translateY(0px) scaleY(1) scale(1.04);
      opacity: 1;
    }
    68% {

      transform: translateY(2px) scaleY(1.02);
      opacity: 1;
    }
    88% {

      transform: translateY(22px) scaleY(0.15);
      opacity: 0.2;
    }
    100% {

      transform: translateY(22px) scaleY(0);
      opacity: 0;
    }
  }

  .think-label {
    font-size: 13.5px;
    font-weight: 500;
    letter-spacing: -0.1px;
    line-height: 1;
  }


  .think-label.wave {
    background: linear-gradient(
      100deg,
      rgba(255, 255, 255, 0.72) 0%,
      rgba(255, 255, 255, 0.72) 36%,
      #ffffff 50%,
      rgba(255, 255, 255, 0.72) 64%,
      rgba(255, 255, 255, 0.72) 100%
    );
    background-size: 300% 100%;
    -webkit-background-clip: text;
    background-clip: text;
    color: transparent;
    filter: drop-shadow(0 1px 2px rgba(0, 0, 0, 0.7));
    animation: think-wave 3.2s linear infinite;
  }

  :global(.light-theme) .think-label.wave {
    background: linear-gradient(
      100deg,
      #6e6e6e 0%,
      #6e6e6e 36%,
      #111111 50%,
      #6e6e6e 64%,
      #6e6e6e 100%
    );
    background-size: 300% 100%;
    -webkit-background-clip: text;
    background-clip: text;
    color: transparent;
    filter: none;
  }

  @keyframes think-wave {

    from { background-position: 150% 0; }
    to { background-position: -150% 0; }
  }

  .think-label.done {
    color: rgba(255, 255, 255, 0.78);
    text-shadow: 0 1px 2px rgba(0, 0, 0, 0.7);
  }

  :global(.light-theme) .think-label.done {
    color: var(--text-faint);
    text-shadow: none;
  }

  .think-timer {
    font-family: var(--font-mono);
    font-size: 12px;
    color: rgba(255, 255, 255, 0.68);
    font-weight: 500;
    font-variant-numeric: tabular-nums;
    text-shadow: 0 1px 2px rgba(0, 0, 0, 0.7);
  }

  :global(.light-theme) .think-timer {
    color: var(--text-faint);
    text-shadow: none;
  }

  .think-chevron {
    display: flex;
    align-items: center;
    color: rgba(255, 255, 255, 0.75);
    transition: transform 0.4s var(--ease);
    margin-left: 2px;
  }

  :global(.light-theme) .think-chevron {
    color: var(--text-faint);
  }

  .think-chevron.open {
    transform: rotate(180deg);
  }


  .think-body {
    display: grid;
    grid-template-rows: 0fr;
    opacity: 0;
    transition:
      grid-template-rows 0.5s cubic-bezier(0.16, 1, 0.3, 1),
      opacity 0.4s cubic-bezier(0.16, 1, 0.3, 1),
      margin-top 0.5s cubic-bezier(0.16, 1, 0.3, 1);
    margin-top: 0;
  }

  .think-body.open {
    display: grid;
    grid-template-rows: 1fr;
    opacity: 1;
    margin-top: 4px;
  }

  .think-clip {
    overflow: hidden;
    min-height: 0;
  }

  .think-scroll {
    max-height: 320px;
    overflow-y: auto;
    padding: 8px 12px 8px 2px;
    font-size: 13px;
    line-height: 1.62;
    color: rgba(255, 255, 255, 0.82);
    text-shadow: 0 1px 2px rgba(0, 0, 0, 0.85);
    word-break: break-word;
    overflow-wrap: anywhere;
    user-select: text;
    -webkit-user-select: text;
    cursor: text;

    -webkit-mask-image: linear-gradient(
      to bottom,
      transparent 0,
      #000 26px,
      #000 calc(100% - 26px),
      transparent 100%
    );
    mask-image: linear-gradient(
      to bottom,
      transparent 0,
      #000 26px,
      #000 calc(100% - 26px),
      transparent 100%
    );
  }

  .think-scroll :global(p) {
    margin: 0.35em 0;
    font-size: 13px;
    line-height: 1.62;
  }

  .think-scroll :global(h1),
  .think-scroll :global(h2),
  .think-scroll :global(h3),
  .think-scroll :global(h4),
  .think-scroll :global(strong) {
    font-size: 13px;
    font-weight: 650;
    margin: 0.55em 0 0.25em;
    color: rgba(255, 255, 255, 0.94);
  }

  .think-scroll :global(ul),
  .think-scroll :global(ol) {
    margin: 0.3em 0;
    padding-left: 1.2em;
  }

  .think-scroll :global(code) {
    font-size: 12px;
    padding: 1px 5px;
    border-radius: 5px;
  }

  :global(.light-theme) .think-scroll {
    color: var(--text-dim);
    text-shadow: none;
  }

  :global(.light-theme) .think-scroll :global(h1),
  :global(.light-theme) .think-scroll :global(h2),
  :global(.light-theme) .think-scroll :global(h3),
  :global(.light-theme) .think-scroll :global(h4),
  :global(.light-theme) .think-scroll :global(strong) {
    color: rgba(0, 0, 0, 0.88);
  }


  .stream-cursor {
    display: inline-block;
    width: 6px;
    height: 14px;
    margin-left: 3px;
    vertical-align: text-bottom;
    background: #ffffff;
    animation: cursor-blink 0.75s step-end infinite;
  }

  @keyframes cursor-blink {
    0%, 100% { opacity: 1; }
    50% { opacity: 0; }
  }


  .active-model-chip {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 4px 10px;
    border-radius: 999px;
    border: 1px solid var(--line-strong);
    background: rgba(255, 255, 255, 0.04);
    color: var(--text-dim);
    font-family: var(--font-mono);
    font-size: 11px;
    font-weight: 600;
    cursor: pointer;
    transition: all var(--t-fast);
    white-space: nowrap;
    margin-right: 4px;
  }

  .active-model-chip:hover {
    background: rgba(255, 255, 255, 0.1);
    color: #ffffff;
    border-color: rgba(255, 255, 255, 0.35);
  }

  .active-model-chip.active {
    background: rgba(255, 255, 255, 0.08);
    color: #ffffff;
    border-color: rgba(255, 255, 255, 0.22);
  }

  .chip-dot {
    width: 6px;
    height: 6px;
    border-radius: 50%;
    flex-shrink: 0;
  }

  .chip-dot.on {
    background: #ffffff;
    box-shadow: 0 0 6px rgba(255, 255, 255, 0.8);
  }

  .chip-dot.off {
    background: var(--text-faint);
  }

  .chip-label {
    max-width: 140px;
    overflow: hidden;
    text-overflow: ellipsis;
  }


  .input-area {
    padding: 12px 24px 24px;
    transition: transform 0.4s var(--ease), padding 0.4s var(--ease);
  }


  .input-area.docked-mode {
    position: absolute;
    left: 0;
    right: 0;
    bottom: 0;
    z-index: 5;
    padding: 10px 24px 16px;
    pointer-events: none;
  }

  .input-area.docked-mode .input-pill {
    pointer-events: auto;
    background: rgba(24, 24, 24, 0.36);
    backdrop-filter: blur(12px);
    -webkit-backdrop-filter: blur(12px);
    box-shadow: 0 12px 36px rgba(0, 0, 0, 0.32);
  }

  :global(.light-theme) .input-area.docked-mode .input-pill {
    background: rgba(240, 240, 240, 0.54);
    box-shadow: 0 12px 32px rgba(0, 0, 0, 0.1);
  }


  .attach-tray {
    display: flex;
    flex-direction: row;
    flex-wrap: wrap;
    gap: 5px;
    padding: 0 0 4px 0;
    align-items: center;
  }

  .attach-media-tile {
    position: relative;
    width: 40px;
    height: 40px;
    border-radius: 10px;
    overflow: hidden;
    background: rgba(255, 255, 255, 0.06);
    cursor: pointer;
    flex-shrink: 0;
    transition: transform 0.14s ease;
  }

  .attach-media-tile:hover {
    transform: translateY(-1px);
  }

  .attach-media-thumb {
    width: 100%;
    height: 100%;
    object-fit: cover;
    display: block;
  }

  .attach-media-fallback,
  .media-placeholder {
    width: 100%;
    height: 100%;
    display: flex;
    align-items: center;
    justify-content: center;
    color: #a1a1aa;
  }

  .media-play-badge {
    position: absolute;
    left: 50%;
    top: 50%;
    transform: translate(-50%, -50%);
    width: 20px;
    height: 20px;
    border-radius: 999px;
    background: rgba(0, 0, 0, 0.62);
    color: #fff;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    pointer-events: none;
  }

  .attach-tile-remove {
    position: absolute;
    top: 3px;
    right: 3px;
    width: 16px;
    height: 16px;
    border-radius: 50%;
    border: none;
    padding: 0;
    background: rgba(0, 0, 0, 0.72);
    color: #fff;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    cursor: pointer;
    opacity: 0;
    transform: scale(0.8);
    transition: opacity 0.14s ease, transform 0.14s ease, background 0.14s ease;
  }

  .attach-media-tile:hover .attach-tile-remove,
  .attach-media-tile:focus-within .attach-tile-remove {
    opacity: 1;
    transform: scale(1);
  }

  .attach-tile-remove:hover {
    background: rgba(0, 0, 0, 0.92);
  }

  .attach-chip {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    height: 24px;
    padding: 0 7px 0 8px;
    border-radius: 9999px;
    background: rgba(255, 255, 255, 0.08);
    border: none;
    cursor: pointer;
    transition: background 0.14s ease, transform 0.1s ease;
    user-select: none;
    max-width: 200px;
  }

  .attach-chip:hover {
    background: rgba(255, 255, 255, 0.13);
  }

  :global(.light-theme) .attach-chip {
    background: rgba(0, 0, 0, 0.06);
  }

  :global(.light-theme) .attach-chip:hover {
    background: rgba(0, 0, 0, 0.1);
  }

  .attach-chip-icon {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 16px;
    height: 16px;
    color: #a1a1aa;
    flex-shrink: 0;
  }

  .attach-chip-name {
    font-size: 11.5px;
    font-weight: 500;
    color: #f0f0f0;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    line-height: 1;
  }

  :global(.light-theme) .attach-chip-name {
    color: #18181b;
  }

  .attach-chip-remove {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 14px;
    height: 14px;
    border-radius: 50%;
    background: transparent;
    border: none;
    color: #888888;
    cursor: pointer;
    padding: 0;
    margin-left: 1px;
    flex-shrink: 0;
    transition: background 0.12s ease, color 0.12s ease;
  }

  .attach-chip-remove:hover {
    background: rgba(255, 255, 255, 0.18);
    color: #ffffff;
  }

  :global(.light-theme) .attach-chip-remove:hover {
    background: rgba(0, 0, 0, 0.12);
    color: #111111;
  }


  .image-preview-overlay {
    position: fixed;
    inset: 0;
    z-index: 99999;
    background: rgba(0, 0, 0, 0.88);
    backdrop-filter: blur(16px);
    -webkit-backdrop-filter: blur(16px);
    border-radius: var(--win-radius, 14px);
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 24px;
    user-select: none;
  }

  .image-preview-stage {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    max-width: 100%;
    max-height: 100%;
    animation: previewZoomIn 0.22s cubic-bezier(0.16, 1, 0.3, 1) forwards;
  }

  @keyframes previewZoomIn {
    from {
      opacity: 0;
      transform: scale(0.92);
    }
    to {
      opacity: 1;
      transform: scale(1);
    }
  }

  .image-preview-viewport {
    display: flex;
    align-items: center;
    justify-content: center;
    max-width: 88vw;
    max-height: 76vh;
    overflow: hidden;
  }

  .image-preview-img {
    max-width: 86vw;
    max-height: 76vh;
    object-fit: contain;
    border-radius: 14px;
    box-shadow: 0 24px 70px rgba(0, 0, 0, 0.95), 0 0 1px rgba(255, 255, 255, 0.15);
    transition: transform 0.28s cubic-bezier(0.2, 0.8, 0.25, 1);
    transform-origin: center center;
  }


  .image-preview-bar {
    margin-top: 18px;
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 5px 12px;
    border-radius: 9999px;
    background: rgba(38, 38, 38, 0.94);
    backdrop-filter: blur(20px);
    -webkit-backdrop-filter: blur(20px);
    border: none;
    box-shadow: 0 14px 40px rgba(0, 0, 0, 0.75);
  }

  .preview-action-btn {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 32px;
    height: 32px;
    border-radius: 50%;
    background: transparent;
    border: none;
    color: #cfcfcf;
    cursor: pointer;
    padding: 0;
    transition: background 0.15s ease, color 0.15s ease, transform 0.1s ease, opacity 0.15s ease;
  }

  .preview-action-btn:hover:not(:disabled) {
    background: rgba(255, 255, 255, 0.12);
    color: #ffffff;
  }

  .preview-action-btn:disabled {
    opacity: 0.35;
    cursor: not-allowed;
  }

  .preview-action-btn:active:not(:disabled) {
    transform: scale(0.92);
  }

  .preview-btn-icon {
    display: inline-flex;
    align-items: center;
    justify-content: center;
  }


  .preview-btn-zoom:hover:not(:disabled) .preview-btn-icon > :global(svg) {
    animation: previewZoomPulse 0.45s cubic-bezier(0.25, 1, 0.5, 1);
    transform-origin: center center;
  }

  @keyframes previewZoomPulse {
    0% { transform: scale(1); }
    40% { transform: scale(1.18); }
    70% { transform: scale(0.95); }
    100% { transform: scale(1); }
  }

  .preview-btn-close:hover .preview-btn-icon > :global(svg) {
    animation: previewCloseSpin 0.55s cubic-bezier(0.25, 1, 0.5, 1);
    transform-origin: center center;
  }

  @keyframes previewCloseSpin {
    0% { transform: rotate(0deg) scale(1); }
    45% { transform: rotate(95deg) scale(1.15); }
    75% { transform: rotate(88deg) scale(0.96); }
    100% { transform: rotate(90deg) scale(1); }
  }

  .preview-bar-div {
    width: 1px;
    height: 16px;
    background: rgba(255, 255, 255, 0.12);
  }


  .msg-sources {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    margin-top: 8px;
    max-width: 100%;
    font-family: var(--font-mono);
    font-size: 10.5px;
    color: var(--text-faint);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .msg-sources :global(svg) {
    flex-shrink: 0;
  }

  .input-pill {
    max-width: 780px;
    margin: 0 auto;
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 8px 10px 8px 8px;
    border-radius: 26px;
    border: none;
    background: var(--bg-input);
    transition: box-shadow var(--t-fast), transform var(--t-fast);
  }

  .input-pill:focus-within {
    outline: none;
    box-shadow: none;
  }


  .input-pill.zcode {
    position: relative;
    flex-direction: column;
    align-items: stretch;
    gap: 0;
    padding: 8px 12px 7px;
    background: rgba(24, 24, 24, 0.26);
    backdrop-filter: blur(10px);
    -webkit-backdrop-filter: blur(10px);
    border: none;
    border-radius: 26px;
    min-height: 60px;
    transition: background 0.3s ease;
  }

  .input-pill.zcode.has-attachments .input-textarea {
    min-height: 26px;
    padding: 2px 2px 4px;
  }

  .input-pill.zcode.has-attachments .input-bottom {
    margin-top: 4px;
  }

  :global(.light-theme) .input-pill.zcode {
    background: rgba(240, 240, 240, 0.48);
    backdrop-filter: blur(10px);
    -webkit-backdrop-filter: blur(10px);
  }

  .input-pill.zcode:focus-within {
    outline: none;
    box-shadow: none;
  }

  .ta-stage {
    position: relative;
    width: 100%;
    display: flex;
    flex-direction: column;
  }

  .ta-sizer {
    position: absolute;
    top: 0;
    left: 0;
    width: 100%;
    box-sizing: border-box;
    padding: 4px 2px 6px;
    font-family: var(--font-sans);
    font-size: 14px;
    line-height: 1.5;
    white-space: pre-wrap;
    overflow-wrap: break-word;
    word-break: break-word;
    visibility: hidden;
    pointer-events: none;
    z-index: -1;
  }

  .ta-sizer.is-dictating {
    padding-right: 54px;
  }

  .input-pill.zcode .input-textarea {
    flex: 0 0 auto;
    width: 100%;
    min-height: 34px;
    max-height: 220px;
    padding: 4px 2px 6px;
    font-size: 14px;
    line-height: 1.5;
    box-sizing: border-box;
    overflow-y: hidden;
    transition: height 220ms cubic-bezier(0.22, 1, 0.36, 1);
    color: #ffffff;
  }

  .input-pill.zcode .input-textarea.can-scroll {
    overflow-y: auto;
  }

  .input-pill.zcode .input-textarea.is-dictating,
  :global(.light-theme) .input-pill.zcode .input-textarea.is-dictating {
    color: transparent !important;
    caret-color: transparent !important;
    padding: 4px 54px 6px 2px;
  }

  .input-pill.zcode .input-textarea.is-dictating::placeholder,
  :global(.light-theme) .input-pill.zcode .input-textarea.is-dictating::placeholder {
    color: transparent !important;
    text-shadow: none !important;
  }

  .input-pill.zcode .input-textarea::placeholder {
    color: rgba(255, 255, 255, 0.70);
    opacity: 1;
    text-shadow: 0 1px 2px rgba(0, 0, 0, 0.4);
  }

  :global(.light-theme) .input-pill.zcode .input-textarea {
    color: #111111;
  }

  :global(.light-theme) .input-pill.zcode .input-textarea::placeholder {
    color: rgba(0, 0, 0, 0.60);
    opacity: 1;
    text-shadow: none;
  }

  .input-pill.zcode .attach-btn {
    color: rgba(255, 255, 255, 0.85);
    background: transparent;
    filter: drop-shadow(0 1px 2px rgba(0, 0, 0, 0.4));
    border-radius: 50% !important;
    width: 32px;
    height: 32px;
    min-width: 32px;
    padding: 0;
    border: none !important;
    outline: none !important;
  }

  .input-pill.zcode .attach-btn:hover {
    color: #ffffff;
    background: rgba(255, 255, 255, 0.12);
    filter: drop-shadow(0 1px 3px rgba(0, 0, 0, 0.5));
  }

  :global(.light-theme) .input-pill.zcode .attach-btn {
    color: rgba(0, 0, 0, 0.75);
    filter: none;
  }

  :global(.light-theme) .input-pill.zcode .attach-btn:hover {
    color: #000000;
    background: rgba(0, 0, 0, 0.08);
    filter: none;
  }

  .input-bottom {
    position: relative;
    z-index: 20;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    margin-top: 6px;
  }

  .input-left,
  .input-right {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .input-right {
    position: relative;
    z-index: 5;
  }

  .input-left {
    transition: opacity 380ms cubic-bezier(0.22, 1, 0.36, 1);
  }

  .input-left.is-dictating {
    opacity: 0.34;
    pointer-events: auto;
  }


  .plus-rotor {
    display: inline-flex;
  }


  .attach-wrap {
    position: relative;
    display: inline-flex;
    align-items: center;
  }

  :global(.plus-popover-menu) {
    position: absolute;
    left: -12px;
    width: 188px;
    z-index: 150;
  }

  :global(.plus-popover-menu.open-down) {
    top: calc(100% + 9px);
    bottom: auto;
  }

  :global(.plus-popover-menu.open-up) {
    bottom: calc(100% + 9px);
    top: auto;
  }

  .plus-menu-btn {
    display: flex;
    align-items: center;
    gap: 8px;
    width: 100%;
    padding: 7px 9px;
    border-radius: 15px;
    background: transparent;
    border: none !important;
    outline: none !important;
    color: #e5e5e5;
    font-family: var(--font-sans);
    font-size: 12.5px;
    font-weight: 500;
    text-align: left;
    cursor: pointer;
    transition: color 0.14s ease;
  }

  .plus-menu-btn:hover {
    color: #ffffff;
  }

  .plus-menu-btn.active-item {
    color: #60a5fa;
  }

  .plus-menu-btn.disabled-item {
    opacity: 0.42;
    cursor: not-allowed;
  }

  .plus-menu-btn.disabled-item:hover {
    color: #e5e5e5;
  }

  .popover-item-hint {
    font-size: 10.5px;
    color: rgba(255, 255, 255, 0.5);
    margin-left: auto;
  }

  .plus-menu-label {
    flex: 1;
    white-space: nowrap;
    line-height: 1.2;
  }

  .popover-icon-box {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 18px;
    height: 18px;
    color: #9e9e9e;
    flex-shrink: 0;
    transition: color 0.14s ease;
  }

  .plus-menu-btn:hover .popover-icon-box {
    color: #ffffff;
  }

  .plus-menu-btn.active-item .popover-icon-box {
    color: #60a5fa;
  }

  .popover-item-check {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    color: #60a5fa;
    margin-left: auto;
  }


  .clip-anim-box {
    transform-origin: 50% 50%;
    transition: transform 0.2s ease;
  }

  .plus-menu-btn:hover .clip-anim-box {
    animation: clipAttachSnap 0.82s cubic-bezier(0.25, 1, 0.5, 1);
  }

  @keyframes clipAttachSnap {
    0% {
      transform: translateY(0) rotate(0deg) scale(1);
    }
    28% {
      transform: translateY(-2.5px) rotate(-18deg) scale(1.1);
    }
    58% {
      transform: translateY(0.5px) rotate(4deg) scale(0.97);
    }
    78% {
      transform: translateY(-0.5px) rotate(-1.5deg) scale(1.02);
    }
    100% {
      transform: translateY(0) rotate(0deg) scale(1);
    }
  }


  .globe-anim-box {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    transform-origin: center center;
    transition: transform 0.2s ease;
  }

  .plus-menu-btn:hover .globe-anim-box > :global(svg) {
    animation: globeCleanSpin 0.92s cubic-bezier(0.2, 0.8, 0.25, 1);
  }

  @keyframes globeCleanSpin {
    0% {
      transform: rotate(0deg);
    }
    40% {
      transform: rotate(140deg);
    }
    75% {
      transform: rotate(280deg);
    }
    100% {
      transform: rotate(360deg);
    }
  }


  .ta-backdrop {
    position: absolute;
    top: 0;
    left: 0;
    width: 100%;
    padding: 4px 2px 6px;
    font-family: var(--font-sans);
    font-size: 14px;
    line-height: 1.5;
    color: #ffffff;
    white-space: pre-wrap;
    overflow-wrap: break-word;
    word-break: break-word;
    overflow: hidden;
    pointer-events: none;
    box-sizing: border-box;
    z-index: 0;
  }

  :global(.light-theme) .ta-backdrop {
    color: #111111;
  }

  .input-pill.zcode .input-textarea {
    position: relative;
    z-index: 1;
  }

  .input-pill.zcode .input-textarea.has-search-tokens,
  :global(.light-theme) .input-pill.zcode .input-textarea.has-search-tokens {
    color: transparent;
    caret-color: #ffffff;
  }

  :global(.light-theme) .input-pill.zcode .input-textarea.has-search-tokens {
    caret-color: #111111;
  }

  .input-pill.zcode .input-textarea.has-search-tokens::selection {
    background: rgba(139, 155, 255, 0.32);
    color: transparent;
  }

  .input-pill.zcode .input-textarea.token-hover {
    cursor: pointer;
  }

  .search-token-pill {
    display: inline;
    color: #93c5fd;
    background: transparent;
    border-radius: 7px;
    padding: 1px 5px;
    margin: 0 -5px;
    box-decoration-break: clone;
    -webkit-box-decoration-break: clone;
    box-shadow: none;
    transition:
      background-color 240ms cubic-bezier(0.22, 1, 0.36, 1),
      color 280ms cubic-bezier(0.22, 1, 0.36, 1);
    animation: searchTokenIn 240ms cubic-bezier(0.22, 1, 0.36, 1) both;
  }

  .search-token-pill.hovered {
    background: rgba(147, 197, 253, 0.16);
    color: #bae6fd;
  }

  .search-token-pill.dissolving {
    background: transparent;
    color: #ffffff;
  }

  .sent-search-tag {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    color: #93c5fd;
    font-weight: 560;
    vertical-align: baseline;
  }

  .sent-search-tag :global(svg) {
    flex-shrink: 0;
    transform: translateY(1px);
  }

  :global(.light-theme) .sent-search-tag {
    color: #2563eb;
  }

  :global(.light-theme) .search-token-pill {
    color: #2563eb;
    background: transparent;
  }

  :global(.light-theme) .search-token-pill.hovered {
    background: rgba(37, 99, 235, 0.12);
    color: #1d4ed8;
  }

  :global(.light-theme) .search-token-pill.dissolving {
    background: transparent;
    color: #111111;
  }

  @keyframes searchTokenIn {
    0% {
      opacity: 0.35;
    }
    100% {
      opacity: 1;
    }
  }

  .select-model-btn {
    background: none;
    border: none;
    color: #fff;
    font-size: 13px;
    font-weight: 500;
    cursor: pointer;
    padding: 5px 8px;
    border-radius: 8px;
    transform: translate(-6px, 1px);
    transition: background var(--t-fast), color var(--t-fast), transform var(--t-fast);
  }

  .select-model-btn:hover {
    background: rgba(255, 255, 255, 0.06);
  }

  .input-textarea {
    border: none;
    background: none;
    color: var(--text);
    font-family: var(--font-sans);
    font-size: 14px;
    line-height: 1.5;
    resize: none;
    outline: none;
    min-height: 24px;
    padding: 6px 6px;
  }

  .input-textarea::placeholder {
    color: var(--text-faint);
  }

  .icon-btn.send {
    background: rgba(255, 255, 255, 0.14);
    color: rgba(255, 255, 255, 0.42);
    border-radius: 50%;
    width: 34px;
    height: 34px;
    min-width: 34px;
    padding: 0;
    display: flex;
    align-items: center;
    justify-content: center;
    cursor: default;
    position: relative;
    overflow: hidden;
    transform: scale(0.92);
    box-shadow: 0 0 0 0 rgba(255, 255, 255, 0);
    transition:
      background-color 580ms cubic-bezier(0.22, 1, 0.36, 1),
      color 580ms cubic-bezier(0.22, 1, 0.36, 1),
      box-shadow 620ms cubic-bezier(0.22, 1, 0.36, 1),
      transform 520ms cubic-bezier(0.34, 1.45, 0.5, 1);
  }

  :global(.light-theme) .icon-btn.send {
    background: rgba(0, 0, 0, 0.10);
    color: rgba(0, 0, 0, 0.36);
  }

  .icon-btn.send:disabled {
    opacity: 1;
    cursor: default;
    pointer-events: none;
  }

  .icon-btn.send.ready {
    background: #ffffff;
    color: #000000;
    cursor: pointer;
    transform: scale(1);
    box-shadow: 0 2px 14px rgba(255, 255, 255, 0.22);
  }

  :global(.light-theme) .icon-btn.send.ready {
    background: #121212;
    color: #ffffff;
    box-shadow: 0 2px 14px rgba(0, 0, 0, 0.18);
  }

  .icon-btn.send.ready:hover:not(:disabled) {
    box-shadow: 0 0 18px rgba(255, 255, 255, 0.38);
    transform: scale(1.06);
  }

  :global(.light-theme) .icon-btn.send.ready:hover:not(:disabled) {
    box-shadow: 0 0 16px rgba(0, 0, 0, 0.28);
    transform: scale(1.06);
  }

  .icon-btn.send.ready:active:not(:disabled) {
    transform: scale(0.95);
  }


  .stats-actions-row {
    display: flex;
    align-items: center;
    gap: 6px;
    flex-wrap: wrap;


    height: 23px;
    margin-top: 0px;
    margin-left: -2px;
  }

  .attempt-switcher {
    display: inline-flex;
    align-items: center;
    gap: 3px;
    margin-top: -2px;
  }

  .attempt-arrow {
    width: 16px;
    height: 16px;
    display: flex;
    align-items: center;
    justify-content: center;
    border: none;
    background: none;
    color: var(--chat-text-dim, rgba(255, 255, 255, 0.72));
    filter: var(--chat-icon-shadow, drop-shadow(0 1px 2px rgba(0, 0, 0, 0.75)));
    cursor: pointer;
    transition: color var(--t-fast), opacity var(--t-fast);
    padding: 0;
  }

  .attempt-arrow:hover:not(:disabled) { color: var(--chat-text, #ffffff); }
  .attempt-arrow:disabled { opacity: 0.28; cursor: default; }

  .attempt-arrow.next { transform: rotate(-90deg); }
  .attempt-arrow:not(.next) { transform: rotate(90deg); }

  .attempt-label {
    font-family: var(--font-mono);
    font-size: 12px;
    font-weight: 600;
    color: var(--chat-text, #ffffff);
    text-shadow: var(--chat-text-shadow, none);
    min-width: 28px;
    text-align: center;
    font-variant-numeric: tabular-nums;
  }

  .inline-action {
    width: 24px;
    height: 24px;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    padding: 0;
    border: none !important;
    outline: none !important;
    border-radius: 7px;
    background: transparent;
    color: var(--chat-text-dim, rgba(255, 255, 255, 0.82));
    filter: var(--chat-icon-shadow, drop-shadow(0 1px 2px rgba(0, 0, 0, 0.75)));
    cursor: pointer;
    margin-top: -2px;
    transition:
      color 0.16s ease,
      background-color 0.16s ease;
  }

  .inline-action:hover {
    color: var(--chat-text, #ffffff);
    background: var(--chat-action-hover-bg, rgba(255, 255, 255, 0.09));
  }

  .inline-action:not(.jelly-drop):active {
    transform: scale(0.92);
    transition: transform 0.1s ease;
  }

  .inline-action.spinning {
    animation: regen-spin 320ms cubic-bezier(0.55, 0, 0.85, 0.36) both;
  }

  @keyframes regen-spin {
    from { transform: rotate(0deg) scale(1); }
    to { transform: rotate(90deg) scale(0.96); }
  }


  .jelly-drop {
    animation-name: jelly-drop;
    animation-duration: 680ms;
    animation-timing-function: cubic-bezier(0.22, 1, 0.36, 1);
    animation-fill-mode: both;
  }

  @keyframes jelly-drop {
    0% { opacity: 0; transform: translateY(-6px) scale(0.84); filter: blur(1.5px); }
    60% { opacity: 1; transform: translateY(1px) scale(1.02); filter: blur(0); }
    100% { opacity: 1; transform: translateY(0) scale(1); filter: blur(0); }
  }


  .copy-icon-wrap {
    position: relative;
    width: 16px;
    height: 16px;
    display: block;
  }

  .icon-copy,
  .icon-check {
    position: absolute;
    inset: 0;
    display: flex;
    align-items: center;
    justify-content: center;
    transition:
      opacity 460ms var(--ease),
      transform 560ms cubic-bezier(0.34, 1.56, 0.64, 1);
  }

  .icon-copy { opacity: 1; transform: scale(1) rotate(0deg); }
  .icon-check { opacity: 0; transform: scale(0.45) rotate(-14deg); }

  .copy-icon-wrap.copied .icon-copy { opacity: 0; transform: scale(0.45) rotate(14deg); }
  .copy-icon-wrap.copied .icon-check { opacity: 1; transform: scale(1) rotate(0deg); color: var(--chat-text, #fff); }


  .assistant-wrapper.fading {
    opacity: 0;
    transform: translateY(-8px) scale(0.985);
    filter: blur(1px);
    transition: opacity 420ms var(--ease), transform 420ms var(--ease), filter 420ms var(--ease);
    pointer-events: none;
  }

  .assistant-wrapper:not(.fading) {
    transition: opacity 320ms var(--ease), transform 320ms var(--ease);
  }

  .assistant-wrapper.switching .assistant-answer,
  .assistant-wrapper.switching .think-body {
    opacity: 0.35;
    transition: opacity 140ms var(--ease);
  }


  .docked-composer-wrap {
    position: relative;
    max-width: 780px;
    width: 100%;
    margin: 0 auto;
    pointer-events: none;
  }

  .docked-composer-wrap .input-pill {
    max-width: 100%;
    margin: 0;
  }

  :global(.main-content.morph-to-code) .docked-composer-wrap {
    max-width: 920px;
    transition: max-width 0.85s cubic-bezier(0.34, 1.58, 0.5, 1) 0.45s;
  }

  .scroll-bottom-btn {
    position: absolute;
    right: 12px;
    bottom: calc(100% + 10px);
    z-index: 6;
    width: 34px;
    height: 34px;
    border-radius: 50%;
    border: none;
    outline: none;
    background: rgba(24, 24, 24, 0.36);
    backdrop-filter: blur(12px);
    -webkit-backdrop-filter: blur(12px);
    color: rgba(255, 255, 255, 0.92);
    box-shadow: 0 12px 36px rgba(0, 0, 0, 0.32);
    display: flex;
    align-items: center;
    justify-content: center;
    cursor: pointer;
    padding: 0;
    overflow: hidden;
    pointer-events: auto;
    transition:
      background-color 180ms cubic-bezier(0.22, 1, 0.36, 1),
      color 180ms ease,
      transform 200ms cubic-bezier(0.34, 1.45, 0.5, 1),
      box-shadow 220ms ease;
  }

  .scroll-bottom-btn:hover:not(.launching) {
    background: rgba(34, 34, 34, 0.52);
    color: #ffffff;
    transform: translateY(-1.5px) scale(1.06);
    box-shadow: 0 14px 36px rgba(0, 0, 0, 0.38);
  }

  .scroll-bottom-btn:active:not(.launching) {
    transform: scale(0.94);
  }

  .scroll-bottom-btn.launching {
    pointer-events: none;
  }

  :global(.light-theme) .scroll-bottom-btn {
    background: rgba(240, 240, 240, 0.54);
    border: none;
    color: #121212;
    box-shadow: 0 12px 32px rgba(0, 0, 0, 0.1);
  }

  :global(.light-theme) .scroll-bottom-btn:hover:not(.launching) {
    background: rgba(248, 248, 248, 0.72);
    color: #000000;
  }

  .scroll-bottom-morph {
    position: relative;
    width: 100%;
    height: 100%;
    display: flex;
    align-items: center;
    justify-content: center;
  }


  .send-morph {
    position: relative;
    width: 100%;
    height: 100%;
    display: block;
  }

  .morph-arrow,
  .morph-stop {
    position: absolute;
    inset: 0;
    display: flex;
    align-items: center;
    justify-content: center;
    line-height: 0;
  }

  .morph-arrow {
    transition: opacity 280ms var(--ease);
  }

  .morph-arrow :global(svg) {
    display: block;
  }

  .morph-arrow.hidden {
    pointer-events: none;
  }

  .morph-stop {
    opacity: 0;
    transform: scale(0.35);
    pointer-events: none;
    transition:
      opacity 220ms ease,
      transform 260ms cubic-bezier(0.22, 1, 0.36, 1);
  }

  .morph-stop.visible {
    opacity: 1;
    transform: none;
    pointer-events: auto;
  }

  .stop-shape {
    width: 12px;
    height: 12px;
    background: #000;
    border-radius: 4px;
  }

  :global(.light-theme) .icon-btn.send.generating .stop-shape {
    background: #ffffff;
  }

  .icon-btn.send.generating .stop-shape {
    animation:
      stop-dot-to-square 430ms cubic-bezier(0.22, 1, 0.36, 1) 540ms both,
      stop-loop 2.2s cubic-bezier(0.45, 0, 0.55, 1) 970ms infinite;
  }

  @keyframes stop-dot-to-square {
    0% {
      opacity: 0;
      transform: scale(0.15);
      border-radius: 50%;
    }
    36% {
      opacity: 1;
      transform: scale(0.42);
      border-radius: 50%;
    }
    78% {
      opacity: 1;
      transform: scale(1.07);
      border-radius: 4px;
    }
    100% {
      opacity: 1;
      transform: scale(1);
      border-radius: 4px;
    }
  }

  @keyframes stop-loop {
    0% { border-radius: 4px; transform: rotate(0deg) scale(1); }
    16% { border-radius: 50%; transform: rotate(0deg) scale(1); }
    30% { border-radius: 4px; transform: rotate(0deg) scale(1); }

    46% { border-radius: 4px; transform: rotate(90deg) scale(1.06); }

    62% { border-radius: 4px; transform: rotate(0deg) scale(0.97); }
    78% { border-radius: 50%; transform: rotate(0deg) scale(1); }
    100% { border-radius: 4px; transform: rotate(0deg) scale(1); }
  }


  .icon-btn.send:not(.generating) .stop-shape {
    animation: none;
    transform: scale(0.55);
    opacity: 0;
    transition: transform 280ms var(--ease), opacity 220ms var(--ease);
  }


  .stopped-info {
    display: inline-flex;
    align-items: center;
    gap: 7px;
    margin-top: 10px;
    padding-left: 2px;
    color: #8a8a8a;
    font-style: italic;
    font-size: 12.5px;
    line-height: 1.4;
  }

  .stopped-icon {
    color: #8a8a8a;
    display: flex;
  }

  .stopped-text {
    white-space: pre-wrap;
    font-style: italic;
    color: #8a8a8a;
  }
</style>
