<script lang="ts">
  import { onMount, onDestroy, tick } from 'svelte';
  import { get } from 'svelte/store';
  import { fade, fly } from 'svelte/transition';
  import { flip } from 'svelte/animate';
  import { cubicOut } from 'svelte/easing';
  import {
    chatStore,
    activeConversation,
    activeChatProjectId,
    isGenerating,
    chatTitling,
    chatResetNonce,
  } from '$lib/stores/chat';
  import { appearance, reloadAppearanceFromStorage } from '$lib/stores/appearance';
  import {
    appConfig,
    cloudModel,
    webSearchConfig,
    loadWebSearchConfig,
    reloadCloudModelFromStorage,
  } from '$lib/stores/config';
  import { engine, loadedCtx, refreshLibrary, models, startModel, stopModel } from '$lib/stores/engine';
  import { findUserProject } from '$lib/stores/projects';
  import { openrouterStore } from '$lib/stores/openrouterStore.svelte';
  import { groqStore } from '$lib/stores/groqStore.svelte';
  import { geminiStore } from '$lib/stores/geminiStore.svelte';
  import { reloadThinkingPrefsFromStorage } from '$lib/stores/thinking';
  import {
    modelSettings,
    reloadModelSettingsFromStorage,
    oneShotWebSearch,
    oneShotClearNonce,
    getEffectiveChatTools,
    buildSmillsSystemPrompt,
    assembleFullChatSystemPrompt,
    buildSamplingPayload,
    getSamplingSupportMap,
    setActiveSettingsChatId,
  } from '$lib/stores/modelSettings';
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
  } from '$lib/stores/chatStream';
  import { statusNotch, showNotchNotice, showNotchFromError, clearNotchByTag } from '$lib/stores/statusNotch';
  import AppWallpaper from '$lib/components/AppWallpaper.svelte';
  import ModelSelect from '$lib/components/ModelSelect.svelte';
  import Markdown from '$lib/components/Markdown.svelte';
  import Icon from '$lib/components/Icon.svelte';
  import SmillsLogo from '$lib/components/SmillsLogo.svelte';
  import PopoverTray from '$lib/components/PopoverTray.svelte';
  import ResponseStats from '$lib/components/ResponseStats.svelte';
  import WebSearch from '$lib/components/WebSearch.svelte';
  import WebFetch from '$lib/components/WebFetch.svelte';
  import FileWritePanel from '$lib/components/FileWritePanel.svelte';
  import CalculatorBlock from '$lib/components/CalculatorBlock.svelte';
  import FileTypeIcon from '$lib/components/FileTypeIcon.svelte';
  import ArrowPlaneMorph from '$lib/components/ArrowPlaneMorph.svelte';
  import ScramblePlaceholder from '$lib/components/ScramblePlaceholder.svelte';
  import ContextRing from '$lib/components/ContextRing.svelte';
  import ThinkingControl from '$lib/components/ThinkingControl.svelte';
  import MicButton from '$lib/components/MicButton.svelte';
  import DictationMirror from '$lib/components/DictationMirror.svelte';
  import VoiceDictationOverlay from '$lib/components/VoiceDictationOverlay.svelte';
  import SttModelPopover from '$lib/components/SttModelPopover.svelte';
  import { DictationController } from '$lib/audio/dictationController.svelte';
  import { animateScrollToBottom, type SmoothScrollHandle } from '$lib/utils/smoothScroll';
  import { formatShortTime, formatFullDateTime } from '$lib/utils/timeFormat';
  import { prepareStreamingSource } from '$lib/markdown';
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
    ChatAttachment,
    ChatMessage,
    ThinkingBlock,
    FileWriteRun,
    WebSearchRun,
    WebFetchRun,
    CalculatorRun,
  } from '$lib/types';

  interface RagChunk {
    id: number;
    source: string;
    content: string;
    start_char: number;
    end_char: number;
  }

  const MAX_ATTACHMENTS = 10;
  const ALL_ACCEPT_EXTS =
    '.png,.jpg,.jpeg,.webp,.gif,.bmp,.mp4,.webm,.mov,.mkv,.avi,.m4v,.mp3,.wav,.ogg,.m4a,.flac,.aac,.opus,.pdf,.txt,.md,.csv,.tsv,.json,.jsonl,.xml,.yaml,.yml,.toml,.ini,.env,.log,.sql,.py,.js,.jsx,.ts,.tsx,.svelte,.vue,.html,.css,.scss,.rs,.go,.java,.kt,.c,.cpp,.h,.hpp,.cs,.php,.rb,.sh,.bat,.ps1';

  const HERO_PHRASES = [
    "What's going on?!",
    'What brought you here?',
    'My prompts will die with my hard drive',
    'Local models are the best thing in the world!',
    'Wait, this runs without internet?!',
    'Will an NVIDIA GT 720 run this?',
    'Smills? What even is that?',
    'Why did I even download this?',
    'No SMS, no sign-ups, no loans',
    "Are we sure we don't need the neighbor's Wi-Fi?",
    'Wait, how does this even work?',
    'Why does my PC case smell like fresh barbecue?',
    'OOM? Owls Operating Mice?',
    "Mom, look, I'm a datacenter now!",
    'Can my toaster run a 2.8T model?',
    'My cooling fans just reached orbital velocity...',
  ];

  let phraseQueue = $state<string[]>([]);
  let currentPhrase = $state('');
  let currentPhraseChars = $state<{ ch: string; key: number }[]>([]);
  let phraseKeyCounter = 0;
  let heroPhraseTimer: ReturnType<typeof setInterval> | null = null;
  let phraseSwapTimer: ReturnType<typeof setTimeout> | null = null;
  let phraseExiting = $state(false);

  function shufflePhrases(arr: string[]): string[] {
    const copy = [...arr];
    for (let i = copy.length - 1; i > 0; i--) {
      const j = Math.floor(Math.random() * (i + 1));
      [copy[i], copy[j]] = [copy[j], copy[i]];
    }
    return copy;
  }

  function setPhraseText(text: string) {
    currentPhrase = text;
    currentPhraseChars = text.split('').map(ch => ({
      ch,
      key: ++phraseKeyCounter,
    }));
  }

  function advanceHeroPhrase() {
    phraseExiting = true;
    if (phraseSwapTimer) clearTimeout(phraseSwapTimer);
    phraseSwapTimer = setTimeout(() => {
      phraseSwapTimer = null;
      if (phraseQueue.length === 0) {
        phraseQueue = shufflePhrases(HERO_PHRASES);
      }
      const next = phraseQueue.shift() || HERO_PHRASES[0];
      setPhraseText(next);
      phraseExiting = false;
    }, 450);
  }

  function initHeroPhrases() {
    if (phraseSwapTimer) {
      clearTimeout(phraseSwapTimer);
      phraseSwapTimer = null;
    }
    phraseQueue = shufflePhrases(HERO_PHRASES);
    const first = phraseQueue.shift() || HERO_PHRASES[0];
    setPhraseText(first);
    phraseExiting = false;
    if (heroPhraseTimer) clearInterval(heroPhraseTimer);
    heroPhraseTimer = setInterval(advanceHeroPhrase, 5000);
  }

  let inputText = $state('');
  let textareaEl = $state<HTMLTextAreaElement>();
  let sizerEl = $state<HTMLDivElement | null>(null);
  let taStageEl = $state<HTMLDivElement | null>(null);
  let taHeight = $state(32);
  let taCanScroll = $state(false);

  let stageEl = $state<HTMLDivElement>();
  let cardEl = $state<HTMLDivElement>();
  let heroPhraseContainerEl = $state<HTMLDivElement | null>(null);
  let composerAreaEl = $state<HTMLDivElement | null>(null);
  let composerPillEl = $state<HTMLDivElement | null>(null);
  let messagesEl = $state<HTMLDivElement>();
  let fileInput = $state<HTMLInputElement>();

  let errorNotice = $state('');
  let animState = $state<'hidden' | 'entering' | 'idle' | 'exiting' | 'continue-drop'>('hidden');
  let wallpaperReady = $state(true);
  let openedAt = $state(0);
  let entranceTimer: ReturnType<typeof setTimeout> | null = null;
  let exitTimer: ReturnType<typeof setTimeout> | null = null;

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
  let scrollScheduled = false;

  let attachments = $state<ChatAttachment[]>([]);
  let isDraggingOver = $state(false);
  let dragEnterDepth = 0;
  let lazyMediaUrls = $state<Record<string, string>>({});
  const pendingMediaLoads = new Set<string>();
  let previewImage = $state<{ url: string; name: string; kind: 'image' | 'video' } | null>(null);
  let zoomLevel = $state(1);

  let mirrorEl = $state<HTMLElement | null>(null);
  let caretAnchorEl = $state<HTMLElement | null>(null);
  let dictationOverlay = $state<{ spawnCharSparks: (el: HTMLElement) => void } | null>(null);

  const dictation = new DictationController({
    getInputText: () => inputText,
    setInputText: next => {
      inputText = next;
    },
    onTextUpdated: () => {
      void tick().then(() => {
        syncTextareaHeight();
        updateWindowHeight();
      });
    },
    onError: msg => {
      if (msg) errorNotice = msg;
    },
  });

  let plusMenuOpen = $state(false);
  let searchTokens = $state<SearchToken[]>([]);
  let nextSearchTokenId = 1;
  let prevInputText = '';
  let savedCursorPos = $state<number | null>(null);
  let hoveredSearchTokenId = $state<number | null>(null);
  let backdropEl = $state<HTMLDivElement | null>(null);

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

  let nowTick = $state(Date.now());
  let ticker: ReturnType<typeof setInterval> | null = null;
  let invokeFn: ((cmd: string, args?: Record<string, unknown>) => Promise<unknown>) | null = null;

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

  $effect(() => {
    if ($engine.running || $cloudModel) {
      clearNotchByTag('no-model');
      if (errorNotice.includes('No local model') || errorNotice.includes('No AI model')) {
        errorNotice = '';
      }
    }
  });

  $effect(() => {
    setActiveSettingsChatId($activeConversation?.id ?? null);
  });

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
      heroEnterIds = {};
      leavingHeroPhrase = null;
      void tick().then(() => {
        updateScrollBottomState();
        updateWindowHeight();
      });
    }
    lastConvId = id;
    lastResetNonce = nonce;
  });

  function usingCloud(): boolean {
    return Boolean($cloudModel);
  }

  function syncTextareaHeight() {
    if (!sizerEl) return;
    const raw = Math.ceil(sizerEl.scrollHeight);
    const maxH = 160;
    const minH = attachments.length > 0 ? 26 : 32;
    const clamped = Math.min(maxH, Math.max(minH, raw));
    if (clamped !== taHeight) taHeight = clamped;
    taCanScroll = raw > maxH;
    if (textareaEl) {
      textareaEl.style.height = `${clamped}px`;
    }
  }

  function autoResize() {
    syncTextareaHeight();
  }

  let lastReportedHeight = 0;
  function updateWindowHeight() {
    if (!stageEl || !invokeFn) return;
    const rect = stageEl.getBoundingClientRect();
    const needed = Math.ceil(rect.height + 42);
    const maxScreenH =
      typeof window !== 'undefined' && window.screen?.availHeight
        ? Math.max(580, window.screen.availHeight - 24)
        : 880;
    const minH = activeDropdown ? 570 : 560;
    const clamped = Math.min(Math.min(880, maxScreenH), Math.max(minH, needed));

    if (Math.abs(clamped - lastReportedHeight) > 4) {
      lastReportedHeight = clamped;
      invokeFn('spotlight_resize', { width: 560, height: clamped }).catch(() => {});
    }
  }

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
              { transform: 'rotate(90deg)' },
            ]
          : [
              { transform: `rotate(${a0}deg)`, easing: JAM },
              { transform: 'rotate(96deg)', offset: 0.82, easing: SOFT },
              { transform: 'rotate(90deg)' },
            ];
    } else {
      const s = currentRotAngle(rotor);
      let end = s > 0 ? Math.ceil(s / 360) * 360 : 0;
      if (end - s < 150) end += 360;
      const travel = end - s;
      kf = [
        { transform: `rotate(${s}deg)`, easing: 'cubic-bezier(.25, 0, .25, 1)' },
        { transform: `rotate(${end + 4}deg)`, offset: 0.9, easing: SOFT },
        { transform: `rotate(${end}deg)` },
      ];
      const anim = rotor.animate(kf, { duration: 320 + Math.round(travel * 1.5), fill: 'forwards' });
      (rotor as WithAnim)._plusAnim = anim;
      return;
    }

    const anim = rotor.animate(kf, { duration: 520, fill: 'forwards' });
    (rotor as WithAnim)._plusAnim = anim;
  }

  function togglePlusMenu(e: MouseEvent) {
    e.stopPropagation();
    if (!plusMenuOpen) {
      savedCursorPos = textareaEl?.selectionStart ?? inputText.length;
    }
    plusMenuOpen = !plusMenuOpen;
  }

  function handleUploadFiles() {
    plusMenuOpen = false;
    void pickFile();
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
    syncTextareaHeight();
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
    syncTextareaHeight();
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
    syncTextareaHeight();
    if (textareaEl) {
      textareaEl.focus();
      textareaEl.setSelectionRange(res.caretPos, res.caretPos);
    }
  }

  async function invoke<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
    if (!invokeFn) throw new Error('Desktop app required');
    return (await invokeFn(cmd, args)) as T;
  }

  function fileToBase64(file: File): Promise<string> {
    return new Promise((resolve, reject) => {
      const reader = new FileReader();
      reader.onload = () => resolve(String(reader.result || ''));
      reader.onerror = () => reject(new Error('Failed to read file'));
      reader.readAsDataURL(file);
    });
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
        errorNotice = String(e);
        return;
      }
    }
    if (!url) return;
    zoomLevel = 1;
    previewImage = { url, name: att.name, kind: att.kind === 'video' ? 'video' : 'image' };
  }

  function closeImagePreview() {
    previewImage = null;
    zoomLevel = 1;
  }

  async function addSavedAttachment(saved: ChatAttachment) {
    if (attachments.length >= MAX_ATTACHMENTS) {
      errorNotice = `You can attach up to ${MAX_ATTACHMENTS} files per message.`;
      return;
    }
    if (attachments.some(a => a.name === saved.name && a.sizeBytes === saved.sizeBytes)) {
      errorNotice = `"${saved.name}" is already attached.`;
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
    errorNotice = '';
    attachments = [...attachments, saved];
    await tick();
    syncTextareaHeight();
    updateWindowHeight();
  }

  async function attachFromFile(file: File, fallbackName?: string) {
    if (attachments.length >= MAX_ATTACHMENTS) {
      errorNotice = `You can attach up to ${MAX_ATTACHMENTS} files per message.`;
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
      errorNotice = String(e);
    }
  }

  async function attachFromPath(filePath: string) {
    try {
      const saved = await invoke<ChatAttachment>('save_chat_attachment', {
        sourcePath: filePath,
      });
      await addSavedAttachment(saved);
    } catch (e) {
      errorNotice = String(e);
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

  async function onFileChosen(event: Event) {
    const input = event.target as HTMLInputElement;
    const files = Array.from(input.files || []);
    input.value = '';
    for (const file of files) {
      if (attachments.length >= MAX_ATTACHMENTS) break;
      await attachFromFile(file);
    }
  }

  function removeAttachment(id: string) {
    attachments = attachments.filter(a => a.id !== id);
    void tick().then(() => {
      syncTextareaHeight();
      updateWindowHeight();
    });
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

  let activeDropdown = $state<'chats' | 'models' | null>(null);
  let closeDropdownTimer: ReturnType<typeof setTimeout> | null = null;
  let isPinnedOpen = $state(false);

  let searchQuery = $state('');
  let chatListEl = $state<HTMLDivElement | null>(null);
  let dropdownChatCanScrollTop = $state(false);
  let dropdownChatCanScrollBottom = $state(false);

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
    dropdownChatCanScrollTop = scrollTop > 4;
    dropdownChatCanScrollBottom = scrollHeight - scrollTop - clientHeight > 4;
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
    void tick().then(() => {
      if (type === 'chats') checkChatScrollFades();
      if (type === 'models') checkModelScrollFades();
      updateWindowHeight();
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
      void tick().then(() => {
        if (type === 'chats') checkChatScrollFades();
        if (type === 'models') checkModelScrollFades();
        updateWindowHeight();
      });
    }
  }

  function selectSpotlightChat(id: string) {
    chatStore.selectChat(id);
    activeDropdown = null;
    isPinnedOpen = false;
    void tick().then(() => {
      scrollToBottom(true);
      updateWindowHeight();
    });
  }

  function createNewChat() {
    chatStore.newConversation();
    activeDropdown = null;
    isPinnedOpen = false;
    void tick().then(() => {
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
          startedAt: $thinkingStartStore[msg.id] ?? msg.timestamp - 1000,
          durationMs: thinkingDurationMs(msg),
          isStreaming: isLegacyStreaming,
        },
        startedAt: $thinkingStartStore[msg.id] ?? msg.timestamp - 1000,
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
            (wf.displayUrl && wf.displayUrl.trim().length > 0),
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
        if (before.length <= full.length && full.startsWith(before)) {
          currentIdx = before.length;
        }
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
    if (remaining.trim() || (msg.isStreaming && $batchBuffersStore[msg.id])) {
      segments.push({ type: 'text', content: remaining });
    }
    return segments;
  }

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
      : $modelSettings.systemPrompt.trim()
        ? estimateTokens($modelSettings.systemPrompt.trim())
        : 0,
  );
  const systemTokens = $derived(smillsSystemTokens + userSystemTokens);
  const toolsTokens = $derived(effectiveEnabledTools.length === 0 ? 0 : ctxBreakdown.toolsTokens);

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
        if (cached) total += cached.content;
        else if (m.content) total += estimateTokens(m.content) + 4;
        if (Array.isArray(m.attachments)) {
          for (const att of m.attachments) total += estimateAttachmentTokens(att);
        }
      }
    }
    for (const a of attachments) {
      if (a) total += estimateAttachmentTokens(a);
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
        let msgReasoning = cached ? cached.reasoning : m.reasoning ? estimateTokens(m.reasoning) : 0;
        let msgAnswer = cached ? cached.content : m.content ? estimateTokens(m.content) + 4 : 0;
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

  function estimateChatToolOutputTokens(msg: ChatMessage): number {
    let total = 0;
    if (msg.webSearches) {
      for (const ws of msg.webSearches) {
        for (const r of ws.results ?? []) {
          total += estimateTokens(`${r.title ?? ''} ${r.url ?? ''} ${r.snippet ?? ''} ${r.date ?? ''}`);
        }
        for (const sr of ws.subResults ?? []) {
          for (const r of sr.results ?? []) {
            total += estimateTokens(`${r.title ?? ''} ${r.url ?? ''} ${r.snippet ?? ''} ${r.date ?? ''}`);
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
        for (const q of ws.queries ?? []) total += estimateTokens(q);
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
    for (const m of $activeConversation?.messages ?? []) total += estimateChatToolOutputTokens(m);
    return total;
  });
  const storedChatToolCallTokens = $derived.by(() => {
    let total = 0;
    for (const m of $activeConversation?.messages ?? []) total += estimateChatToolCallTokens(m);
    return total;
  });

  const rawAnswerTokens = $derived(Math.max(modelTokenSplit.answer, storedChatToolCallTokens));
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
    Math.max(
      storedChatToolOutputTokens,
      (latestAssistantWithStats?.stats as any)?.last_round_tool_output_tokens ?? 0,
    ),
  );
  const lastRoundPromptTokens = $derived(
    (latestAssistantWithStats?.stats as any)?.last_round_prompt_tokens ?? lastPromptTokens,
  );
  const rawLastRoundCachedTokens = $derived(
    (latestAssistantWithStats?.stats as any)?.last_round_cached_tokens ?? lastCachedTokens,
  );
  const rawContextUsed = $derived(
    systemTokens + toolsTokens + toolOutputTokens + userTokens + rawAnswerTokens + thinkingTokens,
  );
  const contextGap = $derived(
    lastRoundPromptTokens > rawContextUsed && attachments.length === 0
      ? lastRoundPromptTokens - rawContextUsed
      : 0,
  );
  const answerTokens = $derived(rawAnswerTokens + contextGap);
  const contextUsed = $derived(
    systemTokens + toolsTokens + toolOutputTokens + userTokens + answerTokens + thinkingTokens,
  );
  const lastRoundCachedTokens = $derived(Math.min(rawLastRoundCachedTokens, contextUsed));

  $effect(() => {
    const cm = ($cloudModel || '').trim();
    if (!cm) return;
    if (cm.startsWith('groq:')) void groqStore.ensureInitialized();
    else if (cm.startsWith('gemini:')) void geminiStore.ensureInitialized();
    else void openrouterStore.ensureInitialized();
  });

  const contextMax = $derived.by(() => {
    const cm = ($cloudModel || '').trim();
    if (cm) {
      if (cm.startsWith('groq:')) {
        const id = cm.slice(5).trim();
        return groqStore.models.find(m => m.id === id)?.context_length || 131072;
      }
      if (cm.startsWith('gemini:')) {
        const id = cm.slice(7).trim();
        return geminiStore.models.find(m => m.id === id)?.context_length || 1048576;
      }
      const id = cm.startsWith('openrouter:') ? cm.slice(11).trim() : cm;
      return openrouterStore.models.find(m => m.id === id)?.context_length || 128000;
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

  const contextLabel = $derived(
    `${fmtTokens(contextUsed)} / ${fmtTokens(contextMax)} (${contextPct.toFixed(1)}%)`,
  );

  // Message actions (Copy, Regenerate, Attempt switcher, User edit/copy, Stopped text)
  let actionStage = $state<Record<string, { switcher: boolean; copy: boolean; regen: boolean }>>({});
  let instantActions = $state<Record<string, boolean>>({});
  const finishedActionIds = new Set<string>();
  const actionTimers = new Map<string, ReturnType<typeof setTimeout>[]>();
  let copyDone = $state<Record<string, boolean>>({});
  let regenSpinning = $state<Record<string, boolean>>({});
  let fadingMsg = $state<Record<string, boolean>>({});
  let switchingMsg = $state<Record<string, boolean>>({});

  let userActionsVisible = $state<Record<string, boolean>>({});
  const userActionTimers = new Map<string, ReturnType<typeof setTimeout>[]>();
  let userTimeHoverId = $state<string | null>(null);
  let userCopyDone = $state<Record<string, boolean>>({});
  let editingId = $state<string | null>(null);
  let editDraft = $state('');
  let editTextareaEl = $state<HTMLTextAreaElement>();
  let editedFlash = $state<Record<string, boolean>>({});
  let instantStopped = $state<Record<string, boolean>>({});
  const finishedStoppedIds = new Set<string>();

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
      timers.push(setTimeout(() => (actionStage[msg.id] = { switcher: true, copy: true, regen: false }), 160));
      timers.push(setTimeout(() => (actionStage[msg.id] = { switcher: true, copy: true, regen: true }), 320));
    } else {
      actionStage[msg.id] = { switcher: false, copy: true, regen: false };
      timers.push(setTimeout(() => (actionStage[msg.id] = { switcher: false, copy: true, regen: true }), 180));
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
    if (!msg.attempts && $activeConversation) {
      chatStore.ensureAttempts($activeConversation.id, msg.id);
      return;
    }
    const fallbackTimer = setTimeout(() => revealActions(msg), 2600);
    actionTimers.set(msg.id, [fallbackTimer]);
  }

  $effect(() => {
    const conv = $activeConversation;
    if (!conv || !Array.isArray(conv.messages)) return;
    for (const m of conv.messages) {
      if (m && m.role === 'assistant' && !m.isStreaming && !actionStage[m.id]) {
        scheduleActions(m);
      }
      if (m && m.wasStopped && $stoppedTypedStore[m.id] === undefined) {
        if (finishedStoppedIds.has(m.id)) {
          instantStopped[m.id] = true;
          stoppedTypedStore.update(s => ({ ...s, [m.id]: 'The generation was stopped by you!' }));
          continue;
        }
        finishedStoppedIds.add(m.id);
        setTimeout(() => typeStoppedText(m.id), 180);
        stoppedTypedStore.update(s => ({ ...s, [m.id]: '' }));
      }
    }
  });

  async function copyText(text: string) {
    try {
      await navigator.clipboard.writeText(text);
    } catch {
      const ta = document.createElement('textarea');
      ta.value = text;
      document.body.appendChild(ta);
      ta.select();
      document.execCommand('copy');
      ta.remove();
    }
  }

  async function handleCopy(msg: ChatMessage) {
    if (copyDone[msg.id]) return;
    await copyText(msg.content);
    copyDone[msg.id] = true;
    setTimeout(() => (copyDone[msg.id] = false), 1800);
  }

  async function handleCopyUser(msg: ChatMessage) {
    if (userCopyDone[msg.id]) return;
    await copyText(msg.content);
    userCopyDone[msg.id] = true;
    setTimeout(() => (userCopyDone[msg.id] = false), 1800);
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
      e.stopPropagation();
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
    const cur = msg.userVersionIndex ?? msg.userVersions.length - 1;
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
    if (!draft || draft === msg.content) {
      cancelEdit();
      return;
    }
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

  async function handleRegenerate(msg: ChatMessage, fromEdit = false) {
    if ($isGenerating || !msg || !$activeConversation) return;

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
    let targetUserMsg: ChatMessage | null = null;
    for (let i = idx - 1; i >= 0; i--) {
      if (conv.messages[i].role === 'user') {
        targetUserMsg = conv.messages[i];
        break;
      }
    }
    if (!targetUserMsg?.content) {
      fadingMsg[msg.id] = false;
      return;
    }

    scrollToBottom(true);
    await new Promise(r => setTimeout(r, 320));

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
    if (dist > 110) showScrollBottom = true;
    else if (dist < 40) showScrollBottom = false;
  }

  function tryDismissScrollBtn() {
    if (scrollFlightDone && scrollAnimDone) {
      showScrollBottom = false;
    }
  }

  function scrollBtnBlurIn(_node: HTMLElement, { duration = 240 }: { duration?: number } = {}) {
    return {
      duration,
      easing: cubicOut,
      css: (t: number) =>
        `opacity: ${t}; filter: blur(${((1 - t) * 6).toFixed(2)}px); transform: translateY(${((1 - t) * 8).toFixed(2)}px) scale(${(0.88 + 0.12 * t).toFixed(3)});`,
    };
  }

  function scrollBtnBlurOut(_node: HTMLElement, { duration = 300 }: { duration?: number } = {}) {
    return {
      duration,
      easing: cubicOut,
      css: (t: number) =>
        `opacity: ${t}; filter: blur(${((1 - t) * 8).toFixed(2)}px); transform: translateY(${((1 - t) * 14).toFixed(2)}px) scale(${(0.84 + 0.16 * t).toFixed(3)}); pointer-events: none;`,
    };
  }

  function groupPhraseWords(chars: { ch: string; key: number }[]) {
    const groups: { key: number; isSpace: boolean; items: { ch: string; key: number; idx: number }[] }[] = [];
    let current: { ch: string; key: number; idx: number }[] = [];
    chars.forEach((c, idx) => {
      if (c.ch === ' ') {
        if (current.length > 0) {
          groups.push({ key: current[0].key, isSpace: false, items: current });
          current = [];
        }
        groups.push({ key: c.key, isSpace: true, items: [{ ...c, idx }] });
      } else {
        current.push({ ...c, idx });
      }
    });
    if (current.length > 0) {
      groups.push({ key: current[0].key, isSpace: false, items: current });
    }
    return groups;
  }

  const currentPhraseWords = $derived(groupPhraseWords(currentPhraseChars));
  const leavingPhraseWords = $derived(
    leavingHeroPhrase ? groupPhraseWords(leavingHeroPhrase.chars) : [],
  );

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
  }

  $effect(() => {
    const el = messagesEl;
    if (!el) return;
    const onManualScroll = () => cancelSmoothScroll();
    el.addEventListener('wheel', onManualScroll, { passive: true });
    el.addEventListener('touchstart', onManualScroll, { passive: true });
    let raf = 0;
    const ro = new ResizeObserver(() => {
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

  async function initNewSpotlightChat(forceReset = false) {
    const now = Date.now();
    if (!forceReset && openedAt > 0 && now - openedAt < 900) {
      return;
    }
    openedAt = now;
    if (exitTimer) {
      clearTimeout(exitTimer);
      exitTimer = null;
    }
    if (entranceTimer) clearTimeout(entranceTimer);

    reloadAppearanceFromStorage();
    reloadCloudModelFromStorage();
    reloadModelSettingsFromStorage();
    reloadThinkingPrefsFromStorage();

    if (!$isGenerating && (!$activeConversation || ($activeConversation.messages && $activeConversation.messages.length > 0))) {
      chatStore.newConversation();
    }
    inputText = '';
    prevInputText = '';
    searchTokens = [];
    hoveredSearchTokenId = null;
    attachments = [];
    errorNotice = '';
    clearNotchByTag('chat-notice');
    clearNotchByTag('no-model');

    initHeroPhrases();

    wallpaperReady = true;
    animState = 'hidden';
    await tick();
    void stageEl?.offsetWidth;
    animState = 'entering';
    textareaEl?.focus();
    syncTextareaHeight();
    updateWindowHeight();

    entranceTimer = setTimeout(() => {
      entranceTimer = null;
      if (animState === 'entering') animState = 'idle';
      textareaEl?.focus();
      syncTextareaHeight();
      updateWindowHeight();
    }, 980);
  }

  function triggerExit(force = false) {
    if (animState === 'hidden' || animState === 'exiting' || animState === 'continue-drop') return;
    if (!force && Date.now() - openedAt < 1200) return;
    if (dictation.state === 'listening') void dictation.stopAndFinalize();
    else if (dictation.state === 'loading') dictation.abortAndFlush();

    activeDropdown = null;
    isPinnedOpen = false;
    plusMenuOpen = false;
    animState = 'exiting';
    if (exitTimer) clearTimeout(exitTimer);
    exitTimer = setTimeout(async () => {
      exitTimer = null;
      animState = 'hidden';
      if (invokeFn) {
        await invokeFn('spotlight_hide');
      }
    }, 300);
  }

  async function handleContinueInSmills() {
    if (animState === 'hidden' || animState === 'continue-drop' || !$activeConversation) return;
    animState = 'continue-drop';
    chatStore.flushSave();

    const conversationId = $activeConversation.id;

    setTimeout(async () => {
      animState = 'hidden';
      if (invokeFn) {
        await invokeFn('spotlight_continue_in_smills', { conversationId });
      }
    }, 340);
  }

  function handleSendBtnClick() {
    if ($isGenerating) {
      void handleStop();
    } else if (canSend) {
      void handleSend();
    }
  }

  async function handleSend() {
    const text = inputText.trim();
    if ((!text && attachments.length === 0) || $isGenerating) return;

    errorNotice = '';
    clearNotchByTag('chat-notice');
    clearNotchByTag('no-model');

    if (!usingCloud() && !$engine.running) {
      errorNotice = $engine.binary_found
        ? 'No local model running. Select a model or start one above.'
        : 'Local AI engine is missing. Install it in Smills Settings.';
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
          errorNotice = usingCloud()
            ? 'Selected cloud model does not support image input.'
            : 'Current local model has no vision projector (mmproj) loaded.';
          return;
        }
        if (attachments.some(a => a.kind === 'video') && !mods.includes('video')) {
          errorNotice = 'Selected model does not support video input.';
          return;
        }
        if (attachments.some(a => a.kind === 'audio') && !mods.includes('audio')) {
          errorNotice = 'Selected model does not support audio input.';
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
    const startPillRect = wasEmptyHero ? composerPillEl?.getBoundingClientRect() ?? null : null;
    const userMsgId = crypto.randomUUID();
    const assistantMsgId = crypto.randomUUID();

    if (wasEmptyHero) {
      const cRect = cardEl?.getBoundingClientRect();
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
      heroEnterIds = {
        [userMsgId]: 'user',
        [assistantMsgId]: 'assistant',
      };
    }

    const pendingAttachments = [...attachments];
    attachments = [];
    const preparedAttachments =
      pendingAttachments.length > 0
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
    syncTextareaHeight();
    await tick();
    scrollToBottom(true);
    updateWindowHeight();

    if (wasEmptyHero && startPillRect && composerAreaEl && composerPillEl) {
      const endPillRect = composerPillEl.getBoundingClientRect();
      const dx =
        startPillRect.left +
        startPillRect.width / 2 -
        (endPillRect.left + endPillRect.width / 2);
      const dy = startPillRect.bottom - endPillRect.bottom;
      const sx = startPillRect.width / Math.max(1, endPillRect.width);
      const midScaleX = 1 - (1 - sx) * 0.5;

      composerAreaEl.getAnimations().forEach(a => a.cancel());
      composerAreaEl.style.transformOrigin = 'center bottom';
      composerAreaEl.animate(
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
          duration: 600,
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
        source: 'spotlight',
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
      chatStore.setMessageSources(
        activeId,
        assistantMsgId,
        preparedAttachments.map(a => a.name),
      );
    }
    payload.unshift({ role: 'system', content: fullSystemPrompt });
    if (usedWebSearch) {
      appendWebSearchDirective(payload);
    }

    await startChatGeneration({
      convId: activeId,
      assistantMsgId,
      assistantStartTs,
      payload,
      cloud: activeCloud,
      enabledTools: turnEnabledTools,
      sampling: turnSampling,
    });
  }

  async function handleStop() {
    if (!$isGenerating) return;
    await stopChatGeneration();
  }

  function handleKeydown(e: KeyboardEvent) {
    if (e.key === 'Escape') {
      if (previewImage) {
        e.preventDefault();
        closeImagePreview();
        return;
      }
      if (plusMenuOpen) {
        e.preventDefault();
        plusMenuOpen = false;
        return;
      }
      if (dictation.popoverOpen) {
        e.preventDefault();
        dictation.closePopover();
        return;
      }
      if (dictation.state === 'listening') {
        e.preventDefault();
        void dictation.stopAndFinalize();
        return;
      }
      if (dictation.state === 'loading') {
        e.preventDefault();
        dictation.abortAndFlush();
        return;
      }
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
      if (dictation.isDictating && inputText.trim()) {
        dictation.abortAndFlush();
      }
      void handleSend();
    }
  }

  function handleGlobalKeydown(e: KeyboardEvent) {
    if (e.key === 'Escape') {
      if (previewImage) {
        e.preventDefault();
        closeImagePreview();
        return;
      }
      if (plusMenuOpen) {
        plusMenuOpen = false;
        return;
      }
      if (dictation.popoverOpen) {
        dictation.closePopover();
        return;
      }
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
    const target = e.target as HTMLElement | null;
    if (activeDropdown) {
      if (!target?.closest('.spotlight-top-pill') && !target?.closest('.spotlight-dropdown-panel')) {
        activeDropdown = null;
        isPinnedOpen = false;
      }
    }
    if (plusMenuOpen && !target?.closest('.attach-wrap')) {
      plusMenuOpen = false;
    }
    if (dictation.popoverOpen && !target?.closest('[data-stt-popover="true"]') && !target?.closest('.mic-btn')) {
      dictation.closePopover();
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

    reloadAppearanceFromStorage();
    reloadCloudModelFromStorage();
    reloadModelSettingsFromStorage();
    reloadThinkingPrefsFromStorage();
    void loadWebSearchConfig();
    refreshLibrary();

    void initChatStreamListeners('spotlight');
    registerChatUiCallbacks({
      scrollToBottom,
      scrollReasoning,
      markBulbStopping,
    });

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
        void initNewSpotlightChat(false);
      }).then(track);

      listen('spotlight-animate-exit', () => {
        triggerExit(false);
      }).then(track);

      listen('spotlight-blur', () => {
        triggerExit(false);
      }).then(track);
    });

    void initNewSpotlightChat(false);

    return () => {
      disposed = true;
      unregisterChatUiCallbacks();
      dictation.destroy();
      mountUnsubs.forEach(u => u());
      if (heroPhraseTimer) clearInterval(heroPhraseTimer);
      if (phraseSwapTimer) clearTimeout(phraseSwapTimer);
      if (leavingPhraseTimer) clearTimeout(leavingPhraseTimer);
      if (entranceTimer) clearTimeout(entranceTimer);
      if (exitTimer) clearTimeout(exitTimer);
      if (ticker) clearInterval(ticker);
      if (arrowReturnTimer) clearTimeout(arrowReturnTimer);
      if (ctxBreakdownTimer) clearTimeout(ctxBreakdownTimer);
      actionTimers.forEach(arr => arr.forEach(clearTimeout));
      actionTimers.clear();
      userActionTimers.forEach(arr => arr.forEach(clearTimeout));
      userActionTimers.clear();
      cancelSmoothScroll();
      window.removeEventListener('keydown', handleGlobalKeydown);
      window.removeEventListener('click', handleDocumentClick);
    };
  });

  $effect(() => {
    const el = stageEl;
    if (!el || typeof ResizeObserver === 'undefined') return;
    const ro = new ResizeObserver(() => {
      updateWindowHeight();
    });
    ro.observe(el);
    return () => ro.disconnect();
  });

  onDestroy(() => {
    if (arrowReturnTimer) clearTimeout(arrowReturnTimer);
  });

  const hasMessages = $derived(
    Boolean($activeConversation?.messages && $activeConversation.messages.length > 0),
  );
  const topTitleState = $derived(
    $activeConversation?.id ? $chatTitling[$activeConversation.id] : undefined,
  );
  const topTitleText = $derived($activeConversation?.title || 'New Chat');
  const activeErrorBanner = $derived(
    errorNotice ||
      ($statusNotch.active && $statusNotch.kind === 'error'
        ? [$statusNotch.title, $statusNotch.description].filter(Boolean).join(': ')
        : ''),
  );
  const isTransparentBg = $derived($appearance.bgType === 'transparent');
</script>

<div
  class="spotlight-viewport"
  role="presentation"
  onclick={e => {
    if (e.target === e.currentTarget) {
      triggerExit(true);
    }
  }}
>
  <div
    class="spotlight-stage"
    class:hidden={animState === 'hidden'}
    class:entering={animState === 'entering'}
    class:exiting={animState === 'exiting'}
    class:drop-continue={animState === 'continue-drop'}
    bind:this={stageEl}
    role="presentation"
    onclick={e => e.stopPropagation()}
  >
      <div
        class="spotlight-top-pill"
        class:is-glass={$appearance.sidebarTransparent}
        class:is-transparent-mode={isTransparentBg}
      >
        <div class="pill-face-item" aria-hidden="true">
          <div class="pill-face-img"><SmillsLogo size={22} /></div>
        </div>

        {#if hasMessages}
          <div class="pill-chat-title" title={topTitleText}>
            {#if topTitleState?.stage === 'generating'}
              <span class="chat-title-text wave-shimmer">New Chat</span>
            {:else if topTitleState?.stage === 'revealing'}
              <span class="chat-title-text revealing">
                {#each (topTitleState.title || '').split('') as ch, i}
                  <span class="title-char-reveal" style="--ci: {i};">{ch}</span>
                {/each}
              </span>
            {:else}
              <span class="chat-title-text">{topTitleText}</span>
            {/if}
          </div>
        {/if}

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
              {#if $engine.running || $cloudModel}
                <span class="pill-active-dot"></span>
              {/if}
            </span>
          </button>
        </div>
      </div>

      {#if activeDropdown === 'chats'}
        <div
          class="spotlight-dropdown-panel chats-dropdown"
          role="menu"
          tabindex="-1"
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
                  onclick={() => {
                    searchQuery = '';
                    void tick().then(checkChatScrollFades);
                  }}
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
            <div class="chat-smoke chat-smoke-top" class:visible={dropdownChatCanScrollTop} aria-hidden="true"></div>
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
            <div class="chat-smoke chat-smoke-bottom" class:visible={dropdownChatCanScrollBottom} aria-hidden="true"></div>
          </div>
        </div>
      {/if}

      {#if activeDropdown === 'models'}
        <div
          class="spotlight-dropdown-panel models-dropdown"
          role="menu"
          tabindex="-1"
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
                <div class="model-dropdown-row" class:active={$engine.running_model === m.file_name}>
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
                        <span>Stop</span>
                      </button>
                    {:else}
                      <button
                        type="button"
                        class="btn-pixel-run"
                        onclick={() => handleStartModel(m.file_name)}
                        disabled={busyModelFile !== null}
                        aria-label="Run model"
                      >
                        <span>{$engine.running && $engine.running_model && $engine.running_model !== m.file_name ? 'Switch' : 'Run'}</span>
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

      <div
        class="spotlight-card"
        class:is-transparent-mode={isTransparentBg}
        class:has-messages={hasMessages}
        bind:this={cardEl}
        ondragenter={handleDragEnter}
        ondragover={handleDragOver}
        ondragleave={handleDragLeave}
        ondrop={handleDrop}
        role="region"
        aria-label="Spotlight chat"
      >
        <div class="spotlight-card-bg" aria-hidden="true">
          {#if !isTransparentBg}
            <AppWallpaper revealReady={wallpaperReady} />
          {/if}
        </div>

        {#if isDraggingOver}
          <div class="chat-drop-overlay" transition:fade={{ duration: 120 }}>
            <div class="chat-drop-box">
              <Icon name="file" size={22} strokeWidth={1.8} />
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
              {#each leavingPhraseWords as grp (grp.key)}
                {#if grp.isSpace}
                  <span class="hero-space" aria-hidden="true">&nbsp;</span>
                {:else}
                  <span class="hero-word">
                    {#each grp.items as item (item.key)}
                      <span class="hero-char-static">{item.ch}</span>
                    {/each}
                  </span>
                {/if}
              {/each}
            </div>
          </div>
        {/if}

        <div class="spotlight-card-body">
          {#if !hasMessages}
            <div class="spotlight-hero-center">
              <div
                class="chat-hero-phrase-container"
                class:exiting={phraseExiting}
                bind:this={heroPhraseContainerEl}
              >
                <div class="chat-hero-phrase" aria-live="polite">
                  {#each currentPhraseWords as grp (grp.key)}
                    {#if grp.isSpace}
                      <span class="hero-space" aria-hidden="true">&nbsp;</span>
                    {:else}
                      <span class="hero-word">
                        {#each grp.items as item (item.key)}
                          <span
                            class="hero-char"
                            style="--char-idx: {item.idx}; --char-delay: {item.idx * 20}ms"
                          >{item.ch}</span>
                        {/each}
                      </span>
                    {/if}
                  {/each}
                </div>
              </div>
            </div>
          {:else}
            <div class="spotlight-messages-box">
              <div
                class="spotlight-messages"
                class:fade-top={chatCanScrollTop}
                class:fade-bot={chatCanScrollBottom}
                bind:this={messagesEl}
                onscroll={updateScrollBottomState}
              >
                {#each $activeConversation?.messages || [] as msg, msgIdx (msg.id)}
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
                        role="group"
                      >
                        {#if msg.attachments && msg.attachments.length > 0}
                          <div class="user-attachments">
                            {#each msg.attachments as att (att.id)}
                              {#if att.kind === 'image' || att.kind === 'video'}
                                {@const mediaUrl = getAttachmentMediaUrl(att)}
                                <div
                                  class="msg-media-tile"
                                  role="button"
                                  tabindex="0"
                                  onclick={() => openMediaPreview(att)}
                                  onkeydown={e => {
                                    if (e.key === 'Enter') void openMediaPreview(att);
                                  }}
                                  title={att.name}
                                >
                                  {#if att.kind === 'image' && mediaUrl}
                                    <img class="msg-media-thumb" src={mediaUrl} alt={att.name} draggable="false" />
                                  {:else if att.kind === 'video' && mediaUrl}
                                    <video class="msg-media-thumb" src={mediaUrl} muted playsinline preload="metadata"></video>
                                    <span class="media-play-badge"><Icon name="play" size={10} strokeWidth={2.2} /></span>
                                  {:else}
                                    <span class="media-placeholder"><Icon name="file" size={16} /></span>
                                  {/if}
                                </div>
                              {:else}
                                <div class="msg-attach-chip" title={att.name}>
                                  <span class="attach-chip-icon">
                                    {#if att.kind === 'audio'}
                                      <Icon name="mic" size={12} strokeWidth={1.8} />
                                    {:else}
                                      <FileTypeIcon fileName={att.name} ext={att.ext} />
                                    {/if}
                                  </span>
                                  <span class="msg-attach-name">{att.name}</span>
                                </div>
                              {/if}
                            {/each}
                          </div>
                        {/if}

                        <div
                          class="user-pill"
                          class:flash={!!editedFlash[msg.id]}
                          class:editing={editingId === msg.id}
                        >
                          {#if editingId === msg.id}
                            <div class="auto-grow-wrap">
                              <span class="auto-grow-ghost" aria-hidden="true">{editDraft || ' '}</span>
                              <textarea
                                class="auto-grow-textarea"
                                bind:this={editTextareaEl}
                                bind:value={editDraft}
                                onkeydown={editKeydown}
                                rows="1"
                              ></textarea>
                            </div>
                          {:else if msg.searchRanges?.length}
                            {#each buildSentMessageSegments(msg.content, msg.searchRanges) as seg, idx (idx)}{#if seg.isSearch}<span class="sent-search-tag"><Icon name="globe" size={13} strokeWidth={2.1} /><span>{seg.text}</span></span>{:else}{seg.text}{/if}{/each}
                          {:else}
                            {msg.content}
                          {/if}
                        </div>

                        <div class="user-actions" class:in={editingId === msg.id || !!userActionsVisible[msg.id]}>
                          <div class="ua-set ua-normal" class:hidden={editingId === msg.id}>
                            <button
                              type="button"
                              class="ua-btn"
                              onclick={() => handleCopyUser(msg)}
                              aria-label="Copy message"
                              title="Copy"
                            >
                              <span class="copy-icon-wrap" class:copied={!!userCopyDone[msg.id]}>
                                <span class="icon-copy"><Icon name="copy" size={13} strokeWidth={2} /></span>
                                <span class="icon-check"><Icon name="check" size={13} strokeWidth={2.2} /></span>
                              </span>
                            </button>
                            <button
                              type="button"
                              class="ua-btn in-2"
                              onclick={() => startEdit(msg)}
                              disabled={$isGenerating}
                              aria-label="Edit message"
                              title="Edit"
                            >
                              <Icon name="pencil" size={13} strokeWidth={2} />
                            </button>
                            {#if msg.userVersions && msg.userVersions.length > 1}
                              <div class="user-version-switcher">
                                <button
                                  type="button"
                                  class="attempt-arrow"
                                  disabled={(msg.userVersionIndex ?? msg.userVersions.length - 1) === 0}
                                  onclick={() => handleUserVersionSwitch(msg, -1)}
                                  aria-label="Previous version"
                                >
                                  <Icon name="chevron" size={11} />
                                </button>
                                <span class="attempt-label">
                                  {(msg.userVersionIndex ?? msg.userVersions.length - 1) + 1}/{msg.userVersions.length}
                                </span>
                                <button
                                  type="button"
                                  class="attempt-arrow next"
                                  disabled={(msg.userVersionIndex ?? msg.userVersions.length - 1) === msg.userVersions.length - 1}
                                  onclick={() => handleUserVersionSwitch(msg, 1)}
                                  aria-label="Next version"
                                >
                                  <Icon name="chevron" size={11} />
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
                    {@const segments = getMessageSegments(msg)}
                    <div
                      class="message assistant"
                      class:hero-enter-asst={heroEnterIds[msg.id] === 'assistant'}
                      data-msg-id={msg.id}
                    >
                      <div
                        class="assistant-wrapper"
                        class:fading={!!fadingMsg[msg.id]}
                        class:switching={!!switchingMsg[msg.id]}
                      >
                        {#if (msg.calculators && msg.calculators.length > 0) || (msg.webSearches && msg.webSearches.length > 0) || (msg.webFetches && msg.webFetches.length > 0) || (msg.fileWrites && msg.fileWrites.length > 0) || (msg.thinkingBlocks && msg.thinkingBlocks.length > 0) || msg.reasoning || msg.content || (msg.isStreaming && Boolean($batchBuffersStore[msg.id]))}
                          <div class="assistant-answer" class:streaming={Boolean(msg.isStreaming)}>
                            {#each segments as seg, idx (seg.type === 'calculator' ? `calc-${seg.run.id || idx}-${idx}` : seg.type === 'file' ? `file-${seg.file.id || idx}-${idx}` : seg.type === 'web_search' ? `search-${seg.run.id || idx}-${idx}` : seg.type === 'web_fetch' ? `fetch-${seg.run.id || idx}-${idx}` : seg.type === 'think' ? `think-${seg.block.id || idx}-${idx}` : `txt-${idx}`)}
                              {#if seg.type === 'think'}
                                {@const isBulbActive = seg.block.isStreaming || Boolean(activeBulbAnims[seg.block.id])}
                                {@const bulbClipId = `bulb-clip-${seg.block.id.replace(/[^a-zA-Z0-9_-]/g, '_')}`}
                                <div class="think-segment" class:streaming={seg.block.isStreaming}>
                                  <button
                                    type="button"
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
                                      <span class="think-label done">
                                        Thought for {formatDuration(seg.block.durationMs ?? 1000)}
                                      </span>
                                    {/if}
                                    <span
                                      class="think-chevron"
                                      class:open={Boolean($reasoningOpenStore[seg.block.id] ?? $reasoningOpenStore[msg.id])}
                                    >
                                      <Icon name="chevron" size={13} />
                                    </span>
                                  </button>

                                  <div
                                    class="think-body"
                                    class:open={Boolean($reasoningOpenStore[seg.block.id] ?? $reasoningOpenStore[msg.id])}
                                  >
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
                                {#if (seg.content && seg.content.trim().length > 0) || (msg.isStreaming && idx === segments.length - 1 && $batchBuffersStore[msg.id]?.trim())}
                                  <div class="markdown-stream-fade">
                                    <Markdown
                                      source={msg.isStreaming && idx === segments.length - 1
                                        ? prepareStreamingSource(seg.content + ($batchBuffersStore[msg.id] ?? ''))
                                        : seg.content}
                                      streaming={Boolean(msg.isStreaming && idx === segments.length - 1)}
                                    />
                                  </div>
                                {/if}
                              {/if}
                            {/each}

                            {#if msg.isStreaming && (!msg.content || !msg.content.trim()) && (!$batchBuffersStore[msg.id] || !$batchBuffersStore[msg.id].trim()) && (!msg.thinkingBlocks || !msg.thinkingBlocks.some(b => b.isStreaming)) && !msg.reasoning && (!msg.webSearches || msg.webSearches.length === 0)}
                              {@const mediaLabel = getMediaProcessingLabel($activeConversation?.messages ?? [], msgIdx)}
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
                          {@const mediaLabel = getMediaProcessingLabel($activeConversation?.messages ?? [], msgIdx)}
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
                            {@const prevMsg = msgIdx > 0 ? $activeConversation?.messages[msgIdx - 1] : null}
                            {@const sentTs = prevMsg?.role === 'user' ? prevMsg.timestamp : msg.timestamp}
                            <ResponseStats
                              streaming={Boolean(msg.isStreaming)}
                              startTs={msg.timestamp}
                              {sentTs}
                              firstTokenTs={$firstTokenTsStore[msg.id] ?? null}
                              tokens={$liveTokensStore[msg.id] ?? msg.stats?.completion_tokens ?? 0}
                              stats={msg.stats ?? null}
                              isCloud={usingCloud()}
                              onMerged={() => revealActions(msg)}
                            />
                          {/key}

                          {#if !msg.isStreaming}
                            {#if msg.attempts && msg.attempts.length > 1 && actionStage[msg.id]?.switcher}
                              <div class="attempt-switcher" class:jelly-drop={!instantActions[msg.id]}>
                                <button
                                  type="button"
                                  class="attempt-arrow"
                                  disabled={(msg.attemptIndex ?? 0) === 0}
                                  onclick={() => handleAttemptSwitch(msg, -1)}
                                  aria-label="Previous attempt"
                                >
                                  <Icon name="chevron" size={12} />
                                </button>
                                <span class="attempt-label">{(msg.attemptIndex ?? 0) + 1}/{msg.attempts.length}</span>
                                <button
                                  type="button"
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
                              <button
                                type="button"
                                class="inline-action"
                                class:jelly-drop={!instantActions[msg.id]}
                                onclick={() => handleCopy(msg)}
                                aria-label="Copy"
                              >
                                <span class="copy-icon-wrap" class:copied={!!copyDone[msg.id]}>
                                  <span class="icon-copy"><Icon name="copy" size={15} /></span>
                                  <span class="icon-check"><Icon name="check" size={15} /></span>
                                </span>
                              </button>
                            {/if}
                            {#if actionStage[msg.id]?.regen}
                              <button
                                type="button"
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
                            <span class="stopped-icon" class:jelly-drop={!instantStopped[msg.id]}>
                              <Icon name="info" size={13} />
                            </span>
                            <span class="stopped-text">{$stoppedTypedStore[msg.id] ?? ''}</span>
                          </div>
                        {/if}
                      </div>
                    </div>
                  {/if}
                {/each}
              </div>
            </div>
          {/if}

          {#if activeErrorBanner}
            <div class="message-error spotlight-error" role="alert" transition:fade={{ duration: 160 }}>
              <Icon name="alert" size={15} />
              <span class="error-banner-text">{activeErrorBanner}</span>
              <button
                type="button"
                class="error-dismiss-btn"
                onclick={() => {
                  errorNotice = '';
                  clearNotchByTag('chat-notice');
                  clearNotchByTag('no-model');
                }}
                aria-label="Dismiss error"
              >
                <Icon name="close" size={12} />
              </button>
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

          <div class="input-area hero-input spotlight-input-area" bind:this={composerAreaEl}>
            <div class="spotlight-composer-wrap">
              {#if hasMessages && showScrollBottom}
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

              <div
                class="input-pill zcode"
                class:has-attachments={attachments.length > 0}
                class:is-docked={hasMessages}
                bind:this={composerPillEl}
              >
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
                          onclick={() => openMediaPreview(att)}
                          onkeydown={e => {
                            if (e.key === 'Enter') void openMediaPreview(att);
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
                            onclick={e => {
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
                        <div class="attach-chip" in:fly={{ y: 8, duration: 220, easing: cubicOut }} out:fade={{ duration: 120 }}>
                          <span class="attach-chip-icon">
                            {#if att.kind === 'audio'}
                              <Icon name="mic" size={13} strokeWidth={1.8} />
                            {:else}
                              <FileTypeIcon fileName={att.name} ext={att.ext} />
                            {/if}
                          </span>
                          <span class="attach-chip-name">{att.name}</span>
                          <button
                            type="button"
                            class="attach-chip-remove"
                            onclick={e => {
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
                  <ScramblePlaceholder
                    visible={inputText.length === 0 && !dictation.isOverlayActive}
                    isCloud={Boolean($cloudModel)}
                  />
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
                    onfocus={() => {
                      if (dictation.visualPhase === 'settling') dictation.abortAndFlush();
                    }}
                    oninput={handleSpotlightInput}
                    onscroll={syncBackdropScroll}
                    onmousemove={handleSpotlightMouseMove}
                    onmouseleave={() => (hoveredSearchTokenId = null)}
                    onclick={handleSpotlightClick}
                    onkeydown={handleKeydown}
                    onpaste={handlePaste}
                  ></textarea>
                  <DictationMirror
                    phase={dictation.visualPhase}
                    baseText={dictation.baseText}
                    words={dictation.words}
                    bind:mirrorEl
                    bind:caretAnchorEl
                    onCharPop={el => dictationOverlay?.spawnCharSparks(el)}
                  />
                </div>

                <div class="input-bottom">
                  <div class="input-left" class:is-dictating={dictation.isOverlayActive}>
                    <div class="attach-wrap">
                      <button
                        class="icon-btn attach-btn"
                        class:active={plusMenuOpen}
                        onclick={togglePlusMenu}
                        onmouseenter={e => spinPlus(e, true)}
                        onmouseleave={e => spinPlus(e, false)}
                        aria-label="Attach or search tools"
                      >
                        <span class="plus-rotor"><Icon name="plus" size={16} /></span>
                      </button>
                      {#if plusMenuOpen}
                        <PopoverTray class="plus-popover-menu open-up" direction="up" align="start">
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
                    {#if $cloudModel || $engine.running}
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
              </div>
            </div>
          </div>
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

{#if previewImage}
  <div
    class="image-preview-overlay"
    role="dialog"
    aria-modal="true"
    tabindex="-1"
    onclick={closeImagePreview}
    onkeydown={e => {
      if (e.key === 'Escape') closeImagePreview();
    }}
    transition:fade={{ duration: 150 }}
  >
    <div class="image-preview-stage" role="presentation" onclick={e => e.stopPropagation()}>
      {#if previewImage.kind === 'video'}
        <video class="image-preview-media" src={previewImage.url} controls autoplay playsinline>
          <track kind="captions" />
        </video>
      {:else}
        <img
          class="image-preview-media"
          src={previewImage.url}
          alt={previewImage.name}
          style="transform: scale({zoomLevel});"
        />
      {/if}
      <div class="image-preview-bar">
        {#if previewImage.kind === 'image'}
          <button
            type="button"
            class="preview-action-btn"
            onclick={() => (zoomLevel = Math.max(0.5, zoomLevel - 0.35))}
            aria-label="Zoom out"
          >
            <Icon name="zoomOut" size={14} />
          </button>
          <button
            type="button"
            class="preview-action-btn"
            onclick={() => (zoomLevel = Math.min(3.0, zoomLevel + 0.35))}
            aria-label="Zoom in"
          >
            <Icon name="zoomIn" size={14} />
          </button>
        {/if}
        <button
          type="button"
          class="preview-action-btn"
          onclick={closeImagePreview}
          aria-label="Close preview"
        >
          <Icon name="close" size={14} />
        </button>
      </div>
    </div>
  </div>
{/if}

<style>
  :global(html),
  :global(body) {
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
    padding: 18px 20px 20px;
    box-sizing: border-box;
    display: flex;
    flex-direction: column;
    align-items: center;
    background: transparent !important;
  }

  .spotlight-stage {
    width: 100%;
    max-width: 520px;
    margin: 0 auto;
    display: flex;
    flex-direction: column;
    align-items: center;
    position: relative;
    background: transparent !important;
    transform-origin: center top;
    will-change: transform, opacity, filter;
  }

  .spotlight-stage.hidden {
    opacity: 0 !important;
    pointer-events: none;
  }

  .spotlight-stage.entering .spotlight-card {
    animation: spotlight-card-drop-in 0.52s cubic-bezier(0.16, 1, 0.3, 1) 90ms both;
  }

  @keyframes spotlight-card-drop-in {
    0% {
      opacity: 0;
      transform: translate3d(0, calc(-100% - 64px), 0) scaleX(0.94) scaleY(0.95);
    }
    24% {
      opacity: 1;
    }
    64% {
      opacity: 1;
      transform: translate3d(0, 3px, 0) scaleX(1.004) scaleY(1.005);
    }
    100% {
      opacity: 1;
      transform: translate3d(0, 0, 0) scale(1);
    }
  }

  .spotlight-stage.entering .spotlight-top-pill {
    animation: spotlight-pill-drop-in 0.46s cubic-bezier(0.16, 1, 0.3, 1) 260ms both;
  }

  @keyframes spotlight-pill-drop-in {
    0% {
      opacity: 0;
      transform: translate3d(0, -68px, 0) scale(0.92);
      filter: blur(8px);
    }
    65% {
      opacity: 1;
      transform: translate3d(0, 2px, 0) scale(1.01);
      filter: blur(0px);
    }
    100% {
      opacity: 1;
      transform: translate3d(0, 0, 0) scale(1);
      filter: blur(0px);
    }
  }

  .spotlight-stage.entering .spotlight-card-bg {
    animation: spotlight-bg-reveal 0.56s cubic-bezier(0.22, 1, 0.36, 1) 390ms both;
  }

  @keyframes spotlight-bg-reveal {
    0% {
      opacity: 0;
      transform: scale(1.03);
      filter: blur(14px);
    }
    100% {
      opacity: 1;
      transform: scale(1);
      filter: blur(0px);
    }
  }

  .spotlight-stage.entering .spotlight-hero-center,
  .spotlight-stage.entering .spotlight-messages-box {
    animation: spotlight-content-reveal 0.48s cubic-bezier(0.22, 1, 0.36, 1) 450ms both;
  }

  @keyframes spotlight-content-reveal {
    0% {
      opacity: 0;
      transform: translate3d(0, 10px, 0);
      filter: blur(6px);
    }
    100% {
      opacity: 1;
      transform: translate3d(0, 0, 0);
      filter: blur(0px);
    }
  }

  .spotlight-stage.entering .spotlight-input-area {
    animation: spotlight-input-reveal 0.92s cubic-bezier(0.16, 1, 0.3, 1) 0ms both;
  }

  @keyframes spotlight-input-reveal {
    0%, 44% {
      clip-path: inset(100% 0 0 0 round 24px);
      transform: translate3d(0, 14px, 0);
    }
    92% {
      clip-path: inset(0 0 0 0 round 24px);
      transform: translate3d(0, 0, 0);
    }
    100% {
      clip-path: none;
      transform: translate3d(0, 0, 0);
    }
  }

  .spotlight-stage.entering .hero-char {
    animation-delay: calc(540ms + var(--char-delay, 0ms));
  }

  .spotlight-stage.exiting {
    animation: spotlight-roll-out 0.28s cubic-bezier(0.4, 0, 0.2, 1) both;
  }

  @keyframes spotlight-roll-out {
    0% {
      opacity: 1;
      transform: translate3d(0, 0, 0) scale(1);
      filter: blur(0px);
    }
    100% {
      opacity: 0;
      transform: translate3d(0, -48px, 0) scale(0.94);
      filter: blur(7px);
    }
  }

  .spotlight-stage.drop-continue {
    animation: spotlight-continue-drop 0.34s cubic-bezier(0.4, 0, 0.2, 1) both;
  }

  @keyframes spotlight-continue-drop {
    0% {
      opacity: 1;
      transform: translate3d(0, 0, 0) scale(1);
      filter: blur(0px);
    }
    100% {
      opacity: 0;
      transform: translate3d(0, 56px, 0) scale(1.04);
      filter: blur(8px);
    }
  }

  /* Top Dynamic Pill matching Smills Shell */
  .spotlight-top-pill {
    width: 100%;
    max-width: 520px;
    height: 46px;
    background: var(--shell-solid-bg, #111111);
    color: var(--shell-text, #f5f5f5);
    border: none !important;
    outline: none !important;
    box-shadow: none !important;
    border-radius: 999px;
    box-sizing: border-box;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    padding: 4px 10px 4px 16px;
    margin-bottom: 8px;
    user-select: none;
    position: relative;
    z-index: 30;
    transition: background 240ms ease, color 240ms ease, box-shadow 240ms ease;
  }

  .spotlight-top-pill.is-glass,
  .spotlight-top-pill.is-transparent-mode {
    background: rgba(14, 14, 14, 0.88);
    backdrop-filter: blur(22px);
    -webkit-backdrop-filter: blur(22px);
  }

  :global(.light-theme) .spotlight-top-pill {
    background: var(--shell-solid-bg, #f2f2f2);
    color: var(--shell-text, #121212);
    border: none !important;
    box-shadow: none !important;
  }

  :global(.light-theme) .spotlight-top-pill.is-glass,
  :global(.light-theme) .spotlight-top-pill.is-transparent-mode {
    background: rgba(244, 244, 246, 0.84);
  }

  .pill-face-item {
    display: flex;
    align-items: center;
    justify-content: center;
    pointer-events: none;
    user-select: none;
    flex-shrink: 0;
  }

  .pill-face-img {
    image-rendering: pixelated;
    object-fit: contain;
    display: block;
    filter: drop-shadow(0 0 2px rgba(255, 255, 255, 0.18));
  }

  :global(.light-theme) .pill-face-img {
    filter: none;
  }

  .pill-chat-title {
    flex: 1;
    min-width: 0;
    display: flex;
    align-items: center;
    justify-content: center;
    overflow: hidden;
    padding: 0 6px;
    font-size: 13px;
    font-weight: 600;
    letter-spacing: -0.015em;
    color: var(--shell-text-dim, rgba(242, 242, 242, 0.76));
    -webkit-mask-image: linear-gradient(to right, transparent 0%, #000 14px, #000 calc(100% - 14px), transparent 100%);
    mask-image: linear-gradient(to right, transparent 0%, #000 14px, #000 calc(100% - 14px), transparent 100%);
  }

  .chat-title-text {
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    display: inline-block;
  }

  .chat-title-text.wave-shimmer {
    background: linear-gradient(
      90deg,
      rgba(255, 255, 255, 0.38) 0%,
      rgba(255, 255, 255, 1) 50%,
      rgba(255, 255, 255, 0.38) 100%
    );
    background-size: 200% 100%;
    background-clip: text;
    -webkit-background-clip: text;
    -webkit-text-fill-color: transparent;
    animation: titleWave 1.35s ease-in-out infinite;
  }

  :global(.light-theme) .chat-title-text.wave-shimmer {
    background: linear-gradient(
      90deg,
      rgba(18, 18, 18, 0.36) 0%,
      rgba(18, 18, 18, 1) 50%,
      rgba(18, 18, 18, 0.36) 100%
    );
    background-size: 200% 100%;
    background-clip: text;
    -webkit-background-clip: text;
    -webkit-text-fill-color: transparent;
  }

  @keyframes titleWave {
    0% { background-position: 100% 0; }
    100% { background-position: -100% 0; }
  }

  .chat-title-text.revealing {
    display: inline-flex;
    flex-wrap: nowrap;
    align-items: center;
  }

  .title-char-reveal {
    display: inline-block;
    white-space: pre;
    opacity: 0;
    animation: charFadeIn 0.35s cubic-bezier(0.2, 0.8, 0.2, 1) forwards;
    animation-delay: calc(var(--ci, 0) * 26ms);
  }

  @keyframes charFadeIn {
    0% { opacity: 0; transform: translateY(3px) scale(0.96); filter: blur(1.5px); }
    100% { opacity: 1; transform: translateY(0) scale(1); filter: blur(0); }
  }

  .pill-buttons-group {
    display: flex;
    align-items: center;
    gap: 4px;
    flex-shrink: 0;
  }

  .pill-action-btn {
    width: 34px;
    height: 34px;
    border-radius: 999px;
    border: none !important;
    outline: none !important;
    box-shadow: none !important;
    background: transparent;
    color: var(--shell-text-dim, rgba(242, 242, 242, 0.72));
    cursor: pointer;
    display: flex;
    align-items: center;
    justify-content: center;
    transition: background 0.16s ease, color 0.16s ease, transform 0.12s ease;
    padding: 0;
    position: relative;
  }

  .pill-action-btn:hover {
    background: var(--shell-hover, rgba(255, 255, 255, 0.1));
    color: var(--shell-text, #ffffff);
  }

  .pill-action-btn.active {
    background: var(--shell-active, rgba(255, 255, 255, 0.16));
    color: var(--shell-text, #ffffff);
  }

  .pill-action-btn:active {
    transform: scale(0.94);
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

  :global(.light-theme) .pill-active-dot {
    background: #121212;
    box-shadow: 0 0 4px rgba(0, 0, 0, 0.35);
  }

  /* Dropdowns */
  .spotlight-dropdown-panel {
    position: absolute;
    top: 54px;
    left: 0;
    right: 0;
    z-index: 150;
    background: rgba(16, 16, 16, 0.97);
    backdrop-filter: blur(26px);
    -webkit-backdrop-filter: blur(26px);
    border: none !important;
    outline: none !important;
    border-radius: 26px;
    padding: 14px 14px 16px;
    display: flex;
    flex-direction: column;
    max-height: 482px;
    box-sizing: border-box;
    box-shadow: none !important;
  }

  :global(.light-theme) .spotlight-dropdown-panel {
    background: rgba(246, 246, 248, 0.95);
    border: none !important;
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
    background: var(--bg-input, #1c1c1c);
    border: none !important;
    outline: none !important;
    box-shadow: none !important;
    border-radius: 999px;
    display: flex;
    align-items: center;
    padding: 0 12px;
    gap: 8px;
  }

  .search-ico {
    display: flex;
    align-items: center;
    justify-content: center;
    color: var(--text-faint, #666666);
    flex-shrink: 0;
  }

  .dropdown-search-input {
    flex: 1;
    background: transparent;
    border: none !important;
    outline: none !important;
    box-shadow: none !important;
    color: var(--text, #ffffff);
    font-size: 13.5px;
    font-family: inherit;
    padding: 0;
  }

  .dropdown-search-input::placeholder {
    color: var(--text-faint, #666666);
  }

  .search-clear-btn {
    border: none !important;
    outline: none !important;
    background: transparent;
    color: var(--text-dim, #888888);
    cursor: pointer;
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 4px;
    border-radius: 50%;
  }

  .search-clear-btn:hover {
    color: var(--text, #ffffff);
    background: var(--bg-hover, rgba(255, 255, 255, 0.08));
  }

  .btn-dropdown-new-chat {
    width: 38px;
    height: 38px;
    border-radius: 999px;
    background: var(--bg-input, #1c1c1c);
    border: none !important;
    outline: none !important;
    box-shadow: none !important;
    color: var(--text-dim, #cccccc);
    display: flex;
    align-items: center;
    justify-content: center;
    cursor: pointer;
    transition: all 0.16s ease;
    flex-shrink: 0;
  }

  .btn-dropdown-new-chat:hover {
    background: var(--bg-hover, rgba(255, 255, 255, 0.1));
    color: var(--text, #ffffff);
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
    height: 28px;
    pointer-events: none;
    z-index: 10;
    opacity: 0;
    transition: opacity 0.22s ease;
  }

  .chat-smoke-top {
    top: 0;
    background: linear-gradient(to bottom, rgba(16, 16, 18, 0.96) 0%, transparent 100%);
  }

  .chat-smoke-bottom {
    bottom: 0;
    background: linear-gradient(to top, rgba(16, 16, 18, 0.96) 0%, transparent 100%);
  }

  :global(.light-theme) .chat-smoke-top {
    background: linear-gradient(to bottom, rgba(246, 246, 248, 0.96) 0%, transparent 100%);
  }

  :global(.light-theme) .chat-smoke-bottom {
    background: linear-gradient(to top, rgba(246, 246, 248, 0.96) 0%, transparent 100%);
  }

  .chat-smoke.visible {
    opacity: 1;
  }

  .dropdown-chat-list {
    max-height: 368px;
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
    color: var(--text-dim, #bbbbbb);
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
    color: var(--text, #ffffff);
  }

  .chat-dropdown-item-btn.active {
    background: rgba(255, 255, 255, 0.12);
    color: var(--text, #ffffff);
    font-weight: 600;
  }

  :global(.light-theme) .chat-dropdown-item-btn:hover {
    background: rgba(0, 0, 0, 0.06);
  }

  :global(.light-theme) .chat-dropdown-item-btn.active {
    background: rgba(0, 0, 0, 0.1);
  }

  .chat-item-icon {
    display: flex;
    align-items: center;
    justify-content: center;
    color: var(--text-faint, #666666);
    flex-shrink: 0;
  }

  .chat-dropdown-item-btn:hover .chat-item-icon,
  .chat-dropdown-item-btn.active .chat-item-icon {
    color: var(--text, #ffffff);
  }

  .chat-item-title {
    flex: 1;
    font-size: 13px;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .chat-item-pin {
    color: var(--text-faint, #888888);
    display: flex;
    align-items: center;
    justify-content: center;
  }

  .chat-dropdown-empty {
    padding: 32px 16px;
    text-align: center;
    color: var(--text-faint, #666666);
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
    color: var(--text, #ffffff);
  }

  .models-header-title {
    font-size: 14px;
    font-weight: 700;
    color: var(--text, #ffffff);
    letter-spacing: -0.2px;
  }

  .models-header-status {
    display: flex;
    align-items: center;
  }

  .idle-indicator-tag {
    font-size: 11px;
    color: var(--text-faint, #666666);
    font-family: var(--font-mono, monospace);
  }

  .dropdown-models-list {
    max-height: 368px;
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
    background: rgba(255, 255, 255, 0.04);
    border: none !important;
    outline: none !important;
    box-shadow: none !important;
    transition: background 0.16s ease;
    box-sizing: border-box;
  }

  .model-dropdown-row:hover {
    background: rgba(255, 255, 255, 0.08);
  }

  .model-dropdown-row.active {
    background: rgba(255, 255, 255, 0.11);
  }

  :global(.light-theme) .model-dropdown-row {
    background: rgba(0, 0, 0, 0.04);
  }

  :global(.light-theme) .model-dropdown-row:hover {
    background: rgba(0, 0, 0, 0.07);
  }

  :global(.light-theme) .model-dropdown-row.active {
    background: rgba(0, 0, 0, 0.1);
  }

  .hub-avatar {
    width: 32px;
    height: 32px;
    border-radius: 10px;
    background: var(--bg-input, #181818);
    border: none !important;
    color: var(--text, #ffffff);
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
    color: var(--text, #ffffff);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .hub-model-meta {
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: 11px;
    color: var(--text-dim, #777777);
    font-family: var(--font-mono, monospace);
    flex-wrap: wrap;
  }

  .hub-model-meta .tag {
    padding: 1px 5px;
    border-radius: 4px;
    background: rgba(255, 255, 255, 0.07);
    color: var(--text-dim, #999999);
    font-size: 10px;
  }

  :global(.light-theme) .hub-model-meta .tag {
    background: rgba(0, 0, 0, 0.07);
  }

  .hub-model-actions {
    display: flex;
    align-items: center;
    gap: 6px;
    flex-shrink: 0;
  }

  .btn-pixel-run,
  .btn-pixel-stop {
    height: 28px;
    min-width: 54px;
    padding: 0 14px;
    background: var(--text, #ffffff);
    color: var(--bg, #000000);
    border: none !important;
    border-radius: 999px;
    font-family: inherit;
    font-size: 12px;
    font-weight: 700;
    letter-spacing: -0.01em;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    cursor: pointer;
    transition: transform 0.12s ease, opacity 0.14s ease;
  }

  .btn-pixel-run:hover:not(:disabled),
  .btn-pixel-stop:hover:not(:disabled) {
    transform: translateY(-1px);
    opacity: 0.92;
  }

  .btn-pixel-run:disabled,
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
    color: var(--text, #ffffff);
    font-size: 10px;
    font-weight: 600;
  }

  :global(.light-theme) .running-indicator-tag {
    background: rgba(0, 0, 0, 0.08);
  }

  .running-indicator-tag.mini {
    padding: 0 5px;
    font-size: 9.5px;
  }

  .active-pulse-dot {
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background: var(--text, #ffffff);
    box-shadow: 0 0 6px rgba(255, 255, 255, 0.8);
    animation: pulse-dot-anim 1.5s ease-in-out infinite;
  }

  @keyframes pulse-dot-anim {
    0%,
    100% {
      transform: scale(0.85);
      opacity: 0.7;
    }
    50% {
      transform: scale(1.2);
      opacity: 1;
    }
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
    background: rgba(255, 255, 255, 0.16);
    border-radius: 4px;
  }

  /* Main Spotlight Card (Rounded Canvas with Live AppWallpaper!) */
  .spotlight-card {
    position: relative;
    width: 100%;
    background: var(--bg, #080808);
    border: none !important;
    outline: none !important;
    box-shadow: none !important;
    border-radius: 28px;
    padding: 18px 16px 16px;
    box-sizing: border-box;
    display: flex;
    flex-direction: column;
    overflow: visible;
    transition: background 0.35s ease;
  }

  .spotlight-card.is-transparent-mode {
    background: var(--transparent-bg-tint, rgba(16, 16, 18, 0.78));
    backdrop-filter: blur(24px) saturate(1.35);
    -webkit-backdrop-filter: blur(24px) saturate(1.35);
  }

  :global(.light-theme) .spotlight-card {
    border: none !important;
    box-shadow: none !important;
  }

  .spotlight-card-bg {
    position: absolute;
    inset: 0;
    border-radius: inherit;
    overflow: hidden;
    pointer-events: none;
    z-index: 0;
  }

  .spotlight-card-bg :global(.wallpaper-color-wrap) {
    background-color: var(--bg, #080808);
  }

  .spotlight-card-body {
    position: relative;
    width: 100%;
    min-height: 448px;
    display: flex;
    flex-direction: column;
  }

  .spotlight-card :global(.ms-panel) {
    max-height: 376px;
    z-index: 120;
  }

  .spotlight-card :global(.ms-panel .models-list-wrapper) {
    max-height: 218px;
  }

  .chat-drop-overlay {
    position: absolute;
    inset: 8px;
    z-index: 80;
    border-radius: 22px;
    background: rgba(16, 16, 18, 0.76);
    backdrop-filter: blur(14px);
    -webkit-backdrop-filter: blur(14px);
    border: 1.5px dashed rgba(255, 255, 255, 0.28);
    display: flex;
    align-items: center;
    justify-content: center;
    pointer-events: none;
  }

  :global(.light-theme) .chat-drop-overlay {
    background: rgba(244, 244, 246, 0.84);
    border-color: rgba(0, 0, 0, 0.24);
  }

  .chat-drop-box {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 8px;
    color: var(--chat-text, #ffffff);
    font-size: 13px;
    font-weight: 500;
    text-align: center;
    padding: 0 20px;
  }

  /* Hero Center & Chat Character Wave Phrases */
  .spotlight-hero-center {
    flex: 1;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    min-height: 350px;
    padding: 14px 10px;
    user-select: none;
    background: transparent !important;
  }

  .chat-hero-phrase-container {
    display: flex;
    align-items: center;
    justify-content: center;
    text-align: center;
    max-width: 450px;
    min-height: 48px;
    padding: 0 8px;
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

  .chat-hero-phrase {
    font-size: 22px;
    font-weight: 700;
    letter-spacing: -0.35px;
    color: var(--chat-text, #ffffff);
    text-shadow: var(--chat-text-shadow, 0 1px 16px rgba(0, 0, 0, 0.48));
    line-height: 1.35;
    display: inline-flex;
    flex-wrap: wrap;
    justify-content: center;
    margin: 0;
  }

  .hero-word {
    display: inline-flex;
    flex-wrap: nowrap;
    white-space: nowrap;
  }

  .hero-space {
    display: inline-block;
  }

  .hero-char {
    display: inline-block;
    animation: hero-char-wave 0.78s cubic-bezier(0.16, 1, 0.3, 1) both;
    animation-delay: calc(120ms + var(--char-delay, 0ms));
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

  /* Messages List with Chat Scroll Fades & Hero Transitions */
  .spotlight-messages-box {
    flex: 1;
    min-height: 0;
    width: 100%;
    margin-bottom: 10px;
  }

  .spotlight-messages {
    max-height: 560px;
    overflow-y: auto;
    padding: 8px 4px 16px;
    display: flex;
    flex-direction: column;
    gap: 16px;
    -webkit-mask-image: linear-gradient(
      to bottom,
      transparent 0px,
      #000 var(--msg-fade-t, 0px),
      #000 calc(100% - var(--msg-fade-b, 0px)),
      transparent 100%
    );
    mask-image: linear-gradient(
      to bottom,
      transparent 0px,
      #000 var(--msg-fade-t, 0px),
      #000 calc(100% - var(--msg-fade-b, 0px)),
      transparent 100%
    );
  }

  .spotlight-messages.fade-top {
    --msg-fade-t: 20px;
  }

  .spotlight-messages.fade-bot {
    --msg-fade-b: 22px;
  }

  .spotlight-messages::-webkit-scrollbar {
    width: 4px;
  }

  .spotlight-messages::-webkit-scrollbar-track {
    background: transparent;
  }

  .spotlight-messages::-webkit-scrollbar-thumb {
    background: rgba(255, 255, 255, 0.14);
    border-radius: 4px;
  }

  :global(.light-theme) .spotlight-messages::-webkit-scrollbar-thumb {
    background: rgba(0, 0, 0, 0.14);
  }

  .message {
    display: flex;
    width: 100%;
    animation: msg-slide-in 0.35s var(--ease, cubic-bezier(0.22, 1, 0.36, 1)) both;
  }

  @keyframes msg-slide-in {
    from {
      opacity: 0;
      transform: translateY(12px);
    }
    to {
      opacity: 1;
      transform: translateY(0);
    }
  }

  .message.hero-enter-user {
    animation: hero-first-user-in 420ms cubic-bezier(0.22, 1, 0.36, 1) 210ms both;
  }

  .message.hero-enter-asst {
    animation: hero-first-assistant-in 420ms cubic-bezier(0.22, 1, 0.36, 1) 360ms both;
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

  .message.user {
    display: flex !important;
    flex-direction: row !important;
    justify-content: flex-end !important;
    align-self: flex-end !important;
    width: 100% !important;
    margin-left: auto !important;
  }

  .user-stack {
    position: relative;
    display: flex !important;
    flex-direction: column !important;
    align-items: flex-end !important;
    margin-left: auto !important;
    max-width: 84%;
    min-width: 0;
  }

  .user-attachments {
    display: flex;
    flex-wrap: wrap;
    justify-content: flex-end;
    gap: 5px;
    margin-bottom: 6px;
  }

  .msg-media-tile {
    position: relative;
    width: 58px;
    height: 58px;
    border-radius: 12px;
    overflow: hidden;
    background: rgba(255, 255, 255, 0.08);
    cursor: pointer;
    box-shadow: 0 4px 16px rgba(0, 0, 0, 0.25);
  }

  .msg-media-thumb {
    width: 100%;
    height: 100%;
    object-fit: cover;
    display: block;
  }

  .msg-attach-chip {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    height: 24px;
    padding: 0 9px;
    border-radius: 999px;
    background: rgba(36, 36, 36, 0.56);
    backdrop-filter: blur(10px);
    font-size: 11.5px;
    color: var(--chat-text, #f0f0f0);
    max-width: 220px;
  }

  .msg-attach-name {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .user-pill {
    width: fit-content;
    max-width: 100%;
    margin-left: auto;
    padding: 10px 15px;
    border-radius: 20px;
    border-bottom-right-radius: 7px;
    background: rgba(36, 36, 36, 0.54);
    backdrop-filter: blur(12px);
    -webkit-backdrop-filter: blur(12px);
    border: none !important;
    outline: none !important;
    box-shadow: 0 4px 20px rgba(0, 0, 0, 0.22);
    color: #f2f2f2;
    text-shadow: 0 1px 2px rgba(0, 0, 0, 0.45);
    font-size: 14px;
    line-height: 1.55;
    user-select: text;
    white-space: pre-wrap;
    word-break: break-word;
    overflow-wrap: anywhere;
    transition: background 0.3s ease;
  }

  :global(.light-theme) .user-pill {
    background: rgba(238, 238, 238, 0.74);
    color: #121212;
    text-shadow: none;
    box-shadow: 0 4px 16px rgba(0, 0, 0, 0.08);
  }

  .user-pill.flash {
    animation: pill-flash 750ms cubic-bezier(0.22, 1, 0.36, 1) both;
  }

  @keyframes pill-flash {
    0% {
      background: rgba(70, 70, 70, 0.72);
    }
    100% {
      background: rgba(36, 36, 36, 0.54);
    }
  }

  .auto-grow-wrap {
    display: inline-grid;
    grid-template-columns: minmax(0, 1fr);
    min-width: 140px;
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
    color: inherit;
    caret-color: currentColor;
    overflow: hidden;
  }

  .user-actions {
    position: absolute;
    top: calc(100% + 4px);
    right: 2px;
    display: flex;
    align-items: center;
    z-index: 3;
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
    transition: opacity 120ms ease, transform 120ms ease, filter 120ms ease;
  }

  .ua-set {
    display: flex;
    align-items: center;
    gap: 8px;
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
    transition: color 140ms ease, transform 140ms ease;
  }

  .ua-btn:hover {
    color: var(--chat-text, #ffffff);
  }

  .ua-btn:active {
    transform: scale(0.92);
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
    font-size: 10.5px;
    font-weight: 500;
    color: var(--chat-text-dim, rgba(255, 255, 255, 0.78));
    text-shadow: var(--chat-text-shadow, 0 1px 3px rgba(0, 0, 0, 0.75));
    white-space: nowrap;
    cursor: default;
    font-variant-numeric: tabular-nums;
  }

  .ua-time-popover {
    position: absolute;
    top: calc(100% + 6px);
    right: 0;
    padding: 4px 9px;
    border-radius: 999px;
    background: rgba(16, 16, 16, 0.92);
    backdrop-filter: blur(18px);
    -webkit-backdrop-filter: blur(18px);
    box-shadow: 0 8px 22px rgba(0, 0, 0, 0.48);
    white-space: nowrap;
    pointer-events: none;
    opacity: 0;
    transform: translateY(-4px) scale(0.92);
    filter: blur(6px);
    z-index: 320;
    transition: opacity 220ms ease, transform 240ms ease, filter 220ms ease;
  }

  :global(.light-theme) .ua-time-popover {
    background: rgba(246, 246, 246, 0.94);
    box-shadow: 0 6px 18px rgba(0, 0, 0, 0.14);
  }

  .ua-time-popover-text {
    font-size: 10.5px;
    font-weight: 600;
    color: var(--text, #f4f4f4);
    font-variant-numeric: tabular-nums;
  }

  .ua-time-wrap.is-open .ua-time-popover {
    opacity: 1;
    transform: translateY(0) scale(1);
    filter: blur(0px);
  }

  .user-version-switcher {
    display: inline-flex;
    align-items: center;
    gap: 3px;
  }

  /* Assistant Message & Actions */
  .message.assistant {
    justify-content: flex-start;
  }

  .assistant-wrapper {
    width: 100%;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .assistant-wrapper.fading {
    opacity: 0;
    transform: translateY(-8px) scale(0.985);
    filter: blur(1px);
    transition: opacity 420ms ease, transform 420ms ease, filter 420ms ease;
    pointer-events: none;
  }

  .assistant-wrapper.switching .assistant-answer,
  .assistant-wrapper.switching .think-body {
    opacity: 0.35;
    transition: opacity 140ms ease;
  }

  .assistant-answer {
    width: 100%;
    color: var(--chat-text, #f0f0f0);
    text-shadow: var(--chat-text-shadow, 0 1px 3px rgba(0, 0, 0, 0.85), 0 0 12px rgba(0, 0, 0, 0.45));
    font-size: 14px;
    line-height: 1.65;
    user-select: text;
    padding: 2px 2px;
  }

  .assistant-answer.streaming {
    line-height: 1.72;
  }

  .markdown-stream-fade {
    animation: markdownFade 220ms cubic-bezier(0.22, 1, 0.36, 1) both;
  }

  @keyframes markdownFade {
    from {
      opacity: 0.94;
    }
    to {
      opacity: 1;
    }
  }

  .stats-actions-row {
    display: flex;
    align-items: center;
    gap: 6px;
    flex-wrap: wrap;
    min-height: 23px;
    margin-top: 2px;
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
    transition: color 140ms ease, opacity 140ms ease;
    padding: 0;
  }

  .attempt-arrow:hover:not(:disabled) {
    color: var(--chat-text, #ffffff);
  }

  .attempt-arrow:disabled {
    opacity: 0.28;
    cursor: default;
  }

  .attempt-arrow.next {
    transform: rotate(-90deg);
  }

  .attempt-arrow:not(.next) {
    transform: rotate(90deg);
  }

  .attempt-label {
    font-family: var(--font-mono);
    font-size: 12px;
    font-weight: 600;
    color: var(--chat-text, #ffffff);
    text-shadow: var(--chat-text-shadow, none);
    min-width: 24px;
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
    transition: color 0.16s ease, background-color 0.16s ease;
  }

  .inline-action:hover {
    color: var(--chat-text, #ffffff);
    background: var(--chat-action-hover-bg, rgba(255, 255, 255, 0.09));
  }

  .inline-action.spinning {
    animation: regen-spin 320ms cubic-bezier(0.55, 0, 0.85, 0.36) both;
  }

  @keyframes regen-spin {
    from {
      transform: rotate(0deg) scale(1);
    }
    to {
      transform: rotate(90deg) scale(0.96);
    }
  }

  .jelly-drop {
    animation-name: jelly-drop;
    animation-duration: 680ms;
    animation-timing-function: cubic-bezier(0.22, 1, 0.36, 1);
    animation-fill-mode: both;
  }

  @keyframes jelly-drop {
    0% {
      opacity: 0;
      transform: translateY(-6px) scale(0.84);
      filter: blur(1.5px);
    }
    60% {
      opacity: 1;
      transform: translateY(1px) scale(1.02);
      filter: blur(0);
    }
    100% {
      opacity: 1;
      transform: translateY(0) scale(1);
      filter: blur(0);
    }
  }

  .copy-icon-wrap {
    position: relative;
    width: 15px;
    height: 15px;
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
      opacity 460ms cubic-bezier(0.22, 1, 0.36, 1),
      transform 560ms cubic-bezier(0.34, 1.56, 0.64, 1);
  }

  .icon-copy {
    opacity: 1;
    transform: scale(1) rotate(0deg);
  }

  .icon-check {
    opacity: 0;
    transform: scale(0.45) rotate(-14deg);
  }

  .copy-icon-wrap.copied .icon-copy {
    opacity: 0;
    transform: scale(0.45) rotate(14deg);
  }

  .copy-icon-wrap.copied .icon-check {
    opacity: 1;
    transform: scale(1) rotate(0deg);
    color: var(--chat-text, #fff);
  }

  .stopped-info {
    display: inline-flex;
    align-items: center;
    gap: 7px;
    margin-top: 8px;
    padding-left: 2px;
    color: var(--chat-text-faint, #8a8a8a);
    font-style: italic;
    font-size: 12.5px;
    line-height: 1.4;
  }

  .stopped-icon {
    display: flex;
  }

  .stopped-text {
    white-space: pre-wrap;
    font-style: italic;
  }

  /* Thinking Block from Chat.svelte */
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
    from {
      opacity: 0;
      transform: translateY(5px) scale(0.98);
    }
    to {
      opacity: 1;
      transform: translateY(0) scale(1);
    }
  }

  .think-head:hover {
    background: var(--chat-action-hover-bg, rgba(255, 255, 255, 0.06));
  }

  .think-icon {
    display: flex;
    align-items: center;
    color: var(--chat-text-dim, rgba(255, 255, 255, 0.85));
    filter: var(--chat-icon-shadow, drop-shadow(0 1px 2px rgba(0, 0, 0, 0.6)));
    transition: color 0.15s ease;
  }

  .think-head.active .think-icon {
    color: var(--chat-text, #ffffff);
  }

  .bulb-liquid {
    fill: currentColor;
    opacity: 0.9;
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

  :global(.light-theme) .think-label.wave,
  :global(.chat-surface-light) .think-label.wave {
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
    from {
      background-position: 150% 0;
    }
    to {
      background-position: -150% 0;
    }
  }

  .think-label.done {
    color: var(--chat-text-dim, rgba(255, 255, 255, 0.78));
  }

  .think-timer {
    font-family: var(--font-mono, monospace);
    font-size: 12px;
    color: var(--chat-text-faint, rgba(255, 255, 255, 0.68));
    font-weight: 500;
    font-variant-numeric: tabular-nums;
  }

  .think-chevron {
    display: flex;
    align-items: center;
    color: var(--chat-text-dim, rgba(255, 255, 255, 0.75));
    transition: transform 0.4s cubic-bezier(0.16, 1, 0.3, 1);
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
    max-height: 280px;
    overflow-y: auto;
    padding: 8px 10px 8px 2px;
    font-size: 13px;
    line-height: 1.62;
    color: var(--chat-text-dim, rgba(255, 255, 255, 0.82));
    text-shadow: var(--chat-text-shadow, 0 1px 2px rgba(0, 0, 0, 0.85));
    word-break: break-word;
    overflow-wrap: anywhere;
    user-select: text;
    -webkit-mask-image: linear-gradient(
      to bottom,
      transparent 0,
      #000 22px,
      #000 calc(100% - 22px),
      transparent 100%
    );
    mask-image: linear-gradient(
      to bottom,
      transparent 0,
      #000 22px,
      #000 calc(100% - 22px),
      transparent 100%
    );
  }

  .think-scroll :global(p) {
    margin: 0.35em 0;
    font-size: 13px;
    line-height: 1.62;
  }

  .web-search-segment,
  .web-fetch-segment,
  .calculator-segment {
    margin: 4px 0;
  }

  .media-looking-wrap {
    display: inline-flex;
    align-items: center;
    padding: 4px 0;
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
    background: var(--chat-text-dim, #888);
    animation: dot-pulse 1.2s infinite;
  }

  .typing-dots span:nth-child(2) {
    animation-delay: 0.15s;
  }

  .typing-dots span:nth-child(3) {
    animation-delay: 0.3s;
  }

  @keyframes dot-pulse {
    0%,
    100% {
      opacity: 0.25;
      transform: translateY(0);
    }
    50% {
      opacity: 1;
      transform: translateY(-3px);
    }
  }

  .continue-smills-row {
    width: 100%;
    display: flex;
    justify-content: flex-end;
    align-items: center;
    margin-bottom: 6px;
    padding: 0 4px;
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
    color: var(--chat-text-dim, rgba(255, 255, 255, 0.72));
    text-shadow: var(--chat-text-shadow, none);
    font-size: 11.5px;
    font-weight: 500;
    padding: 2px 0;
    margin: 0;
    cursor: pointer;
    transition: color 0.18s ease;
    user-select: none;
  }

  .btn-continue-smills:hover {
    color: var(--chat-text, #ffffff);
  }

  .ext-icon {
    display: flex;
    opacity: 0.85;
  }

  /* Composer Input Pill matching Chat.svelte */
  .spotlight-input-area {
    width: 100%;
    padding: 0;
  }

  .spotlight-composer-wrap {
    position: relative;
    width: 100%;
  }

  .scroll-bottom-btn {
    position: absolute;
    right: 10px;
    bottom: calc(100% + 10px);
    z-index: 12;
    width: 32px;
    height: 32px;
    border-radius: 50%;
    border: none;
    outline: none;
    background: rgba(24, 24, 24, 0.48);
    backdrop-filter: blur(12px);
    -webkit-backdrop-filter: blur(12px);
    color: rgba(255, 255, 255, 0.92);
    box-shadow: 0 10px 28px rgba(0, 0, 0, 0.34);
    display: flex;
    align-items: center;
    justify-content: center;
    cursor: pointer;
    padding: 0;
    overflow: hidden;
    transition:
      background-color 180ms ease,
      transform 200ms cubic-bezier(0.34, 1.45, 0.5, 1);
  }

  .scroll-bottom-btn:hover:not(.launching) {
    background: rgba(34, 34, 34, 0.68);
    transform: translateY(-1.5px) scale(1.06);
  }

  :global(.light-theme) .scroll-bottom-btn {
    background: rgba(240, 240, 240, 0.72);
    color: #121212;
    box-shadow: 0 10px 24px rgba(0, 0, 0, 0.12);
  }

  .scroll-bottom-morph {
    position: relative;
    width: 100%;
    height: 100%;
    display: flex;
    align-items: center;
    justify-content: center;
  }

  .input-pill.zcode {
    position: relative;
    width: 100%;
    margin: 0;
    display: flex;
    flex-direction: column;
    align-items: stretch;
    gap: 0;
    padding: 9px 11px 7px;
    background: rgba(24, 24, 24, 0.34);
    backdrop-filter: blur(14px);
    -webkit-backdrop-filter: blur(14px);
    border: none !important;
    outline: none !important;
    border-radius: 24px;
    min-height: 64px;
    box-shadow: 0 8px 28px rgba(0, 0, 0, 0.24);
    box-sizing: border-box;
    transition: background 0.3s ease;
  }

  .input-pill.zcode.is-docked {
    background: rgba(24, 24, 24, 0.42);
    box-shadow: 0 12px 34px rgba(0, 0, 0, 0.3);
  }

  :global(.light-theme) .input-pill.zcode {
    background: rgba(240, 240, 240, 0.56);
    box-shadow: 0 8px 24px rgba(0, 0, 0, 0.08);
  }

  :global(.light-theme) .input-pill.zcode.is-docked {
    background: rgba(240, 240, 240, 0.66);
  }

  @keyframes pill-frost-in {
    0% {
      background: rgba(24, 24, 24, 0);
      backdrop-filter: blur(0px);
      -webkit-backdrop-filter: blur(0px);
    }
    100% {
      background: rgba(24, 24, 24, 0.34);
      backdrop-filter: blur(14px);
      -webkit-backdrop-filter: blur(14px);
    }
  }

  @keyframes pill-frost-in-light {
    0% {
      background: rgba(240, 240, 240, 0);
      backdrop-filter: blur(0px);
      -webkit-backdrop-filter: blur(0px);
    }
    100% {
      background: rgba(240, 240, 240, 0.56);
      backdrop-filter: blur(14px);
      -webkit-backdrop-filter: blur(14px);
    }
  }

  .attach-tray {
    display: flex;
    flex-direction: row;
    flex-wrap: wrap;
    gap: 5px;
    padding: 0 0 5px 0;
    align-items: center;
  }

  .attach-media-tile {
    position: relative;
    width: 38px;
    height: 38px;
    border-radius: 10px;
    overflow: hidden;
    background: rgba(255, 255, 255, 0.08);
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
    width: 18px;
    height: 18px;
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
    top: 2px;
    right: 2px;
    width: 15px;
    height: 15px;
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
    transition: opacity 0.14s ease, transform 0.14s ease;
  }

  .attach-media-tile:hover .attach-tile-remove {
    opacity: 1;
    transform: scale(1);
  }

  .attach-chip {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    height: 24px;
    padding: 0 7px 0 8px;
    border-radius: 9999px;
    background: rgba(255, 255, 255, 0.09);
    max-width: 190px;
  }

  :global(.light-theme) .attach-chip {
    background: rgba(0, 0, 0, 0.06);
  }

  .attach-chip-icon {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    color: #a1a1aa;
    flex-shrink: 0;
  }

  .attach-chip-name {
    font-size: 11.5px;
    font-weight: 500;
    color: var(--text, #f0f0f0);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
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
  }

  .attach-chip-remove:hover {
    color: var(--text, #ffffff);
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
    font-family: var(--font-sans, inherit);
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

  .ta-backdrop {
    position: absolute;
    top: 0;
    left: 0;
    width: 100%;
    padding: 4px 2px 6px;
    font-family: inherit;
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
    width: 100%;
    border: none;
    background: none;
    color: #ffffff;
    font-family: inherit;
    font-size: 14px;
    line-height: 1.5;
    resize: none;
    outline: none;
    min-height: 32px;
    max-height: 160px;
    padding: 4px 2px 6px;
    box-sizing: border-box;
    overflow-y: hidden;
    transition: height 220ms cubic-bezier(0.22, 1, 0.36, 1);
  }

  :global(.light-theme) .input-pill.zcode .input-textarea {
    color: #111111;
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

  :global(.light-theme) .search-token-pill {
    color: #2563eb;
  }

  :global(.light-theme) .search-token-pill.hovered {
    background: rgba(37, 99, 235, 0.12);
    color: #1d4ed8;
  }

  .sent-search-tag {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    color: #93c5fd;
    font-weight: 560;
    vertical-align: baseline;
  }

  :global(.light-theme) .sent-search-tag {
    color: #2563eb;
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

  .input-bottom {
    position: relative;
    z-index: 20;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    margin-top: 6px;
    width: 100%;
  }

  .input-left,
  .input-right {
    display: flex;
    align-items: center;
    gap: 6px;
  }

  .input-left {
    min-width: 0;
    transition: opacity 380ms cubic-bezier(0.22, 1, 0.36, 1);
  }

  .input-left.is-dictating {
    opacity: 0.34;
  }

  .attach-wrap {
    position: relative;
    display: inline-flex;
    align-items: center;
  }

  .icon-btn {
    width: 32px;
    height: 32px;
    min-width: 32px;
    display: flex;
    align-items: center;
    justify-content: center;
    border: none;
    background: transparent;
    color: rgba(255, 255, 255, 0.84);
    filter: drop-shadow(0 1px 2px rgba(0, 0, 0, 0.4));
    cursor: pointer;
    border-radius: 50%;
    transition: all 0.16s ease;
  }

  .icon-btn:hover {
    background: rgba(255, 255, 255, 0.12);
    color: #ffffff;
  }

  :global(.light-theme) .icon-btn {
    color: rgba(0, 0, 0, 0.75);
    filter: none;
  }

  :global(.light-theme) .icon-btn:hover {
    background: rgba(0, 0, 0, 0.08);
    color: #000000;
  }

  .plus-rotor {
    display: inline-flex;
    align-items: center;
    justify-content: center;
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

  :global(.light-theme) .plus-menu-btn {
    color: #242424;
  }

  .plus-menu-btn:hover {
    color: #fff;
  }

  :global(.light-theme) .plus-menu-btn:hover {
    color: #000;
  }

  .plus-menu-btn.active-item {
    color: #60a5fa;
  }

  .plus-menu-btn.disabled-item {
    opacity: 0.42;
    cursor: not-allowed;
  }

  .popover-item-hint {
    font-size: 10.5px;
    color: rgba(255, 255, 255, 0.5);
    margin-left: auto;
  }

  :global(.light-theme) .popover-item-hint {
    color: rgba(0, 0, 0, 0.45);
  }

  .popover-icon-box {
    display: flex;
    align-items: center;
    justify-content: center;
    width: 18px;
    height: 18px;
    color: #9e9e9e;
    flex-shrink: 0;
    transition: color 0.14s ease;
  }

  .plus-menu-btn:hover .popover-icon-box {
    color: #fff;
  }

  :global(.light-theme) .plus-menu-btn:hover .popover-icon-box {
    color: #111;
  }

  .plus-menu-btn.active-item .popover-icon-box {
    color: #60a5fa;
  }

  .plus-menu-label {
    flex: 1;
    white-space: nowrap;
  }

  .popover-item-check {
    display: flex;
    color: #60a5fa;
    margin-left: auto;
  }

  .clip-anim-box {
    transform-origin: 50% 50%;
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

  /* Send & Stop Morph matching Chat.svelte + ArrowPlaneMorph */
  .icon-btn.send {
    background: rgba(255, 255, 255, 0.14);
    color: rgba(255, 255, 255, 0.42);
    border-radius: 50%;
    width: 34px;
    height: 34px;
    min-width: 34px;
    padding: 0;
    filter: none;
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
    background: rgba(0, 0, 0, 0.1);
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
    0% {
      border-radius: 4px;
      transform: rotate(0deg) scale(1);
    }
    16% {
      border-radius: 50%;
      transform: rotate(0deg) scale(1);
    }
    30% {
      border-radius: 4px;
      transform: rotate(0deg) scale(1);
    }
    46% {
      border-radius: 4px;
      transform: rotate(90deg) scale(1.06);
    }
    62% {
      border-radius: 4px;
      transform: rotate(0deg) scale(0.97);
    }
    78% {
      border-radius: 50%;
      transform: rotate(0deg) scale(1);
    }
    100% {
      border-radius: 4px;
      transform: rotate(0deg) scale(1);
    }
  }

  .icon-btn.send:not(.generating) .stop-shape {
    animation: none;
    transform: scale(0.55);
    opacity: 0;
    transition: transform 280ms cubic-bezier(0.22, 1, 0.36, 1), opacity 220ms ease;
  }

  /* Error Banner */
  .spotlight-error {
    margin: 0 0 8px;
    width: 100%;
    box-sizing: border-box;
  }

  .message-error {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 8px 12px;
    border-radius: 16px;
    background: rgba(255, 85, 102, 0.16);
    backdrop-filter: blur(12px);
    -webkit-backdrop-filter: blur(12px);
    border: 1px solid rgba(255, 85, 102, 0.28);
    color: #ff6b7a;
    font-size: 12.5px;
  }

  .error-banner-text {
    flex: 1;
    min-width: 0;
  }

  .error-dismiss-btn {
    border: none;
    background: transparent;
    color: inherit;
    opacity: 0.7;
    cursor: pointer;
    padding: 3px;
    border-radius: 50%;
    display: flex;
    align-items: center;
    justify-content: center;
  }

  .error-dismiss-btn:hover {
    opacity: 1;
    background: rgba(255, 85, 102, 0.18);
  }

  /* Media Preview Overlay */
  .image-preview-overlay {
    position: fixed;
    inset: 0;
    z-index: 9999;
    background: rgba(0, 0, 0, 0.82);
    backdrop-filter: blur(16px);
    -webkit-backdrop-filter: blur(16px);
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 20px;
  }

  .image-preview-stage {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 12px;
    max-width: 100%;
    max-height: 100%;
  }

  .image-preview-media {
    max-width: 400px;
    max-height: 440px;
    border-radius: 16px;
    object-fit: contain;
    transition: transform 0.22s ease;
  }

  .image-preview-bar {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 5px 10px;
    border-radius: 999px;
    background: rgba(34, 34, 38, 0.9);
  }

  .preview-action-btn {
    width: 28px;
    height: 28px;
    border-radius: 50%;
    border: none;
    background: transparent;
    color: #e5e5e5;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    cursor: pointer;
  }

  .preview-action-btn:hover {
    background: rgba(255, 255, 255, 0.14);
    color: #ffffff;
  }
</style>
