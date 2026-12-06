<script lang="ts">
  import { onMount, onDestroy, tick } from 'svelte';
  import { fade, fly } from 'svelte/transition';
  import { flip } from 'svelte/animate';
  import { cubicOut } from 'svelte/easing';
  import { chatStore, activeConversation, isGenerating } from '$lib/stores/chat';
  import { appConfig, cloudModel, webSearchConfig, loadWebSearchConfig } from '$lib/stores/config';
  import { engine, loadedCtx, refreshLibrary, models, startModel, stopModel } from '$lib/stores/engine';
  import ModelSelect from '$lib/components/ModelSelect.svelte';
  import Markdown from '$lib/components/Markdown.svelte';
  import Icon from '$lib/components/Icon.svelte';
  import SmillsLogo from '$lib/components/SmillsLogo.svelte';
  import PopoverTray from '$lib/components/PopoverTray.svelte';
  import PixelText from '$lib/components/PixelText.svelte';
  import ResponseStats from '$lib/components/ResponseStats.svelte';
  import WebSearch from '$lib/components/WebSearch.svelte';
  import WebFetch from '$lib/components/WebFetch.svelte';
  import FileWritePanel from '$lib/components/FileWritePanel.svelte';
  import CalculatorBlock from '$lib/components/CalculatorBlock.svelte';
  import { splitThink, prepareStreamingSource } from '$lib/markdown';
  import {
    type SearchToken,
    insertSearchToken,
    reconcileSearchTokens,
    removeSearchToken,
    buildBackdropSegments,
    getTrimmedSearchRanges,
    buildSentMessageSegments,
  } from '$lib/searchToken';
  import type {
    ChatMessage,
    StreamTokenEvent,
    StreamStats,
    RealStats,
    GgufModel,
    ThinkingBlock,
    FileWriteRun,
    WebSearchRun,
    WebFetchRun,
    CalculatorRun,
  } from '$lib/types';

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
  let currentPhrase = $state('Wait, this runs without internet?!');
  let heroPhraseTimer: ReturnType<typeof setInterval> | null = null;
  let phraseExiting = $state(false);

  function shufflePhrases(arr: string[]) {
    const copy = [...arr];
    for (let i = copy.length - 1; i > 0; i--) {
      const j = Math.floor(Math.random() * (i + 1));
      [copy[i], copy[j]] = [copy[j], copy[i]];
    }
    return copy;
  }

  function advanceHeroPhrase() {
    phraseExiting = true;
    setTimeout(() => {
      if (phraseQueue.length === 0) {
        phraseQueue = shufflePhrases(HERO_PHRASES);
      }
      currentPhrase = phraseQueue.shift() || HERO_PHRASES[0];
      phraseExiting = false;
    }, 450);
  }

  function initHeroPhrases() {
    phraseQueue = shufflePhrases(HERO_PHRASES);
    currentPhrase = phraseQueue.shift() || "Wait, this runs without internet?!";
    phraseExiting = false;
    if (heroPhraseTimer) clearInterval(heroPhraseTimer);
    heroPhraseTimer = setInterval(advanceHeroPhrase, 5500);
  }

  let inputText = $state('');
  let textareaEl = $state<HTMLTextAreaElement>();
  let stageEl = $state<HTMLDivElement>();
  let messagesEl = $state<HTMLDivElement>();
  let errorNotice = $state('');

  let animState = $state<'entering' | 'idle' | 'exiting' | 'continue-drop'>('entering');
  let openedAt = $state(Date.now());

  let plusMenuOpen = $state(false);
  let searchTokens = $state<SearchToken[]>([]);
  let nextSearchTokenId = 1;
  let prevInputText = '';
  let savedCursorPos = $state<number | null>(null);
  let hoveredSearchTokenId = $state<number | null>(null);
  let backdropEl = $state<HTMLDivElement | null>(null);
  let fileInput = $state<HTMLInputElement>();

  const hasActiveSearchToken = $derived(searchTokens.some(t => !t.dissolving));
  const webSearchActive = $derived(hasActiveSearchToken);
  const backdropSegments = $derived(buildBackdropSegments(inputText, searchTokens));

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

  function togglePlusMenu(e: MouseEvent) {
    e.stopPropagation();
    if (!plusMenuOpen) {
      savedCursorPos = textareaEl?.selectionStart ?? inputText.length;
    }
    plusMenuOpen = !plusMenuOpen;
  }

  async function handleToggleWebSearch() {
    if (!$webSearchConfig.enabled) return;
    plusMenuOpen = false;
    const pos = savedCursorPos ?? textareaEl?.selectionStart ?? inputText.length;
    savedCursorPos = null;
    const res = insertSearchToken(inputText, pos, searchTokens, nextSearchTokenId++);
    inputText = res.text;
    prevInputText = res.text;
    searchTokens = res.tokens;
    await tick();
    autoResize();
    if (textareaEl) {
      textareaEl.focus();
      textareaEl.setSelectionRange(res.caretPos, res.caretPos);
    }
  }

  function handleSpotlightInput() {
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
    autoResize();
  }

  function syncBackdropScroll() {
    if (backdropEl && textareaEl) {
      backdropEl.scrollTop = textareaEl.scrollTop;
    }
  }

  function findHitSearchTokenId(e: MouseEvent): number | null {
    if (!backdropEl || searchTokens.length === 0) return null;
    const pills = backdropEl.querySelectorAll<HTMLElement>('[data-search-token-id]');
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

  function handleSpotlightMouseMove(e: MouseEvent) {
    hoveredSearchTokenId = findHitSearchTokenId(e);
  }

  async function handleSpotlightClick(e: MouseEvent) {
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
    autoResize();
    if (textareaEl) {
      textareaEl.focus();
      textareaEl.setSelectionRange(res.caretPos, res.caretPos);
    }
  }

  let reasoningOpen = $state<Record<string, boolean>>({});
  let thinkingDur = $state<Record<string, number>>({});
  let thinkingStart = $state<Record<string, number>>({});
  let liveTokens = $state<Record<string, number>>({});
  let firstTokenTs = $state<Record<string, number>>({});
  let nowTick = $state(Date.now());
  let ticker: ReturnType<typeof setInterval> | null = null;

  let invokeFn: ((cmd: string, args?: Record<string, unknown>) => Promise<unknown>) | null = null;
  let activeListeners: (() => void)[] = [];
  let resizeObserver: ResizeObserver | null = null;

  const canSend = $derived(inputText.trim().length > 0);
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

  const CIRC = 2 * Math.PI * 9;
  const contextPct = $derived.by(() => {
    const lim = $loadedCtx || 8192;
    if (!lim) return 0;
    const tokens = $activeConversation?.messages?.reduce((acc, m) => acc + (m.content?.length || 0) / 4, 0) || 0;
    return Math.min(100, Math.round((tokens / lim) * 100));
  });

  function usingCloud(): boolean {
    return Boolean($cloudModel);
  }

  function autoResize() {
    if (!textareaEl) return;
    textareaEl.style.height = 'auto';
    textareaEl.style.height = Math.min(160, Math.max(22, textareaEl.scrollHeight)) + 'px';
  }

  let lastReportedHeight = 0;
  function updateWindowHeight() {
    if (!stageEl || !invokeFn) return;
    const rect = stageEl.getBoundingClientRect();
    const needed = Math.ceil(rect.height + 24);
    const clamped = Math.min(940, Math.max(720, needed));

    if (Math.abs(clamped - lastReportedHeight) > 4) {
      lastReportedHeight = clamped;
      invokeFn('spotlight_resize', { width: 440, height: clamped }).catch(() => {});
    }
  }

  let activeDropdown = $state<'chats' | 'models' | null>(null);
  let closeDropdownTimer: ReturnType<typeof setTimeout> | null = null;
  let isPinnedOpen = $state(false);

  let searchQuery = $state('');
  let chatListEl = $state<HTMLDivElement | null>(null);
  let chatCanScrollTop = $state(false);
  let chatCanScrollBottom = $state(false);

  let modelListEl = $state<HTMLDivElement | null>(null);
  let modelCanScrollTop = $state(false);
  let modelCanScrollBottom = $state(false);
  let busyModelFile = $state<string | null>(null);

  const listModels = $derived($models ?? []);

  const filteredChats = $derived.by(() => {
    const convos = $chatStore.conversations.filter(c => c.messages && c.messages.length > 0);
    const q = searchQuery.trim().toLowerCase();
    if (!q) return convos;
    return convos.filter(c => {
      const titleMatch = (c.title || '').toLowerCase().includes(q);
      const msgMatch = c.messages?.some(m => typeof m.content === 'string' && m.content.toLowerCase().includes(q));
      return titleMatch || msgMatch;
    });
  });

  function checkChatScrollFades() {
    if (!chatListEl) return;
    const { scrollTop, scrollHeight, clientHeight } = chatListEl;
    chatCanScrollTop = scrollTop > 4;
    chatCanScrollBottom = scrollHeight - scrollTop - clientHeight > 4;
  }

  function checkModelScrollFades() {
    if (!modelListEl) return;
    const { scrollTop, scrollHeight, clientHeight } = modelListEl;
    modelCanScrollTop = scrollTop > 4;
    modelCanScrollBottom = scrollHeight - scrollTop - clientHeight > 4;
  }

  function openDropdown(type: 'chats' | 'models') {
    if (closeDropdownTimer) {
      clearTimeout(closeDropdownTimer);
      closeDropdownTimer = null;
    }
    chatStore.reloadFromStorage();
    refreshLibrary();
    activeDropdown = type;
    tick().then(() => {
      if (type === 'chats') checkChatScrollFades();
      if (type === 'models') checkModelScrollFades();
    });
  }

  function onButtonMouseEnter(type: 'chats' | 'models') {
    openDropdown(type);
  }

  function onMouseLeaveWithDelay() {
    if (isPinnedOpen) return;
    if (closeDropdownTimer) clearTimeout(closeDropdownTimer);
    closeDropdownTimer = setTimeout(() => {
      activeDropdown = null;
      isPinnedOpen = false;
    }, 240);
  }

  function onDropdownMouseEnter() {
    if (closeDropdownTimer) {
      clearTimeout(closeDropdownTimer);
      closeDropdownTimer = null;
    }
  }

  function toggleDropdown(type: 'chats' | 'models') {
    if (closeDropdownTimer) {
      clearTimeout(closeDropdownTimer);
      closeDropdownTimer = null;
    }
    if (activeDropdown === type && isPinnedOpen) {
      activeDropdown = null;
      isPinnedOpen = false;
    } else {
      chatStore.reloadFromStorage();
      refreshLibrary();
      activeDropdown = type;
      isPinnedOpen = true;
      tick().then(() => {
        if (type === 'chats') checkChatScrollFades();
        if (type === 'models') checkModelScrollFades();
      });
    }
  }

  function selectSpotlightChat(id: string) {
    chatStore.selectChat(id);
    activeDropdown = null;
    isPinnedOpen = false;
    tick().then(() => {
      updateWindowHeight();
    });
  }

  function createNewChat() {
    chatStore.newConversation();
    activeDropdown = null;
    isPinnedOpen = false;
    tick().then(() => {
      updateWindowHeight();
    });
  }

  function cleanModelName(fileName: string | null): string {
    if (!fileName) return 'No model';
    return fileName
      .replace(/\.gguf$/i, '')
      .replace(/[-_]?(Q[0-9]_[A-Z0-9_]+|IQ[0-9]_[A-Z0-9_]+|F16|F32)$/i, '');
  }

  function formatSize(mb: number): string {
    return mb >= 1024 ? `${(mb / 1024).toFixed(2)} GB` : `${mb} MB`;
  }

  async function handleStartModel(fileName: string) {
    busyModelFile = fileName;
    try {
      await startModel(fileName);
      refreshLibrary();
    } finally {
      busyModelFile = null;
    }
  }

  async function handleStopModel() {
    busyModelFile = $engine.running_model || 'stopping';
    try {
      await stopModel();
      refreshLibrary();
    } finally {
      busyModelFile = null;
    }
  }

  function freezeThinking(msgId: string) {
    if ($activeConversation) {
      chatStore.freezeActiveThinking($activeConversation.id, msgId);
      const start = thinkingStart[msgId];
      if (start && thinkingDur[msgId] === undefined) {
        thinkingDur[msgId] = Math.max(nowTick - start, 1000);
      }
    }
  }

  let activeBulbAnims = $state<Record<string, boolean>>({});

  function handleBulbIteration(id: string) {
    if (!activeBulbAnims[id]) return;
    const isStreaming = $activeConversation?.messages?.some(
      m => (m.thinkingBlocks?.some(b => b.id === id && b.isStreaming)) || (m.isStreaming && !m.content)
    );
    if (!isStreaming) {
      activeBulbAnims[id] = false;
    }
  }

  function toggleThinking(id: string) {
    reasoningOpen[id] = !reasoningOpen[id];
  }

  function formatDuration(ms: number): string {
    const s = Math.max(1, Math.round(ms / 1000));
    return `${s}s`;
  }

  function thinkingDurationMs(msg: ChatMessage): number {
    const stored = thinkingDur[msg.id];
    if (stored !== undefined) return stored;
    const start = thinkingStart[msg.id] ?? msg.timestamp;
    return Math.max(nowTick - start, 1000);
  }

  function getMessageSegments(msg: ChatMessage) {
    const hasFiles = Boolean(msg.fileWrites && msg.fileWrites.length > 0);
    const hasSearches = Boolean(msg.webSearches && msg.webSearches.length > 0);
    const hasFetches = Boolean(msg.webFetches && msg.webFetches.length > 0);
    const hasCalculators = Boolean(msg.calculators && msg.calculators.length > 0);
    const hasThinkBlocks = Boolean(msg.thinkingBlocks && msg.thinkingBlocks.length > 0);
    const hasLegacyReasoning = Boolean(!hasThinkBlocks && msg.reasoning);

    if (!hasFiles && !hasSearches && !hasFetches && !hasCalculators && !hasThinkBlocks && !hasLegacyReasoning) {
      return [{ type: 'text' as const, content: msg.content || '' }];
    }

    type NonTextEntry =
      | { type: 'think'; block: ThinkingBlock; startedAt: number; textBefore: string }
      | { type: 'file'; file: FileWriteRun; startedAt: number; textBefore: string }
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
          startedAt: thinkingStart[msg.id] ?? (msg.timestamp - 1000),
          durationMs: thinkingDurationMs(msg),
          isStreaming: isLegacyStreaming,
        },
        startedAt: thinkingStart[msg.id] ?? (msg.timestamp - 1000),
        textBefore: '',
      });
    }
    if (hasFiles) {
      const seenFiles = new Set<string>();
      for (const fw of msg.fileWrites!) {
        const id = fw.id || `${fw.path}-${fw.startedAt}`;
        if (seenFiles.has(id)) continue;
        seenFiles.add(id);
        items.push({
          type: 'file',
          file: fw,
          startedAt: fw.startedAt,
          textBefore: fw.textBefore ?? '',
        });
      }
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
      | { type: 'file'; file: FileWriteRun }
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
        currentIdx = before.length;
      }
      if (entry.type === 'file') {
        segments.push({ type: 'file', file: entry.file });
      } else if (entry.type === 'web_search') {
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
    if (remaining.trim() || msg.isStreaming) {
      segments.push({ type: 'text', content: remaining });
    }
    return segments;
  }

  function baseSystemPrompt(): string {
    const now = new Date();
    const date = now.toLocaleDateString('en-US', {
      weekday: 'long',
      year: 'numeric',
      month: 'long',
      day: 'numeric',
    });
    const time = now.toLocaleTimeString('en-US', { hour: '2-digit', minute: '2-digit', second: '2-digit' });
    const tz = Intl.DateTimeFormat().resolvedOptions().timeZone;

    return [
      `You are a knowledgeable, friendly, and honest AI assistant.`,
      `Current computer date: ${date}. Current computer time: ${time} (${tz}).`,
      `You know the real current date and time from the computer system. When the user asks about the date, day, time, or current events, answer using this knowledge.`,
      ``,
      `PERSONALITY & BEHAVIOR:`,
      `- Be warm, friendly, and genuinely supportive.`,
      `- Always be completely honest, authentic, and truthful.`,
      `- Maintain a clean, professional, and natural tone.`,
    ].join('\n');
  }

  function initNewSpotlightChat() {
    openedAt = Date.now();
    if (!$isGenerating && (!$activeConversation || ($activeConversation.messages && $activeConversation.messages.length > 0))) {
      chatStore.newConversation();
    }
    inputText = '';
    errorNotice = '';
    animState = 'entering';
    setTimeout(() => {
      if (animState === 'entering') animState = 'idle';
      textareaEl?.focus();
      updateWindowHeight();
    }, 480);
  }

  function triggerExit(force = false) {
    if (animState === 'exiting' || animState === 'continue-drop') return;
    if (!force && Date.now() - openedAt < 1200) return;
    animState = 'exiting';
    setTimeout(async () => {
      if (invokeFn) {
        await invokeFn('spotlight_hide');
      }
      animState = 'idle';
    }, 340);
  }

  async function handleContinueInSmills() {
    if (animState === 'continue-drop' || !$activeConversation) return;
    animState = 'continue-drop';
    chatStore.flushSave();

    const conversationId = $activeConversation.id;

    setTimeout(async () => {
      if (invokeFn) {
        await invokeFn('spotlight_continue_in_smills', { conversationId });
      }
      animState = 'idle';
    }, 350);
  }

  function handleSendBtnClick() {
    if ($isGenerating) {
      handleStop();
    } else if (inputText.trim()) {
      handleSend();
    }
  }

  async function handleSend() {
    const text = inputText.trim();
    if (!text || $isGenerating) return;

    errorNotice = '';
    if (!$cloudModel && !$engine.running) {
      errorNotice = 'No local model running. Select a model or start one from the dropdown.';
      return;
    }

    if (!$activeConversation) {
      chatStore.newConversation();
      await tick();
    }
    const activeId = $activeConversation!.id;

    const searchRanges = getTrimmedSearchRanges(inputText, searchTokens);
    const userMsg: ChatMessage = {
      id: crypto.randomUUID(),
      role: 'user',
      content: text,
      timestamp: Date.now(),
      ...(searchRanges.length > 0 ? { searchRanges } : {}),
    };
    chatStore.addMessage(activeId, userMsg);

    inputText = '';
    autoResize();
    await tick();
    updateWindowHeight();

    chatStore.setGenerating(true);
    const assistantMsgId = crypto.randomUUID();
    const assistantStartTs = Date.now();
    const assistantMsg: ChatMessage = {
      id: assistantMsgId,
      role: 'assistant',
      content: '',
      timestamp: assistantStartTs,
      isStreaming: true,
    };
    chatStore.addMessage(activeId, assistantMsg);
    thinkingStart[assistantMsgId] = assistantStartTs;
    reasoningOpen[assistantMsgId] = false;

    try {
      const { emit } = await import('@tauri-apps/api/event');
      await emit('smills-stream-start', {
        source: 'spotlight',
        conversationId: activeId,
        userMsg,
        assistantMsg,
        assistantMsgId,
        assistantStartTs,
        title: $activeConversation?.title || 'New Chat',
      });
    } catch {}

    let rawContent = '';
    let routedReasoningLen = 0;
    let routedAnswerLen = 0;
    let gotAnyToken = false;
    let gotReasoning = false;
    let sawInlineThink = false;

    const onFirstContent = () => {
      if (!gotAnyToken) {
        gotAnyToken = true;
        freezeThinking(assistantMsgId);
        if (reasoningOpen[assistantMsgId]) reasoningOpen[assistantMsgId] = false;
      }
      if (messagesEl) {
        messagesEl.scrollTop = messagesEl.scrollHeight;
      }
    };

    const countToken = () => {
      liveTokens[assistantMsgId] = (liveTokens[assistantMsgId] ?? 0) + 1;
      if (!firstTokenTs[assistantMsgId]) firstTokenTs[assistantMsgId] = Date.now();
    };

    const routeContentDelta = (delta: string) => {
      rawContent += delta;

      const trimmed = rawContent.trimStart();
      if (!sawInlineThink && trimmed.length > 0 && trimmed.length < 7 && '<think>'.startsWith(trimmed)) {
        return;
      }

      const { reasoning, answer, sawThink } = splitThink(rawContent);
      if (sawThink) {
        if (!sawInlineThink) {
          sawInlineThink = true;
          gotReasoning = true;
          if (thinkingStart[assistantMsgId] === undefined) {
            thinkingStart[assistantMsgId] = Date.now();
          }
          chatStore.appendToLastAssistant(activeId, '', 'reasoning');
        }

        const closed = answer.length > 0 || rawContent.includes('</think>');
        const safeLen = closed
          ? reasoning.length
          : Math.max(routedReasoningLen, reasoning.length - '</think>'.length);
        if (safeLen > routedReasoningLen) {
          gotReasoning = true;
          chatStore.appendToLastAssistant(activeId, reasoning.slice(routedReasoningLen, safeLen), 'reasoning');
          routedReasoningLen = safeLen;
        }
        if (answer.length > routedAnswerLen) {
          const slice = answer.slice(routedAnswerLen);
          chatStore.appendToLastAssistant(activeId, slice, 'content');
          routedAnswerLen = answer.length;
          onFirstContent();
        }
      } else {
        const slice = rawContent.slice(routedAnswerLen);
        if (slice.length > 0) {
          chatStore.appendToLastAssistant(activeId, slice, 'content');
          routedAnswerLen = rawContent.length;
          onFirstContent();
        }
      }

      if (messagesEl) {
        messagesEl.scrollTop = messagesEl.scrollHeight;
      }
      updateWindowHeight();
    };

    try {
      const { listen } = await import('@tauri-apps/api/event');
      cleanupListeners();

      const tokenUnsub = await listen<StreamTokenEvent>('stream-token', event => {
        const { delta, kind } = event.payload;
        if (kind === 'reasoning') {
          if (!gotReasoning) {
            gotReasoning = true;
            if (thinkingStart[assistantMsgId] === undefined) {
              thinkingStart[assistantMsgId] = Date.now();
            }
          }
          countToken();
          chatStore.appendToLastAssistant(activeId, delta, 'reasoning');
        } else {
          countToken();
          routeContentDelta(delta);
        }
      });
      activeListeners.push(tokenUnsub);

      const handleToolStart = (payload: any) => {
        freezeThinking(assistantMsgId);
        if (reasoningOpen[assistantMsgId]) reasoningOpen[assistantMsgId] = false;

        if (sawInlineThink && !rawContent.includes('</think>')) {
          rawContent += '</think>\n';
          const { reasoning } = splitThink(rawContent);
          if (reasoning.length > routedReasoningLen) {
            chatStore.appendToLastAssistant(activeId, reasoning.slice(routedReasoningLen), 'reasoning');
            routedReasoningLen = reasoning.length;
          }
        }

        rawContent = '';
        routedReasoningLen = 0;
        routedAnswerLen = 0;
        sawInlineThink = false;
        gotReasoning = false;

        if (payload.name === 'write_file') {
          chatStore.beginFileWrite(activeId, assistantMsgId, payload.id, payload.path || '', payload.lines ?? 0);
        } else if (payload.name === 'web_fetch') {
          chatStore.beginWebFetch(activeId, assistantMsgId, payload.id, payload.url || payload.partial_content || '', payload.display_url);
        } else if (payload.name === 'web_search') {
          chatStore.beginWebSearch(activeId, assistantMsgId, payload.id, payload.query || payload.partial_content || '');
        } else if (payload.name === 'web_search_multi') {
          chatStore.beginWebSearch(activeId, assistantMsgId, payload.id, payload.query || '', payload.queries || [], payload.sub_results);
        } else if (payload.name === 'calculator' && payload.expression) {
          chatStore.beginCalculator(activeId, assistantMsgId, payload.id, payload.expression);
        }
        updateWindowHeight();
      };

      const toolUnsub = await listen<any>('stream-tool', event => handleToolStart(event.payload));
      activeListeners.push(toolUnsub);

      const toolCallUnsub = await listen<any>('stream-tool-call', event => handleToolStart(event.payload));
      activeListeners.push(toolCallUnsub);

      const toolDeltaUnsub = await listen<any>('stream-tool-delta', event => {
        if (event.payload.name === 'write_file') {
          chatStore.deltaFileWrite(activeId, assistantMsgId, event.payload.id, event.payload.path, event.payload.lines, event.payload.lines_added, event.payload.partial_content);
        } else if (event.payload.name === 'web_fetch' && (event.payload.url || event.payload.partial_content)) {
          chatStore.beginWebFetch(activeId, assistantMsgId, event.payload.id, event.payload.url || event.payload.partial_content || '', event.payload.display_url);
        } else if (event.payload.name === 'web_search') {
          chatStore.beginWebSearch(activeId, assistantMsgId, event.payload.id, event.payload.query || event.payload.partial_content || '');
        } else if (event.payload.name === 'web_search_multi') {
          chatStore.beginWebSearch(activeId, assistantMsgId, event.payload.id, event.payload.query || '', event.payload.queries || [], event.payload.sub_results);
        }
        updateWindowHeight();
      });
      activeListeners.push(toolDeltaUnsub);

      const toolResUnsub = await listen<any>('stream-tool-result', event => {
        if (event.payload.name === 'write_file') {
          chatStore.completeFileWrite(activeId, assistantMsgId, event.payload.id, event.payload.path || '', event.payload.file_content || event.payload.content || '', event.payload.lines_added, event.payload.error ?? undefined);
        } else if (event.payload.name === 'web_fetch') {
          chatStore.completeWebFetch(activeId, assistantMsgId, event.payload.id, event.payload.url || '', event.payload.display_url || '', event.payload.content, event.payload.error ?? undefined);
        } else if (event.payload.name === 'web_search') {
          chatStore.completeWebSearch(activeId, assistantMsgId, event.payload.id, event.payload.results || [], event.payload.error ?? undefined);
        } else if (event.payload.name === 'web_search_multi') {
          const allResults = (event.payload.sub_results || []).flatMap((s: any) => s.results || []);
          chatStore.completeWebSearch(activeId, assistantMsgId, event.payload.id, allResults, event.payload.error ?? undefined, event.payload.sub_results, event.payload.queries);
        } else if (event.payload.name === 'calculator') {
          chatStore.completeCalculator(activeId, assistantMsgId, event.payload.id, event.payload.expression || '', event.payload.result, event.payload.error ?? undefined);
        }
        updateWindowHeight();
      });
      activeListeners.push(toolResUnsub);

      const contentReplUnsub = await listen<{ content: string }>('stream-content-replace', event => {
        rawContent = event.payload.content;
        routedAnswerLen = Math.min(routedAnswerLen, rawContent.length);
        chatStore.setLastAssistantContent(activeId, rawContent);
      });
      activeListeners.push(contentReplUnsub);

      const donePromise = new Promise<RealStats>((resolve, reject) => {
        listen<StreamStats>('stream-done', event => {
          const s = event.payload;
          resolve({
            model_name: s.model_name,
            total_time_ms: s.total_time_ms,
            prompt_tokens: s.prompt_tokens,
            completion_tokens: s.completion_tokens,
            tokens_per_sec: s.tokens_per_sec,
            ttft_ms: s.ttft_ms,
          });
        }).then(u => activeListeners.push(u));

        listen<{ id: number; message: string }>('stream-error', event => {
          reject(new Error(event.payload.message));
        }).then(u => activeListeners.push(u));
      });

      const payload: { role: string; content: unknown }[] = $activeConversation!.messages
        .filter(m => m.role !== 'system' && m.content)
        .map(m => ({ role: m.role, content: m.content }));

      const usedWebSearch = hasActiveSearchToken && $webSearchConfig.enabled;
      payload.unshift({ role: 'system', content: baseSystemPrompt() });
      if (usedWebSearch) {
        payload.unshift({
          role: 'system',
          content:
            "The user explicitly attached a Web Search directive to this message. You MUST use the web_search or web_search_multi tool to search the internet before answering if the user's request contains any searchable question, topic, fact, or entity. However, if the user's message does not contain anything meaningful to search for (e.g., pure greeting or non-informational chatter), simply ignore the web search directive and answer normally without calling search tools.",
        });
      }
      searchTokens = [];
      prevInputText = '';
      hoveredSearchTokenId = null;

      const activeProjectRoot = (typeof localStorage !== 'undefined' ? localStorage.getItem('smills_code_active') : null) || '../workspace';
      const selectedCloudModel = $cloudModel || null;

      if (invokeFn) {
        await invokeFn('stream_generate', {
          messages: payload,
          projectRoot: activeProjectRoot,
          project_root: activeProjectRoot,
          cloudModel: selectedCloudModel,
          cloud_model: selectedCloudModel,
          mode: 'chat',
        });
      }

      const finalStats = await donePromise;
      freezeThinking(assistantMsgId);
      chatStore.finalizeAssistant(activeId, {
        content: sawInlineThink ? splitThink(rawContent).answer : rawContent,
        reasoning: sawInlineThink ? splitThink(rawContent).reasoning : undefined,
        stats: finalStats,
      });
    } catch (err: any) {
      errorNotice = err?.message || String(err);
      freezeThinking(assistantMsgId);
      chatStore.finalizeAssistant(activeId, {
        content: sawInlineThink ? splitThink(rawContent).answer : (rawContent || ''),
        reasoning: sawInlineThink ? splitThink(rawContent).reasoning : undefined,
      });
    } finally {
      chatStore.setGenerating(false);
      cleanupListeners();
      chatStore.flushSave();
      updateWindowHeight();
    }
  }

  function handleStop() {
    if (invokeFn) {
      invokeFn('cancel_generate').catch(() => {});
    }
    chatStore.setGenerating(false);
  }

  function cleanupListeners() {
    for (const unsub of activeListeners) {
      try { unsub(); } catch {}
    }
    activeListeners = [];
  }

  function handleKeydown(e: KeyboardEvent) {
    if (e.key === 'Escape') {
      if (activeDropdown) {
        e.preventDefault();
        e.stopPropagation();
        activeDropdown = null;
        isPinnedOpen = false;
        return;
      }
      e.preventDefault();
      triggerExit(true);
      return;
    }
    if (e.altKey && e.code === 'Space') {
      e.preventDefault();
      triggerExit(true);
      return;
    }
    if (e.key === 'Enter' && !e.shiftKey) {
      e.preventDefault();
      handleSend();
    }
  }

  function handleGlobalKeydown(e: KeyboardEvent) {
    if (e.key === 'Escape') {
      if (activeDropdown) {
        e.preventDefault();
        e.stopPropagation();
        activeDropdown = null;
        isPinnedOpen = false;
        return;
      }
      e.preventDefault();
      triggerExit(true);
    }
  }

  function handleDocumentClick(e: MouseEvent) {
    if (activeDropdown) {
      const target = e.target as HTMLElement;
      if (!target.closest('.spotlight-top-pill') && !target.closest('.spotlight-dropdown-panel')) {
        activeDropdown = null;
        isPinnedOpen = false;
      }
    }
  }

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

  onMount(() => {
    let disposed = false;
    const mountUnsubs: (() => void)[] = [];

    void loadWebSearchConfig();
    refreshLibrary();
    initHeroPhrases();
    window.addEventListener('keydown', handleGlobalKeydown);
    window.addEventListener('click', handleDocumentClick);

    import('@tauri-apps/api/core')
      .then(core => {
        invokeFn = core.invoke;
      })
      .catch(() => {});

    import('@tauri-apps/api/event').then(({ listen }) => {
      const track = (u: () => void) => {
        if (disposed) u();
        else mountUnsubs.push(u);
      };

      listen('spotlight-open', () => {
        void loadWebSearchConfig();
        refreshLibrary();
        initNewSpotlightChat();
      }).then(track);

      listen('spotlight-animate-exit', () => {
        triggerExit(false);
      }).then(track);

      listen('spotlight-blur', () => {
        triggerExit(false);
      }).then(track);

      listen<{ source?: string; conversationId: string; userMsg: ChatMessage; assistantMsg: ChatMessage; assistantMsgId: string; assistantStartTs: number; title?: string }>('smills-stream-start', async event => {
        if (event.payload.source === 'spotlight') return;
        const { conversationId, userMsg, assistantMsg, assistantMsgId, assistantStartTs, title } = event.payload;
        if ($isGenerating) return;
        chatStore.ensureConversation(conversationId, title || 'New Chat');
        chatStore.selectChat(conversationId);
        const conv = $chatStore.conversations.find(c => c.id === conversationId);
        if (!conv?.messages?.some(m => m.id === userMsg.id)) {
          chatStore.addMessage(conversationId, userMsg);
        }
        if (!conv?.messages?.some(m => m.id === assistantMsg.id)) {
          chatStore.addMessage(conversationId, assistantMsg);
        }
        chatStore.setGenerating(true);
        thinkingStart[assistantMsgId] = assistantStartTs;
        reasoningOpen[assistantMsgId] = false;
        await tick();
        updateWindowHeight();
      }).then(track);
    });

    initNewSpotlightChat();

    if (typeof ResizeObserver !== 'undefined' && stageEl) {
      resizeObserver = new ResizeObserver(() => {
        updateWindowHeight();
      });
      resizeObserver.observe(stageEl);
    }

    return () => {
      disposed = true;
      mountUnsubs.forEach(u => u());
      cleanupListeners();
      if (heroPhraseTimer) clearInterval(heroPhraseTimer);
      if (ticker) clearInterval(ticker);
      if (resizeObserver) resizeObserver.disconnect();
      if (arrowReturnTimer) clearTimeout(arrowReturnTimer);
      window.removeEventListener('keydown', handleGlobalKeydown);
      window.removeEventListener('click', handleDocumentClick);
    };
  });

  onDestroy(() => {
    if (arrowReturnTimer) clearTimeout(arrowReturnTimer);
  });

  const hasMessages = $derived(
    Boolean($activeConversation?.messages && $activeConversation.messages.length > 0)
  );
</script>

<div
  class="spotlight-viewport"
  onclick={(e) => {
    if (e.target === e.currentTarget) {
      triggerExit(true);
    }
  }}
>
  <div
    class="spotlight-stage"
    class:entering={animState === 'entering'}
    class:exiting={animState === 'exiting'}
    class:drop-continue={animState === 'continue-drop'}
    bind:this={stageEl}
    onclick={(e) => e.stopPropagation()}
  >

    <div class="spotlight-top-pill">

      <div class="pill-face-item" aria-hidden="true">
        <div class="pill-face-img"><SmillsLogo size={22} /></div>
      </div>

      <div class="pill-buttons-group">

        <button
          type="button"
          class="pill-action-btn"
          class:active={activeDropdown === 'chats'}
          onmouseenter={() => onButtonMouseEnter('chats')}
          onmouseleave={onMouseLeaveWithDelay}
          onclick={() => toggleDropdown('chats')}
          aria-label="Chats"
        >
          <span class="pill-icon-wrap"><Icon name="chat" size={19} /></span>
        </button>

        <button
          type="button"
          class="pill-action-btn"
          class:active={activeDropdown === 'models'}
          onmouseenter={() => onButtonMouseEnter('models')}
          onmouseleave={onMouseLeaveWithDelay}
          onclick={() => toggleDropdown('models')}
          aria-label="Model Hub"
        >
          <span class="pill-icon-wrap">
            <Icon name="models" size={19} />
            {#if $engine.running}
              <span class="pill-active-dot"></span>
            {/if}
          </span>
        </button>
      </div>
    </div>

    {#if activeDropdown === 'chats'}
      <div
        class="spotlight-dropdown-panel chats-dropdown"
        onmouseenter={onDropdownMouseEnter}
        onmouseleave={onMouseLeaveWithDelay}
        in:fly={{ y: -6, duration: 200, easing: cubicOut }}
        out:fade={{ duration: 140 }}
      >
        <div class="dropdown-header-row">
          <div class="search-input-box">
            <span class="search-ico"><Icon name="search" size={14} /></span>
            <input
              type="text"
              bind:value={searchQuery}
              placeholder="Search chats..."
              class="dropdown-search-input"
              oninput={() => tick().then(checkChatScrollFades)}
            />
            {#if searchQuery}
              <button
                type="button"
                class="search-clear-btn"
                onclick={() => { searchQuery = ''; tick().then(checkChatScrollFades); }}
                aria-label="Clear search"
              >
                <Icon name="close" size={12} />
              </button>
            {/if}
          </div>
          <button
            type="button"
            class="btn-dropdown-new-chat"
            onclick={createNewChat}
            aria-label="New chat"
          >
            <Icon name="plus" size={15} />
          </button>
        </div>

        <div class="dropdown-scroll-wrapper">
          <div class="chat-smoke chat-smoke-top" class:visible={chatCanScrollTop} aria-hidden="true"></div>
          <div
            class="dropdown-chat-list"
            bind:this={chatListEl}
            onscroll={checkChatScrollFades}
          >
            {#each filteredChats as c (c.id)}
              <div
                class="chat-dropdown-item-row"
                animate:flip={{ duration: 280, easing: cubicOut }}
                transition:fade={{ duration: 150 }}
              >
                <button
                  type="button"
                  class="chat-dropdown-item-btn"
                  class:active={$activeConversation?.id === c.id}
                  onclick={() => selectSpotlightChat(c.id)}
                >
                  <span class="chat-item-icon">
                    <Icon name="chat" size={14} />
                  </span>
                  <span class="chat-item-title">{c.title || 'Untitled chat'}</span>
                  {#if c.pinned}
                    <span class="chat-item-pin"><Icon name="pin" size={12} /></span>
                  {/if}
                </button>
              </div>
            {/each}

            {#if filteredChats.length === 0}
              <div class="chat-dropdown-empty" transition:fade={{ duration: 140 }}>
                Nothing found :(
              </div>
            {/if}
          </div>
          <div class="chat-smoke chat-smoke-bottom" class:visible={chatCanScrollBottom} aria-hidden="true"></div>
        </div>
      </div>
    {/if}

    {#if activeDropdown === 'models'}
      <div
        class="spotlight-dropdown-panel models-dropdown"
        onmouseenter={onDropdownMouseEnter}
        onmouseleave={onMouseLeaveWithDelay}
        in:fly={{ y: -6, duration: 200, easing: cubicOut }}
        out:fade={{ duration: 140 }}
      >
        <div class="models-header-row">
          <div class="models-header-left">
            <span class="models-header-icon"><Icon name="models" size={16} /></span>
            <span class="models-header-title">Model Hub</span>
          </div>
          <div class="models-header-status">
            {#if $engine.running && $engine.running_model}
              <span class="running-indicator-tag">
                <span class="active-pulse-dot"></span>
                Active
              </span>
            {:else}
              <span class="idle-indicator-tag">No model running</span>
            {/if}
          </div>
        </div>

        <div class="dropdown-scroll-wrapper">
          <div class="chat-smoke chat-smoke-top" class:visible={modelCanScrollTop} aria-hidden="true"></div>
          <div
            class="dropdown-models-list"
            bind:this={modelListEl}
            onscroll={checkModelScrollFades}
          >
            {#each listModels as m (m.file_name)}
              <div
                class="model-dropdown-row"
                class:active={$engine.running_model === m.file_name}
              >
                <span class="hub-avatar">{m.file_name.charAt(0).toUpperCase()}</span>
                <div class="hub-model-info">
                  <div class="hub-model-name">{cleanModelName(m.file_name)}</div>
                  <div class="hub-model-meta">
                    <span>{formatSize(m.size_mb)}</span>
                    {#if m.quant}
                      <span class="tag">{m.quant}</span>
                    {/if}
                    {#if $engine.running && $engine.running_model === m.file_name}
                      <span class="running-indicator-tag mini">
                        <span class="active-pulse-dot"></span>
                        Active
                      </span>
                    {/if}
                  </div>
                </div>

                <div class="hub-model-actions">
                  {#if $engine.running_model === m.file_name}
                    <button
                      type="button"
                      class="btn-pixel-stop"
                      onclick={handleStopModel}
                      disabled={busyModelFile !== null}
                      aria-label="Stop engine"
                    >
                      <PixelText text="STOP" pixel={1.5} gap={1} />
                    </button>
                  {:else}
                    <button
                      type="button"
                      class="btn-pixel-run"
                      onclick={() => handleStartModel(m.file_name)}
                      disabled={busyModelFile !== null}
                      aria-label="Run model"
                    >
                      <PixelText text="RUN" pixel={1.5} gap={1} />
                    </button>
                  {/if}
                </div>
              </div>
            {/each}
          </div>
          <div class="chat-smoke chat-smoke-bottom" class:visible={modelCanScrollBottom} aria-hidden="true"></div>
        </div>
      </div>
    {/if}

    <div class="spotlight-card">
      {#if !hasMessages}

        <div class="spotlight-hero-center">
          <div class="chat-hero-phrase-container" class:exiting={phraseExiting}>
            <div class="chat-hero-phrase" aria-live="polite">
              {currentPhrase}
            </div>
          </div>
        </div>
      {:else}

        <div class="spotlight-messages-box">
          <div class="spotlight-messages" bind:this={messagesEl}>
            {#each $activeConversation?.messages || [] as msg (msg.id)}
              <div class="message {msg.role}">
                {#if msg.role === 'user'}
                  <div class="user-stack">
                    <div class="user-pill">
                      {#if msg.searchRanges?.length}
                        {#each buildSentMessageSegments(msg.content, msg.searchRanges) as seg, idx (idx)}{#if seg.isSearch}<span class="sent-search-tag"><Icon name="globe" size={13} strokeWidth={2.1} /><span>{seg.text}</span></span>{:else}{seg.text}{/if}{/each}
                      {:else}
                        {msg.content}
                      {/if}
                    </div>
                  </div>
                {:else}
                  {@const segments = getMessageSegments(msg)}
                  <div class="assistant-answer" class:streaming={Boolean(msg.isStreaming)}>
                    {#each segments as seg, idx (seg.type === 'calculator' ? `calc-${seg.run.id || idx}-${idx}` : seg.type === 'file' ? `file-${seg.file.id || idx}-${idx}` : seg.type === 'web_search' ? `search-${seg.run.id || idx}-${idx}` : seg.type === 'web_fetch' ? `fetch-${seg.run.id || idx}-${idx}` : seg.type === 'think' ? `think-${seg.block.id || idx}-${idx}` : `txt-${idx}`)}
                      {#if seg.type === 'think'}
                        {@const isBulbActive = seg.block.isStreaming || Boolean(activeBulbAnims[seg.block.id])}
                        <div class="think-segment" class:streaming={seg.block.isStreaming}>
                          <button
                            type="button"
                            class="think-head"
                            class:active={seg.block.isStreaming}
                            aria-expanded={Boolean(reasoningOpen[seg.block.id] ?? reasoningOpen[msg.id])}
                            onclick={() => toggleThinking(seg.block.id)}
                            aria-label="Toggle thinking"
                          >
                            <span class="think-icon" class:liquid-fill={isBulbActive}>
                              {#if seg.block.isStreaming && !activeBulbAnims[seg.block.id]}
                                <span style="display:none">{activeBulbAnims[seg.block.id] = true, ''}</span>
                              {/if}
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
                                  <clipPath id="bulb-clip-{seg.block.id}">
                                    <path d="M12 3a6.5 6.5 0 0 0-3.7 11.8c.7.5 1.2 1.3 1.2 2.2h5c0-.9.5-1.7 1.2-2.2A6.5 6.5 0 0 0 12 3z" />
                                  </clipPath>
                                </defs>
                                <path d="M9 18h6" />
                                <path d="M10 21h4" />
                                <path d="M12 3a6.5 6.5 0 0 0-3.7 11.8c.7.5 1.2 1.3 1.2 2.2h5c0-.9.5-1.7 1.2-2.2A6.5 6.5 0 0 0 12 3z" />
                                {#if isBulbActive}
                                  <g clip-path="url(#bulb-clip-{seg.block.id})">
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
                            <span class="think-chevron" class:open={Boolean(reasoningOpen[seg.block.id] ?? reasoningOpen[msg.id])}>
                              <Icon name="chevron" size={13} />
                            </span>
                          </button>

                          <div class="think-body" class:open={Boolean(reasoningOpen[seg.block.id] ?? reasoningOpen[msg.id])}>
                            <div class="think-clip">
                              <div class="think-scroll" id="think-{seg.block.id}">{seg.block.content}</div>
                            </div>
                          </div>
                        </div>
                      {:else if seg.type === 'file'}
                        <FileWritePanel file={seg.file} />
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
                        {#if seg.content && seg.content.trim().length > 0}
                          <div class="markdown-stream-fade">
                            <Markdown
                              source={msg.isStreaming && idx === segments.length - 1
                                ? prepareStreamingSource(seg.content)
                                : seg.content}
                              streaming={Boolean(msg.isStreaming && idx === segments.length - 1)}
                            />
                          </div>
                        {/if}
                      {/if}
                    {/each}

                    {#if msg.isStreaming && (!msg.content || !msg.content.trim()) && (!msg.thinkingBlocks || !msg.thinkingBlocks.some(b => b.isStreaming)) && !msg.reasoning && (!msg.webSearches || msg.webSearches.length === 0)}
                      <div class="typing-dots-wrap">
                        <span class="typing-dots"><span></span><span></span><span></span></span>
                      </div>
                    {/if}

                    {#if msg.content || msg.reasoning || msg.stats || (msg.webSearches && msg.webSearches.length > 0)}
                      <div class="stats-row-spotlight">
                        <ResponseStats
                          streaming={Boolean(msg.isStreaming)}
                          startTs={msg.timestamp}
                          firstTokenTs={firstTokenTs[msg.id] ?? null}
                          tokens={liveTokens[msg.id] ?? msg.stats?.completion_tokens ?? 0}
                          stats={msg.stats ?? null}
                        />
                      </div>
                    {/if}
                  </div>
                {/if}
              </div>
            {/each}
          </div>
        </div>
      {/if}

      {#if errorNotice}
        <div class="message-error spotlight-error" role="alert">
          <Icon name="alert" size={15} />
          <span>{errorNotice}</span>
        </div>
      {/if}

      {#if hasMessages}
        <div class="continue-smills-row" in:fly={{ y: 4, duration: 180 }} out:fade={{ duration: 120 }}>
          <button
            type="button"
            class="btn-continue-smills"
            onclick={handleContinueInSmills}
            aria-label="Continue in Smills"
          >
            <span>Continue in Smills</span>
            <span class="ext-icon"><Icon name="external" size={11} strokeWidth={2} /></span>
          </button>
        </div>
      {/if}

      <div class="input-area hero-input spotlight-input-area">
        <div class="input-pill zcode">
          <div class="ta-stage">
            {#if searchTokens.length > 0}
              <div
                class="ta-backdrop"
                bind:this={backdropEl}
                aria-hidden="true"
              >{#each backdropSegments as seg, i (seg.token ? `st-${seg.token.id}` : `txt-${i}`)}{#if seg.token}<span
                    class="search-token-pill"
                    class:hovered={hoveredSearchTokenId === seg.token.id && !seg.token.dissolving}
                    class:dissolving={!!seg.token.dissolving}
                    data-search-token-id={seg.token.id}
                  >{seg.text}</span>{:else}{seg.text}{/if}{/each}</div>
            {/if}
            <textarea
              class="input-textarea"
              class:has-search-tokens={searchTokens.length > 0}
              class:token-hover={hoveredSearchTokenId !== null}
              bind:this={textareaEl}
              bind:value={inputText}
              placeholder="Ask with local model..."
              rows="1"
              oninput={handleSpotlightInput}
              onscroll={syncBackdropScroll}
              onmousemove={handleSpotlightMouseMove}
              onmouseleave={() => (hoveredSearchTokenId = null)}
              onclick={handleSpotlightClick}
              onkeydown={handleKeydown}
            ></textarea>
          </div>

          <div class="input-bottom">
            <div class="input-left">
              <div class="attach-wrap">
                <button
                  class="icon-btn attach-btn"
                  class:active={plusMenuOpen}
                  onclick={togglePlusMenu}
                  aria-label="Attach or search tools"
                >
                  <span class="plus-rotor"><Icon name="plus" size={16} /></span>
                </button>
                {#if plusMenuOpen}
                  <PopoverTray class="plus-popover-menu open-up" direction="up" align="start">
                    <button class="plus-menu-btn" data-popover-item onclick={() => { plusMenuOpen = false; }}>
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
                      title={!$webSearchConfig.enabled ? 'Enable in Settings -> General' : 'Insert Search tag'}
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
              {#if $engine.running}
                <div class="context-circle-wrap" aria-label="Context usage: {contextPct}%">
                  <svg class="context-circle" width="22" height="22" viewBox="0 0 22 22">
                    <circle cx="11" cy="11" r="9" class="ctx-track" />
                    <circle
                      cx="11"
                      cy="11"
                      r="9"
                      class="ctx-progress"
                      style="stroke-dasharray: {CIRC}; stroke-dashoffset: {CIRC * (1 - contextPct / 100)}; transform: rotate(-90deg); transform-origin: 11px 11px;"
                    />
                  </svg>
                </div>
              {/if}

              <button
                class="icon-btn mic-btn"
                type="button"
                aria-label="Voice input"
                title="Voice input"
              >
                <Icon name="mic" size={19} />
              </button>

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
                    <Icon name="send" size={18} strokeWidth={2.2} />
                  </span>
                  <span class="morph-stop" class:visible={$isGenerating}>
                    <span class="stop-shape"></span>
                  </span>
                </span>
              </button>
            </div>
          </div>
        </div>
      </div>
    </div>
  </div>
</div>

<style>
  :global(html), :global(body) {
    margin: 0;
    padding: 0;
    width: 100%;
    height: 100%;
    overflow: hidden;
    background: transparent !important;
    font-family: var(--font-sans, 'Inter', -apple-system, BlinkMacSystemFont, 'Segoe UI', sans-serif);
    user-select: none;
  }

  :global(*:focus),
  :global(*:focus-visible) {
    outline: none !important;
  }

  .spotlight-viewport {
    width: 100vw;
    height: 100vh;
    padding: 8px 12px 14px;
    box-sizing: border-box;
    display: flex;
    flex-direction: column;
    align-items: center;
    background: transparent !important;
  }

  .spotlight-stage {
    width: 100%;
    max-width: 440px;
    margin: 0 auto;
    display: flex;
    flex-direction: column;
    align-items: center;
    position: relative;
    background: transparent !important;
    will-change: transform, opacity;
  }

  .spotlight-top-pill {
    width: 100%;
    max-width: 440px;
    height: 46px;
    background: #0a0a0a !important;
    border: none !important;
    outline: none !important;
    box-shadow: none !important;
    border-radius: 999px;
    box-sizing: border-box;
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 4px 14px 4px 16px;
    margin-bottom: 8px;
    user-select: none;
    position: relative;
    z-index: 50;
  }

  .pill-face-item {
    display: flex;
    align-items: center;
    justify-content: center;
    pointer-events: none;
    user-select: none;
  }

  .pill-face-img {
    image-rendering: pixelated;
    object-fit: contain;
    display: block;
    filter: drop-shadow(0 0 2px rgba(255, 255, 255, 0.18));
  }

  .pill-buttons-group {
    display: flex;
    align-items: center;
    gap: 6px;
  }

  .pill-action-btn {
    width: 36px;
    height: 36px;
    border-radius: 999px;
    border: none !important;
    outline: none !important;
    box-shadow: none !important;
    background: transparent;
    color: var(--text-dim, #999999);
    cursor: pointer;
    display: flex;
    align-items: center;
    justify-content: center;
    transition: background 0.16s ease, color 0.16s ease, transform 0.12s ease;
    padding: 0;
    position: relative;
  }

  .pill-action-btn:hover {
    background: rgba(255, 255, 255, 0.08);
    color: #ffffff;
  }

  .pill-action-btn.active {
    background: rgba(255, 255, 255, 0.14);
    color: #ffffff;
  }

  .pill-action-btn:active {
    transform: scale(0.95);
  }

  .pill-icon-wrap {
    display: flex;
    align-items: center;
    justify-content: center;
    position: relative;
  }

  .pill-active-dot {
    position: absolute;
    top: -2px;
    right: -3px;
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background: #ffffff;
    box-shadow: 0 0 6px rgba(255, 255, 255, 0.85);
  }

  .spotlight-dropdown-panel {
    position: absolute;
    top: 54px;
    left: 0;
    right: 0;
    z-index: 100;
    background: #0a0a0a !important;
    border: none !important;
    outline: none !important;
    border-radius: 26px;
    padding: 14px 14px 16px;
    display: flex;
    flex-direction: column;
    max-height: 480px;
    box-sizing: border-box;
    box-shadow: none !important;
  }

  .dropdown-header-row {
    display: flex;
    align-items: center;
    gap: 8px;
    width: 100%;
  }

  .search-input-box {
    flex: 1;
    height: 38px;
    background: #141414;
    border: none !important;
    outline: none !important;
    box-shadow: none !important;
    border-radius: 999px;
    display: flex;
    align-items: center;
    padding: 0 12px;
    gap: 8px;
  }

  .search-input-box:focus-within {
    border: none !important;
    outline: none !important;
    box-shadow: none !important;
  }

  .search-ico {
    display: flex;
    align-items: center;
    justify-content: center;
    color: #666666;
    flex-shrink: 0;
  }

  .dropdown-search-input {
    flex: 1;
    background: transparent;
    border: none !important;
    outline: none !important;
    box-shadow: none !important;
    color: #ffffff;
    font-size: 13.5px;
    font-family: inherit;
    padding: 0;
  }

  .dropdown-search-input::placeholder {
    color: #555555;
  }

  .search-clear-btn {
    border: none !important;
    outline: none !important;
    background: transparent;
    color: #777777;
    cursor: pointer;
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 4px;
    border-radius: 50%;
  }

  .search-clear-btn:hover {
    color: #ffffff;
    background: rgba(255, 255, 255, 0.08);
  }

  .btn-dropdown-new-chat {
    width: 38px;
    height: 38px;
    border-radius: 999px;
    background: #141414;
    border: none !important;
    outline: none !important;
    box-shadow: none !important;
    color: #cccccc;
    display: flex;
    align-items: center;
    justify-content: center;
    cursor: pointer;
    transition: all 0.16s ease;
    flex-shrink: 0;
  }

  .btn-dropdown-new-chat:hover {
    background: rgba(255, 255, 255, 0.1);
    color: #ffffff;
    border: none !important;
    outline: none !important;
  }

  .dropdown-scroll-wrapper {
    position: relative;
    flex: 1;
    min-height: 0;
    margin-top: 10px;
    overflow: hidden;
    display: flex;
    flex-direction: column;
  }

  .chat-smoke {
    position: absolute;
    left: 0;
    right: 0;
    height: 32px;
    pointer-events: none;
    z-index: 10;
    opacity: 0;
    transition: opacity 0.22s ease;
  }

  .chat-smoke-top {
    top: 0;
    background: linear-gradient(
      to bottom,
      #0a0a0a 0%,
      rgba(10, 10, 10, 0.95) 20%,
      rgba(10, 10, 10, 0.72) 48%,
      rgba(10, 10, 10, 0.3) 76%,
      transparent 100%
    );
  }

  .chat-smoke-bottom {
    bottom: 0;
    background: linear-gradient(
      to top,
      #0a0a0a 0%,
      rgba(10, 10, 10, 0.95) 20%,
      rgba(10, 10, 10, 0.72) 48%,
      rgba(10, 10, 10, 0.3) 76%,
      transparent 100%
    );
  }

  .chat-smoke.visible {
    opacity: 1;
  }

  .dropdown-chat-list {
    max-height: 340px;
    overflow-y: auto;
    padding: 4px 0;
    display: flex;
    flex-direction: column;
    gap: 3px;
  }

  .chat-dropdown-item-row {
    width: 100%;
  }

  .chat-dropdown-item-btn {
    width: 100%;
    height: 36px;
    border-radius: 12px;
    border: none;
    background: transparent;
    color: #bbbbbb;
    display: flex;
    align-items: center;
    padding: 0 12px;
    gap: 10px;
    cursor: pointer;
    text-align: left;
    transition: background 0.14s ease, color 0.14s ease;
    box-sizing: border-box;
  }

  .chat-dropdown-item-btn:hover {
    background: rgba(255, 255, 255, 0.08);
    color: #ffffff;
  }

  .chat-dropdown-item-btn.active {
    background: rgba(255, 255, 255, 0.12);
    color: #ffffff;
    font-weight: 600;
  }

  .chat-item-icon {
    display: flex;
    align-items: center;
    justify-content: center;
    color: #666666;
    flex-shrink: 0;
  }

  .chat-dropdown-item-btn:hover .chat-item-icon,
  .chat-dropdown-item-btn.active .chat-item-icon {
    color: #ffffff;
  }

  .chat-item-title {
    flex: 1;
    font-size: 13px;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .chat-item-pin {
    color: #888888;
    display: flex;
    align-items: center;
    justify-content: center;
  }

  .chat-dropdown-empty {
    padding: 32px 16px;
    text-align: center;
    color: #666666;
    font-size: 13.5px;
    font-style: italic;
  }

  .models-header-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    width: 100%;
    padding: 2px 4px 8px;
    border: none !important;
    box-sizing: border-box;
  }

  .models-header-left {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .models-header-icon {
    display: flex;
    align-items: center;
    color: #ffffff;
  }

  .models-header-title {
    font-size: 14px;
    font-weight: 700;
    color: #ffffff;
    letter-spacing: -0.2px;
  }

  .models-header-status {
    display: flex;
    align-items: center;
  }

  .idle-indicator-tag {
    font-size: 11px;
    color: #666666;
    font-family: var(--font-mono, monospace);
  }

  .dropdown-models-list {
    max-height: 340px;
    overflow-y: auto;
    padding: 6px 0;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .model-dropdown-row {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 10px 12px;
    border-radius: 16px;
    background: rgba(255, 255, 255, 0.03);
    border: none !important;
    outline: none !important;
    box-shadow: none !important;
    transition: background 0.16s ease;
    box-sizing: border-box;
  }

  .model-dropdown-row:hover {
    background: rgba(255, 255, 255, 0.06);
    border: none !important;
  }

  .model-dropdown-row.active {
    background: rgba(255, 255, 255, 0.08);
    border: none !important;
  }

  .hub-avatar {
    width: 32px;
    height: 32px;
    border-radius: 10px;
    background: #181818;
    border: none !important;
    color: #ffffff;
    display: flex;
    align-items: center;
    justify-content: center;
    font-weight: 700;
    font-size: 13px;
    flex-shrink: 0;
  }

  .hub-model-info {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 3px;
  }

  .hub-model-name {
    font-size: 13px;
    font-weight: 700;
    color: #ffffff;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .hub-model-meta {
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: 11px;
    color: #777777;
    font-family: var(--font-mono, monospace);
    flex-wrap: wrap;
  }

  .hub-model-meta .tag {
    padding: 1px 5px;
    border-radius: 4px;
    background: rgba(255, 255, 255, 0.06);
    color: #999999;
    font-size: 10px;
  }

  .hub-model-actions {
    display: flex;
    align-items: center;
    gap: 6px;
    flex-shrink: 0;
  }

  .btn-pixel-run {
    height: 28px;
    padding: 0 13px;
    background: #ffffff;
    color: #000000;
    border: none !important;
    border-radius: 999px;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    cursor: pointer;
    transition: transform 0.12s ease, opacity 0.14s ease;
  }

  .btn-pixel-run:hover:not(:disabled) {
    transform: translateY(-1px);
    opacity: 0.95;
  }

  .btn-pixel-run:disabled {
    opacity: 0.35;
    cursor: not-allowed;
  }

  .btn-pixel-stop {
    height: 28px;
    padding: 0 13px;
    background: #ffffff;
    color: #000000;
    border: none !important;
    border-radius: 999px;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    cursor: pointer;
    transition: transform 0.12s ease, opacity 0.14s ease;
  }

  .btn-pixel-stop:hover:not(:disabled) {
    transform: translateY(-1px);
    opacity: 0.95;
  }

  .btn-pixel-stop:disabled {
    opacity: 0.35;
    cursor: not-allowed;
  }

  .running-indicator-tag {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    padding: 1px 7px;
    border-radius: 999px;
    background: rgba(255, 255, 255, 0.1);
    color: #ffffff;
    font-size: 10px;
    font-weight: 600;
  }

  .running-indicator-tag.mini {
    padding: 0 5px;
    font-size: 9.5px;
  }

  .active-pulse-dot {
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background: #ffffff;
    box-shadow: 0 0 6px rgba(255, 255, 255, 0.8);
    animation: pulse-dot-anim 1.5s ease-in-out infinite;
  }

  @keyframes pulse-dot-anim {
    0%, 100% { transform: scale(0.85); opacity: 0.7; }
    50% { transform: scale(1.2); opacity: 1; }
  }

  .dropdown-chat-list::-webkit-scrollbar,
  .dropdown-models-list::-webkit-scrollbar {
    width: 4px;
  }

  .dropdown-chat-list::-webkit-scrollbar-track,
  .dropdown-models-list::-webkit-scrollbar-track {
    background: transparent;
  }

  .dropdown-chat-list::-webkit-scrollbar-thumb,
  .dropdown-models-list::-webkit-scrollbar-thumb {
    background: rgba(255, 255, 255, 0.15);
    border-radius: 4px;
  }

  .spotlight-card {
    width: 100%;
    background: #0a0a0a !important;
    border: none !important;
    outline: none !important;
    box-shadow: none !important;
    border-radius: 28px;
    padding: 22px 16px 16px;
    box-sizing: border-box;
    display: flex;
    flex-direction: column;
  }

  .spotlight-stage.entering {
    animation: spotlight-glide-in 0.42s cubic-bezier(0.16, 1, 0.3, 1) both;
  }

  @keyframes spotlight-glide-in {
    0% {
      opacity: 0;
      transform: translateY(-18px) scale(0.985);
    }
    100% {
      opacity: 1;
      transform: translateY(0) scale(1);
    }
  }

  .spotlight-stage.exiting {
    animation: spotlight-glide-out 0.28s cubic-bezier(0.4, 0, 0.2, 1) both;
  }

  @keyframes spotlight-glide-out {
    0% {
      opacity: 1;
      transform: translateY(0) scale(1);
    }
    100% {
      opacity: 0;
      transform: translateY(-14px) scale(0.985);
    }
  }

  .spotlight-stage.drop-continue {
    animation: spotlight-continue-drop 0.32s cubic-bezier(0.4, 0, 0.2, 1) both;
  }

  @keyframes spotlight-continue-drop {
    0% {
      opacity: 1;
      transform: translateY(0) scale(1);
    }
    100% {
      opacity: 0;
      transform: translateY(70px) scale(0.96);
    }
  }

  .spotlight-hero-center {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    min-height: 350px;
    padding: 16px 12px;
    user-select: none;
    background: transparent !important;
  }

  .chat-hero-phrase-container {
    display: flex;
    align-items: center;
    justify-content: center;
    text-align: center;
    max-width: 400px;
    min-height: 44px;
    padding: 0 10px;
    position: relative;
    user-select: none;
    will-change: transform, opacity, filter;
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
    font-size: 22px;
    font-weight: 700;
    letter-spacing: -0.3px;
    color: var(--text, #ffffff);
    line-height: 1.35;
    text-align: center;
    margin: 0;
  }

  :global(.light-theme) .chat-hero-phrase {
    color: var(--text, #121212) !important;
    text-shadow: none !important;
  }

  .spotlight-messages-box {
    width: 100%;
    margin-bottom: 12px;
  }

  .spotlight-messages {
    max-height: 620px;
    overflow-y: auto;
    padding: 10px 4px 14px;
    display: flex;
    flex-direction: column;
    gap: 16px;
  }

  .message {
    display: flex;
    width: 100%;
    animation: msg-slide-in 0.35s var(--ease, ease) both;
  }

  @keyframes msg-slide-in {
    from { opacity: 0; transform: translateY(12px); }
    to { opacity: 1; transform: translateY(0); }
  }

  .message.user {
    display: flex !important;
    flex-direction: row !important;
    justify-content: flex-end !important;
    align-self: flex-end !important;
    width: 100% !important;
    margin-left: auto !important;
  }

  .user-stack {
    display: flex !important;
    flex-direction: column !important;
    align-items: flex-end !important;
    margin-left: auto !important;
    max-width: 82%;
  }

  .user-pill {
    width: fit-content;
    max-width: 100%;
    margin-left: auto;
    padding: 10px 16px;
    border-radius: 20px;
    border-bottom-right-radius: 7px;
    background: #181818;
    border: none !important;
    outline: none !important;
    box-shadow: none !important;
    color: #ededed;
    font-size: 14px;
    line-height: 1.55;
    user-select: text;
    white-space: pre-wrap;
    word-break: break-word;
  }

  .assistant-answer {
    width: 100%;
    color: #f0f0f0;
    font-size: 14px;
    line-height: 1.65;
    user-select: text;
  }

  .stats-row-spotlight {
    margin-top: 6px;
    display: flex;
    align-items: center;
  }

  .think-segment {
    margin: 4px 0 6px;
  }

  .think-head {
    display: flex;
    align-items: center;
    gap: 7px;
    width: fit-content;
    max-width: 100%;
    padding: 4px 6px;
    margin-left: -6px;
    border: none !important;
    outline: none !important;
    box-shadow: none !important;
    border-radius: 10px;
    background: none;
    cursor: pointer;
    user-select: none;
    transition: background 0.15s ease;
    animation: think-in 240ms ease;
  }

  @keyframes think-in {
    from { opacity: 0; transform: translateY(5px) scale(0.98); }
    to { opacity: 1; transform: translateY(0) scale(1); }
  }

  .think-head:hover { background: rgba(255, 255, 255, 0.04); }

  .think-icon {
    display: flex;
    align-items: center;
    color: #666666;
    transition: color 0.15s ease;
  }

  .think-head.active .think-icon { color: #999999; }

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
    70% {
      transform: translateY(0px) scaleY(1);
      opacity: 0.95;
    }
    100% {
      transform: translateY(18px) scaleY(0);
      opacity: 0.3;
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
      #6e6e6e 0%,
      #6e6e6e 36%,
      #ffffff 50%,
      #6e6e6e 64%,
      #6e6e6e 100%
    );
    background-size: 300% 100%;
    -webkit-background-clip: text;
    background-clip: text;
    color: transparent;
    animation: think-wave 3.2s linear infinite;
  }

  @keyframes think-wave {
    0% { background-position: 100% 0; }
    100% { background-position: -100% 0; }
  }

  .think-label.done {
    color: #777777;
  }

  .think-timer {
    font-family: var(--font-mono, monospace);
    font-size: 12px;
    color: #777777;
    font-weight: 500;
    font-variant-numeric: tabular-nums;
  }

  .think-chevron {
    display: flex;
    align-items: center;
    color: #666666;
    transition: transform 0.25s cubic-bezier(0.16, 1, 0.3, 1);
  }

  .think-chevron.open {
    transform: rotate(180deg);
  }

  .think-body {
    display: grid;
    grid-template-rows: 0fr;
    opacity: 0;
    transition:
      grid-template-rows 0.4s cubic-bezier(0.16, 1, 0.3, 1),
      opacity 0.35s cubic-bezier(0.16, 1, 0.3, 1),
      margin-top 0.4s cubic-bezier(0.16, 1, 0.3, 1);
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
    max-height: 280px;
    overflow-y: auto;
    padding: 6px 10px 8px 2px;
    font-size: 13px;
    line-height: 1.7;
    color: #7a7a7a;
    white-space: pre-wrap;
    word-break: break-word;
  }

  .web-search-segment,
  .web-fetch-segment,
  .calculator-segment {
    margin: 4px 0;
  }

  .typing-dots-wrap {
    display: flex;
    align-items: center;
    padding: 4px 0 6px;
  }

  .typing-dots {
    display: inline-flex;
    gap: 4px;
    padding: 4px 0;
  }
  .typing-dots span {
    width: 5px;
    height: 5px;
    border-radius: 50%;
    background: #888;
    animation: dot-pulse 1.2s infinite;
  }
  .typing-dots span:nth-child(2) { animation-delay: 0.15s; }
  .typing-dots span:nth-child(3) { animation-delay: 0.3s; }

  @keyframes dot-pulse {
    0%, 100% { opacity: 0.25; transform: translateY(0); }
    50% { opacity: 1; transform: translateY(-3px); }
  }

  .continue-smills-row {
    width: 100%;
    display: flex;
    justify-content: flex-end;
    align-items: center;
    margin-bottom: 6px;
    padding: 0 2px;
    box-sizing: border-box;
  }

  .btn-continue-smills {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    background: transparent !important;
    border: none !important;
    box-shadow: none !important;
    outline: none !important;
    color: #888888;
    font-size: 11.5px;
    font-weight: 500;
    padding: 2px 0;
    margin: 0;
    cursor: pointer;
    transition: color 0.18s ease;
    user-select: none;
  }

  .btn-continue-smills:hover {
    color: #ffffff;
    background: transparent !important;
    border: none !important;
    transform: none;
    box-shadow: none !important;
  }

  .ext-icon {
    display: flex;
    opacity: 0.85;
  }

  .spotlight-input-area {
    width: 100%;
    padding: 0;
  }

  .input-pill.zcode {
    width: 100%;
    margin: 0;
    display: flex;
    flex-direction: column;
    align-items: stretch;
    gap: 0;
    padding: 10px 12px 8px;
    background: #141414 !important;
    border: none !important;
    outline: none !important;
    border-radius: 22px;
    min-height: 72px;
    box-shadow: none !important;
    box-sizing: border-box;
  }

  .input-pill.zcode:focus-within {
    outline: none !important;
    border: none !important;
    box-shadow: none !important;
  }

  .ta-stage {
    position: relative;
    width: 100%;
    display: flex;
    flex-direction: column;
  }

  .ta-backdrop {
    position: absolute;
    inset: 0;
    padding: 4px 2px 6px;
    font-family: inherit;
    font-size: 14px;
    line-height: 1.5;
    color: #f2f2f2;
    white-space: pre-wrap;
    overflow-wrap: break-word;
    word-break: break-word;
    overflow: hidden;
    pointer-events: none;
    box-sizing: border-box;
    z-index: 0;
  }

  .input-pill.zcode .input-textarea {
    position: relative;
    z-index: 1;
    width: 100%;
    border: none;
    background: none;
    color: #f2f2f2;
    font-family: inherit;
    font-size: 14px;
    line-height: 1.5;
    resize: none;
    outline: none;
    min-height: 32px;
    max-height: 180px;
    padding: 4px 2px 6px;
    box-sizing: border-box;
  }

  .input-pill.zcode .input-textarea.has-search-tokens {
    color: transparent;
    caret-color: #f2f2f2;
  }

  .input-pill.zcode .input-textarea.has-search-tokens::selection {
    background: rgba(139, 155, 255, 0.3);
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
    color: #f2f2f2;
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

  @keyframes searchTokenIn {
    0% {
      opacity: 0.35;
    }
    100% {
      opacity: 1;
    }
  }

  .input-pill.zcode .input-textarea::placeholder {
    color: #555555;
  }

  .input-bottom {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    margin-top: 6px;
    width: 100%;
  }

  .input-left,
  .input-right {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .attach-wrap {
    position: relative;
    display: inline-flex;
    align-items: center;
  }

  .icon-btn {
    width: 36px;
    height: 36px;
    min-width: 36px;
    display: flex;
    align-items: center;
    justify-content: center;
    border: none;
    background: none;
    color: #555555;
    cursor: pointer;
    border-radius: 14px;
    transition: all 0.16s ease;
  }

  .icon-btn:hover {
    background: #1c1c1c;
    color: #f2f2f2;
  }

  .plus-rotor {
    display: flex;
    align-items: center;
    justify-content: center;
    transition: transform 0.3s cubic-bezier(0.34, 1.3, 0.5, 1);
  }

  .icon-btn.attach-btn.active .plus-rotor {
    transform: rotate(45deg);
  }

  :global(.plus-popover-menu.open-up) {
    position: absolute;
    bottom: calc(100% + 9px);
    left: -8px;
    width: 188px;
    z-index: 150;
  }

  .plus-menu-btn {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 7px 9px;
    background: none;
    border: none;
    color: #dedede;
    font-size: 12.5px;
    font-family: inherit;
    border-radius: 15px;
    cursor: pointer;
    width: 100%;
    text-align: left;
    transition: color 0.15s ease;
  }

  .plus-menu-btn:hover {
    color: #fff;
  }

  .plus-menu-btn.active-item {
    background: rgba(255, 255, 255, 0.1);
  }

  .plus-menu-btn.disabled-item {
    opacity: 0.42;
    cursor: not-allowed;
  }

  .plus-menu-btn.disabled-item:hover {
    background: none;
    color: #dedede;
  }

  .popover-item-hint {
    font-size: 10.5px;
    color: rgba(255, 255, 255, 0.5);
    margin-left: auto;
  }

  .popover-icon-box {
    display: flex;
    align-items: center;
    justify-content: center;
    width: 20px;
    height: 20px;
    color: #999;
  }

  .plus-menu-label {
    flex: 1;
  }

  .popover-item-check {
    display: flex;
    color: #fff;
  }

  .icon-btn.mic-btn {
    width: 33px;
    height: 33px;
    min-width: 33px;
    border-radius: 50%;
    display: flex;
    align-items: center;
    justify-content: center;
    color: #888888;
    background: transparent;
    cursor: pointer;
    border: none;
    transition: all 0.16s ease;
  }

  .icon-btn.mic-btn:hover {
    color: #ffffff;
    background: rgba(255, 255, 255, 0.08);
    transform: scale(1.05);
  }

  .icon-btn.mic-btn:active {
    transform: scale(0.96);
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
    opacity: 1 !important;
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
    transform: scale(0.9);
    will-change: opacity, transform;
    transition:
      opacity 360ms cubic-bezier(0.22, 1, 0.36, 1),
      transform 480ms cubic-bezier(0.34, 1.45, 0.5, 1);
  }

  .morph-arrow :global(svg) {
    display: block;
  }

  .icon-btn.send.ready:not(.generating) .morph-arrow {
    transform: scale(1);
  }

  .icon-btn.send.generating .morph-arrow {
    animation: send-arrow-launch 380ms linear forwards;
    pointer-events: none;
  }

  .icon-btn.send.returning .morph-arrow {
    animation: send-arrow-return 420ms cubic-bezier(0.22, 1, 0.36, 1) 120ms both;
  }

  @keyframes send-arrow-launch {
    0% {
      opacity: 1;
      transform: translateY(0) scale(1);
      animation-timing-function: cubic-bezier(0.22, 1, 0.36, 1);
    }
    28% {
      opacity: 1;
      transform: translateY(3.5px) scale(0.92);
      animation-timing-function: cubic-bezier(0.65, 0, 1, 0.45);
    }
    82% {
      opacity: 1;
      transform: translateY(-20px) scale(0.88);
    }
    100% {
      opacity: 0;
      transform: translateY(-28px) scale(0.82);
    }
  }

  @keyframes send-arrow-return {
    0% {
      opacity: 0;
      transform: translateY(7px) scale(0.76);
    }
    100% {
      opacity: 1;
      transform: translateY(0) scale(1);
    }
  }

  .morph-arrow.hidden {
    pointer-events: none;
  }

  .morph-stop {
    opacity: 0;
    transform: scale(0.35);
    pointer-events: none;
    will-change: opacity, transform;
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
    will-change: border-radius, transform;
  }

  :global(.light-theme) .icon-btn.send.generating .stop-shape {
    background: #ffffff;
  }

  .icon-btn.send.generating .stop-shape {
    animation:
      stop-dot-to-square 430ms cubic-bezier(0.22, 1, 0.36, 1) 190ms both,
      stop-loop 2.2s cubic-bezier(0.45, 0, 0.55, 1) 620ms infinite;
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
    transition: transform 280ms cubic-bezier(0.22, 1, 0.36, 1), opacity 220ms ease;
  }

  .context-circle-wrap {
    display: flex;
    align-items: center;
  }

  .context-circle {
    display: block;
  }

  .ctx-track {
    fill: none;
    stroke: rgba(255, 255, 255, 0.1);
    stroke-width: 2;
  }

  .ctx-progress {
    fill: none;
    stroke: #ffffff;
    stroke-width: 2;
    stroke-linecap: round;
    transition: stroke-dashoffset 0.3s ease;
  }

  .spotlight-error {
    margin: 0 0 10px;
    max-width: 760px;
    width: 100%;
  }

  .message-error {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 8px 14px;
    border-radius: 16px;
    background: rgba(255, 85, 102, 0.14);
    border: 1px solid rgba(255, 85, 102, 0.25);
    color: #ff5566;
    font-size: 12.5px;
  }
</style>
