<script lang="ts">
  import { onMount, onDestroy, tick } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import { get } from 'svelte/store';
  import { blur, fade, fly, slide } from 'svelte/transition';
  import { cubicOut } from 'svelte/easing';
  import Icon from './Icon.svelte';
  import ArrowPlaneMorph from './ArrowPlaneMorph.svelte';
  import PopoverTray from './PopoverTray.svelte';
  import { animateScrollToBottom, type SmoothScrollHandle } from '../utils/smoothScroll';
  import { groupStepsForDisplay, fmtDuration } from '../utils/stepGrouping';
  import { smoothReveal } from '../utils/transitions';
  import FileTypeIcon from './FileTypeIcon.svelte';
  import ModelSelect from './ModelSelect.svelte';
  import MicButton from './MicButton.svelte';
  import ThinkingControl from './ThinkingControl.svelte';
  import { getThinkingRequestParams } from '../stores/thinking';
  import DictationMirror from './DictationMirror.svelte';
  import VoiceDictationOverlay from './VoiceDictationOverlay.svelte';
  import SttModelPopover from './SttModelPopover.svelte';
  import { DictationController } from '../audio/dictationController.svelte';
  import Markdown from './Markdown.svelte';
  import { prepareStreamingSource } from '../markdown';
  import Odometer from './Odometer.svelte';
  import { engine, loadedCtx, deferCtxRingIntro } from '../stores/engine';
  import { appConfig, cloudModel, currentView, webSearchConfig, loadWebSearchConfig, splashComplete, entranceAnimationsFinished } from '../stores/config';
  import { openrouterStore } from '../stores/openrouterStore.svelte';
  import { groqStore } from '../stores/groqStore.svelte';
  import { geminiStore } from '../stores/geminiStore.svelte';
  import ContextRing from './ContextRing.svelte';
  import ChatFileDrawer from './ChatFileDrawer.svelte';
  import { chatTitling, deriveTitle } from '../stores/chat';
  import { findUserProject } from '../stores/projects';
  import {
    activeCodeSession,
    activeCodeSessionId,
    activeCodeProjectId,
    codeSessionResetNonce,
    ensureActiveCodeSession,
    saveCodeSessionMessages,
    renameCodeSession,
    setCodeGenerating,
  } from '../stores/codeSessions';
  import {
    showNotchNotice,
    showNotchFromError,
    clearNotchByTag,
  } from '../stores/statusNotch';
  import {
    registerCanvasFile,
    activeProjectRoot,
    openFileTab,
    openReviewTab,
    openSubagentTab,
    openFlockTab,
    openMarkdownTab,
    openSideQuestionTab,
    workspaceRefreshTick,
    clearSessionFiles,
    sessionFiles,
    canvasStore,
  } from '../stores/canvas';
  import { initSubagentListeners, clearSubagentsStore, subagentsStore } from '../stores/subagents';
  import { createSideQuestion } from '../stores/sideQuestions';
  import { initFlockListener, flockStore } from '../stores/flock';
  import { skillsStore, refreshSkills, fetchSkillContent } from '../stores/skills';
  import { notifyGridPromptSent, notifyGridToken } from '../stores/gridFx';
  import { showFileTooltip, hideFileTooltip, formatFullFilePath } from '../stores/fileTooltip';
  import SmartDiffViewer from './SmartDiffViewer.svelte';
  import WorkingGlyph from './WorkingGlyph.svelte';
  import SubagentGlyph from './SubagentGlyph.svelte';
  import FlockGlyph from './FlockGlyph.svelte';
  import AskUserPanel from './AskUserPanel.svelte';
  import WaitingInputGlyph from './WaitingInputGlyph.svelte';
  import type { AskUserRequest, ChatAttachment, CodeMessage, CodeStep, TodoItem, UserMessageSegment } from '../types';

  interface Project {
    name: string;
    path: string;
  }

  const PROJECTS_KEY = 'smills_code_projects';
  const ACTIVE_KEY = 'smills_code_active';
  const fmtCount = (n: number): string => Math.round(n).toLocaleString('en-US').replace(/,/g, ' ');

  const CODE_HERO_PHRASES = [
    "Center a div or I'm deleting Windows",
    "Make me GTA 6 in pure HTML in 5 minutes",
    "The Rust compiler is yelling at me again, save me...",
    "Just please don't delete System32...",
    "Write code so it works and I don't get blamed",
    "Agent, look around the folder and find where I messed up",
    "Why did this script work yesterday, but not today?!",
    "Fix my bug, don't ask questions.",
    "I have no idea how it works, just don't break it.",
    "Can you hack the Pentagon with CSS?",
    "Does this AI know how to center a div?",
    "Back in my day it was Ctrl+C, Ctrl+V...",
  ];

  let phraseQueue = $state<string[]>([]);
  let currentPhrase = $state('');
  let currentPhraseChars = $state<{ ch: string; key: number }[]>([]);
  let phraseKeyCounter = 0;
  let heroPhraseTimer: ReturnType<typeof setInterval> | null = null;
  let phraseExiting = $state(false);

  function shufflePhrases(arr: string[]): string[] {
    const copy = [...arr];
    for (let i = copy.length - 1; i > 0; i--) {
      const j = Math.floor(Math.random() * (i + 1));
      [copy[i], copy[j]] = [copy[j], copy[i]];
    }
    return copy;
  }

  let phraseExitTimer: ReturnType<typeof setTimeout> | null = null;

  function advanceHeroPhrase() {
    phraseExiting = true;
    if (phraseExitTimer) clearTimeout(phraseExitTimer);
    phraseExitTimer = setTimeout(() => {
      phraseExitTimer = null;
      if (phraseQueue.length === 0) {
        phraseQueue = shufflePhrases(CODE_HERO_PHRASES);
      }
      const next = phraseQueue.shift() || CODE_HERO_PHRASES[0];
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
    phraseQueue = shufflePhrases(CODE_HERO_PHRASES);
    const first = phraseQueue.shift() || CODE_HERO_PHRASES[0];
    currentPhrase = first;
    currentPhraseChars = first.split('').map(ch => ({
      ch,
      key: ++phraseKeyCounter,
    }));
    phraseExiting = false;
  }

  $effect(() => {
    const active = messages.length === 0 && $currentView === 'code';
    if (!active) {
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
    if (!heroPhraseTimer) {
      heroPhraseTimer = setInterval(advanceHeroPhrase, 5000);
    }
    return () => {
      if (heroPhraseTimer) {
        clearInterval(heroPhraseTimer);
        heroPhraseTimer = null;
      }
    };
  });

  let projects = $state<Project[]>([]);
  let activePath = $state<string | null>(null);
  const activeProject = $derived(projects.find(p => p.path === activePath));

  let pickerOpen = $state(false);
  let pickerPos = $state<{ x: number; y: number; up: boolean } | null>(null);
  let picking = $state(false);
  let pickError = $state('');

  let inputText = $state('');
  let messages = $state<CodeMessage[]>([]);
  let isGenerating = $state(false);
  let generatingSessionId = $state<string | null>(null);
  let activeTurnId = $state<string | null>(null);
  let timerStart = $state<number>(0);
  let activeTimerSecs = $state<number>(0);
  let timerInterval: ReturnType<typeof setInterval> | null = null;

  let openSteps = $state<Record<string, boolean>>({});
  let expandedStepIds = $state<Record<string, boolean>>({});
  let expandedGroupIds = $state<Record<string, boolean>>({});
  let expandedReviewIds = $state<Record<string, boolean>>({});

  let planExpandedByMsg = $state<Record<string, boolean>>({});
  let planClosingByMsg = $state<Record<string, boolean>>({});
  let planCloseTimers: Record<string, ReturnType<typeof setTimeout>> = {};
  let planUpdatingTurnId = $state<string | null>(null);
  let liveToolHint = $state('');
  let liveActivityLabel = $state('');
  let liveWorking = $state(false);
  let activeAskUser = $state<AskUserRequest | null>(null);

  async function handleAskUserSubmit(payload: {
    skipped: boolean;
    selectedIndex: number | null;
    selectedLabel: string | null;
    customText: string | null;
  }) {
    const req = activeAskUser;
    if (!req) return;
    activeAskUser = null;
    try {
      const { invoke } = await import('@tauri-apps/api/core');
      await invoke('respond_ask_user', {
        requestId: req.request_id,
        skipped: payload.skipped,
        selectedIndex: payload.selectedIndex,
        selectedLabel: payload.selectedLabel,
        customText: payload.customText,
      });
    } catch (e) {
      showNotchFromError(String(e), 'chat', { tag: 'code-notice' });
    }
  }

  function collapsePlanSmooth(msgId: string) {
    if (!planExpandedByMsg[msgId] || planClosingByMsg[msgId]) return;
    if (planCloseTimers[msgId]) {
      clearTimeout(planCloseTimers[msgId]);
    }
    planClosingByMsg = { ...planClosingByMsg, [msgId]: true };
    planCloseTimers[msgId] = setTimeout(() => {
      planExpandedByMsg = { ...planExpandedByMsg, [msgId]: false };
      planClosingByMsg = { ...planClosingByMsg, [msgId]: false };
      delete planCloseTimers[msgId];
    }, 260);
  }

  function toggleMsgPlan(msgId: string) {
    if (planCloseTimers[msgId]) {
      clearTimeout(planCloseTimers[msgId]);
      delete planCloseTimers[msgId];
    }
    if (planExpandedByMsg[msgId] && !planClosingByMsg[msgId]) {
      collapsePlanSmooth(msgId);
    } else {
      planClosingByMsg = { ...planClosingByMsg, [msgId]: false };
      planExpandedByMsg = { ...planExpandedByMsg, [msgId]: true };
    }
  }

  function formatCmdDescription(rawDesc: string, isRunning: boolean): string {
    const clean = rawDesc.trim();
    if (!clean) return isRunning ? 'Running command' : 'Ran command';
    const stripped = clean.replace(/^(?:running|ran|run)\s+/i, '');
    const body = stripped.length > 0 ? stripped : clean;
    return isRunning ? `Running ${body}` : `Ran ${body}`;
  }

  function edgeFadeMask(node: HTMLElement) {
    const update = () => {
      const canScroll = node.scrollHeight > node.clientHeight + 2;
      const top = canScroll && node.scrollTop > 4;
      const bottom = canScroll && node.scrollTop + node.clientHeight < node.scrollHeight - 4;
      node.dataset.fadeTop = top ? 'true' : 'false';
      node.dataset.fadeBottom = bottom ? 'true' : 'false';
    };
    const ro = new ResizeObserver(update);
    const mo = new MutationObserver(update);
    ro.observe(node);
    mo.observe(node, { childList: true, subtree: true });
    node.addEventListener('scroll', update, { passive: true });
    requestAnimationFrame(update);
    return {
      destroy() {
        ro.disconnect();
        mo.disconnect();
        node.removeEventListener('scroll', update);
      },
    };
  }

  function hasRunningTerminalStep(msg: CodeMessage): boolean {
    return (msg.steps || []).some(
      s => (s.kind === 'command' || s.kind === 'terminal_group') && s.status === 'running',
    );
  }

  function hasActiveFileOrPlanWork(msg: CodeMessage): boolean {
    if (!isGenerating || activeTurnId !== msg.id) return false;
    if (activeAskUser) return false;
    if (hasRunningTerminalStep(msg)) return false;
    if (liveWorking || planUpdatingTurnId === msg.id) return true;
    return (msg.steps || []).some(
      s => (s.kind === 'write' || s.kind === 'edit') && s.status === 'running',
    );
  }

  function parseCommandExitCode(content: string | undefined): number | null {
    if (!content) return null;
    const m = content.match(/^Exit code:\s*(-?\d+)/m);
    if (!m) return null;
    const n = parseInt(m[1], 10);
    return Number.isFinite(n) ? n : null;
  }

  function getActiveStatusLabel(msg: CodeMessage): string {
    if (liveToolHint) return liveToolHint;
    const steps = msg.steps || [];
    const runningSteps = steps.filter(s => s.status === 'running');
    const activeStep = runningSteps.length > 0 ? runningSteps[runningSteps.length - 1] : null;

    if (activeStep && (activeStep.kind === 'terminal_group' || activeStep.kind === 'command')) {
      if (activeStep.description) {
        return formatCmdDescription(activeStep.description, true);
      }
      const rawCmd = activeStep.kind === 'terminal_group'
        ? (activeStep.subCommands?.filter(sc => sc.status === 'running').pop()?.command || activeStep.detail || '')
        : (activeStep.detail || '');
      const cleanCmd = rawCmd.trim().replace(/\s+/g, ' ');
      const shortCmd = cleanCmd.length > 38 ? cleanCmd.slice(0, 37) + '…' : cleanCmd;
      return shortCmd ? `Running ${shortCmd}` : 'Running command';
    }

    if (liveActivityLabel) return liveActivityLabel;
    if (!activeStep) return 'Working';

    if (activeStep.kind === 'reasoning') return 'Thinking';
    if (activeStep.kind === 'skill') return activeStep.title || 'Loading skill';
    if (activeStep.kind === 'write') return activeStep.fileName ? `Writing ${activeStep.fileName}` : 'Writing file';
    if (activeStep.kind === 'edit') return activeStep.fileName ? `Editing ${activeStep.fileName}` : 'Editing file';
    if (activeStep.kind === 'read' || activeStep.kind === 'list_dir' || activeStep.kind === 'search') {
      const isExplore = (s: CodeStep) => s.kind === 'read' || s.kind === 'list_dir' || s.kind === 'search';
      let trailingExplore = 0;
      for (let i = steps.length - 1; i >= 0; i--) {
        if (isExplore(steps[i])) trailingExplore++;
        else if (steps[i].kind !== 'reasoning') break;
      }
      if (trailingExplore >= 2 || runningSteps.filter(isExplore).length >= 2) {
        return 'Exploring project structure';
      }
      if (activeStep.kind === 'read') return activeStep.fileName ? `Reading ${activeStep.fileName}` : 'Reading files';
      if (activeStep.kind === 'list_dir') return 'Exploring project';
      return activeStep.detail ? `Searching ${activeStep.detail.slice(0, 28)}` : 'Searching codebase';
    }
    if (activeStep.kind === 'activity') return 'Updating plan';
    if (activeStep.kind === 'subagent') {
      return `Waiting for ${activeStep.subagentName || 'subagent'}...`;
    }
    return 'Working';
  }

  function stickPre(node: HTMLElement, isRunning: boolean) {
    let autoStick = true;
    const onScroll = () => {
      const dist = node.scrollHeight - node.scrollTop - node.clientHeight;
      autoStick = dist < 24;
    };
    node.addEventListener('scroll', onScroll, { passive: true });

    const observer = new MutationObserver(() => {
      if (isRunning && autoStick) {
        node.scrollTop = node.scrollHeight;
      }
    });
    observer.observe(node, { childList: true, characterData: true, subtree: true });

    if (isRunning) {
      node.scrollTop = node.scrollHeight;
    }

    return {
      update(nextRunning: boolean) {
        isRunning = nextRunning;
        if (isRunning && autoStick) {
          node.scrollTop = node.scrollHeight;
        }
      },
      destroy() {
        node.removeEventListener('scroll', onScroll);
        observer.disconnect();
      },
    };
  }

  let stickToBottom = $state(true);

  interface WorkspacePathEntry {
    path: string;
    name: string;
    dir: string;
    size: number;
    is_dir: boolean;
  }
  let workspacePaths = $state<WorkspacePathEntry[]>([]);
  let composerMentions = $state<Array<{ path: string; name: string }>>([]);
  let composerQuotes = $state<Array<{ id: string; text: string }>>([]);
  let glyphVisibleTurn = $state<string | null>(null);
  let convInnerEl = $state<HTMLDivElement | null>(null);
  let isComposerEmpty = $state(true);
  let mentionOpen = $state(false);

  interface SlashActionDef {
    id: string;
    name: string;
    description: string;
    icon: string;
  }

  const BASE_SLASH_ACTIONS: SlashActionDef[] = [
    {
      id: 'subagent',
      name: 'subagent',
      description: 'Delegate this task to an isolated subagent.',
      icon: 'subagent',
    },
  ];

  const allSlashActions = $derived.by<SlashActionDef[]>(() => {
    const skillItems: SlashActionDef[] = $skillsStore
      .filter(s => !s.disable_slash_command)
      .map(s => ({
        id: s.name,
        name: s.name,
        description: s.description || `Run /${s.name} skill`,
        icon: s.icon || 'spark',
      }));
    return [...BASE_SLASH_ACTIONS, ...skillItems];
  });

  let slashOpen = $state(false);
  let slashQuery = $state('');
  let slashActiveIdx = $state(0);
  let activeSlashRange: { node: Text; slashOffset: number; endOffset: number; query: string } | null = null;

  const filteredSlashActions = $derived.by(() => {
    const q = slashQuery.trim().toLowerCase();
    if (!q) return allSlashActions;
    return allSlashActions.filter(
      a => a.name.toLowerCase().includes(q) || a.description.toLowerCase().includes(q),
    );
  });

  async function resolveSlashDirective(id: string): Promise<string> {
    if (id === 'subagent') {
      return `<slash_action name="subagent">MANDATORY: The user explicitly invoked /subagent. If this is a real task, delegate it via spawn_subagent with a clear self-contained task. If it is only a joke or casual greeting, reply normally without spawning.</slash_action>`;
    }
    return `<slash_skill name="${id}">MANDATORY: The user explicitly invoked /${id}. Your VERY FIRST tool call MUST be read_skill(name="${id}") to read the full protocol, and then follow it strictly. Do NOT start editing or creating project files before loading and following this skill. Only skip if the user's message is pure casual banter/greeting with no task.</slash_skill>`;
  }

  function slashIconSvg(id: string): string {
    if (id === 'subagent') {
      return '<svg width="13" height="13" viewBox="0 0 20 20" fill="none" stroke="currentColor" stroke-width="1.65" stroke-linecap="round"><circle cx="10" cy="7.2" r="2.6"/><path d="M5.2 15.6c.7-2.4 2.5-3.6 4.8-3.6s4.1 1.2 4.8 3.6"/></svg>';
    }
    if (id === 'flock') {
      return '<svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="5" r="2.5"/><circle cx="5.5" cy="17" r="2.5"/><circle cx="18.5" cy="17" r="2.5"/><line x1="10.6" y1="7.2" x2="6.9" y2="14.8"/><line x1="13.4" y1="7.2" x2="17.1" y2="14.8"/><line x1="8" y1="17" x2="16" y2="17"/></svg>';
    }
    return '<svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.85" stroke-linecap="round" stroke-linejoin="round"><path d="M12 3l2.2 5.8L20 11l-5.8 2.2L12 19l-2.2-5.8L4 11l5.8-2.2z"/></svg>';
  }
  let mentionQuery = $state('');
  let mentionResults = $state<WorkspacePathEntry[]>([]);
  let mentionActiveIdx = $state(0);
  let activeMentionRange: { node: Text; atOffset: number; endOffset: number; query: string } | null = null;

  const knownFilePaths = $derived.by<string[]>(() => {
    const set = new Set<string>();
    for (const w of workspacePaths) set.add(w.path);
    for (const k of Object.keys($sessionFiles)) set.add(k);
    return Array.from(set);
  });

  function scorePathMatch(item: WorkspacePathEntry, query: string): number {
    const q = query.trim().toLowerCase();
    if (!q) return 100;
    const nl = item.name.toLowerCase();
    const pl = item.path.toLowerCase();
    if (nl === q) return 1000;
    if (nl.startsWith(q)) return 800 - nl.length;
    if (nl.includes(q)) return 600 - nl.indexOf(q) * 3 - nl.length;
    if (pl.includes(q)) return 400 - pl.length;

    let ni = 0;
    for (const ch of nl) {
      if (ch === q[ni]) ni++;
      if (ni === q.length) return 250 - nl.length;
    }
    let pi = 0;
    for (const ch of pl) {
      if (ch === q[pi]) pi++;
      if (pi === q.length) return 120 - pl.length;
    }
    return -1;
  }

  const recentMentionEntries = $derived.by<WorkspacePathEntry[]>(() => {
    const seen = new Set<string>();
    const byPath = new Map<string, WorkspacePathEntry>();
    for (const wp of workspacePaths) byPath.set(wp.path, wp);

    const recent: Array<{ path: string; ts: number }> = [];
    for (const [p, f] of Object.entries($sessionFiles)) {
      recent.push({ path: p, ts: f.updatedAt || 0 });
    }
    recent.sort((a, b) => b.ts - a.ts);

    for (const tab of $canvasStore.tabs || []) {
      if (tab.kind === 'file' && tab.path) {
        recent.push({ path: tab.path, ts: 0 });
      }
    }

    const out: WorkspacePathEntry[] = [];
    for (const item of recent) {
      const norm = item.path.replace(/\\/g, '/');
      if (!norm || seen.has(norm)) continue;
      seen.add(norm);
      const found = byPath.get(norm);
      if (found) {
        out.push(found);
      } else {
        const parts = norm.split('/');
        const name = parts.pop() || norm;
        out.push({ path: norm, name, dir: parts.join('/'), size: 0, is_dir: false });
      }
    }
    return out;
  });

  const groupedMentions = $derived.by(() => {
    const q = mentionQuery.trim();
    const recentScored = recentMentionEntries
      .map(item => ({ item, score: scorePathMatch(item, q) }))
      .filter(s => s.score >= 0)
      .sort((a, b) => b.score - a.score)
      .slice(0, 4)
      .map(s => s.item);

    const recentSet = new Set(recentScored.map(r => r.path));
    const otherFiles = mentionResults.filter(it => !recentSet.has(it.path)).slice(0, 10);
    const flat = [...recentScored, ...otherFiles];
    return { recent: recentScored, files: otherFiles, flat };
  });

  let codeContainerEl = $state<HTMLDivElement | null>(null);
  let heroPhraseContainerEl = $state<HTMLDivElement | null>(null);
  let heroPillEl = $state<HTMLDivElement | null>(null);
  let heroProjectEl = $state<HTMLDivElement | null>(null);
  let dockedAreaEl = $state<HTMLDivElement | null>(null);
  let dockedPillEl = $state<HTMLDivElement | null>(null);
  let messagesEl = $state<HTMLDivElement>();
  let composerEl = $state<HTMLDivElement | null>(null);
  let mentionPopoverEl = $state<HTMLDivElement | null>(null);
  let bottomEl = $state<HTMLDivElement>();

  $effect(() => {
    if ($engine.running || $cloudModel) {
      clearNotchByTag('no-model');
    }
  });

  let heroEnterIds = $state<Record<string, 'user' | 'assistant'>>({});
  let leavingHeroPhrase = $state<{
    chars: { ch: string; key: number }[];
    top: number;
    left: number;
    width: number;
    height: number;
  } | null>(null);
  let leavingProjectLabel = $state<{
    name: string;
    hasProject: boolean;
    top: number;
    left: number;
    width: number;
  } | null>(null);
  let leavingPhraseTimer: ReturnType<typeof setTimeout> | null = null;

  let showScrollBottom = $state(false);
  let codeCanScrollTop = $state(false);
  let codeCanScrollBottom = $state(false);
  let scrollBtnLaunching = $state(false);
  let scrollFlightDone = false;
  let scrollAnimDone = false;
  let activeSmoothScroll: SmoothScrollHandle | null = null;
  let scrollBtnTimer0: ReturnType<typeof setTimeout> | null = null;
  let scrollBtnTimer1: ReturnType<typeof setTimeout> | null = null;

  let mirrorEl = $state<HTMLElement | null>(null);
  let caretAnchorEl = $state<HTMLElement | null>(null);
  let dictationOverlay = $state<{ spawnCharSparks: (el: HTMLElement) => void } | null>(null);
  let taWrapEl = $state<HTMLDivElement | null>(null);

  function applyDictationToComposer(next: string) {
    if (!composerEl) {
      inputText = next;
      isComposerEmpty = next.trim().length === 0;
      return;
    }
    const hasMentions = composerEl.querySelector('.inline-mention') !== null;
    if (!hasMentions) {
      composerEl.textContent = next;
      syncFromComposer();
      return;
    }
    const base = dictation.baseText;
    const spoken = next.startsWith(base) ? next.slice(base.length) : next;
    let tail = composerEl.querySelector('.dictation-tail') as HTMLSpanElement | null;
    if (!tail) {
      tail = document.createElement('span');
      tail.className = 'dictation-tail';
      composerEl.appendChild(tail);
    }
    tail.textContent = spoken;
    syncFromComposer();
  }

  function finalizeDictationTail() {
    if (!composerEl) return;
    const tail = composerEl.querySelector('.dictation-tail');
    if (tail) {
      const txt = document.createTextNode(tail.textContent || '');
      tail.replaceWith(txt);
      syncFromComposer();
    }
  }

  const dictation = new DictationController({
    getInputText: () => inputText,
    setInputText: (next) => {
      applyDictationToComposer(next);
    },
    onTextUpdated: () => {
      if (!dictation.isOverlayActive) {
        finalizeDictationTail();
      }
    },
    onError: (msg) => {
      if (msg) {
        showNotchFromError(msg, 'voice', { tag: 'voice-error' });
      } else {
        clearNotchByTag('voice-error');
      }
    },
  });

  let attachments = $state<ChatAttachment[]>([]);
  let plusMenuOpen = $state<'hero' | 'docked' | null>(null);
  let popoverDirection = $state<'up' | 'down'>('up');
  let webSearchActive = $state(false);
  let drawerAttachment = $state<ChatAttachment | null>(null);
  let lazyMediaUrls = $state<Record<string, string>>({});
  const pendingMediaLoads = new Set<string>();
  let isDragging = $state(false);
  let dragDepth = 0;
  let fileInputEl = $state<HTMLInputElement | null>(null);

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
  let ctxBreakdownTimer: ReturnType<typeof setTimeout> | null = null;
  let ctxBreakdownSeq = 0;

  function estimateAttachmentTokensLocal(att: ChatAttachment): number {
    if (att.kind === 'image') return 768;
    if (att.kind === 'video') return 2048;
    if (att.kind === 'audio') return 512;
    const text = att.textContent || '';
    if (!text) return 0;
    return Math.ceil(text.length / 3.2);
  }

  $effect(() => {
    const running = $engine.running;
    const runningModel = $engine.running_model;
    const cloud = $cloudModel;
    if (!running && !cloud) {
      ctxBreakdown = {
        systemTokens: 0,
        smillsSystemTokens: 0,
        userSystemTokens: 0,
        toolsTokens: 0,
        msgMap: {},
      };
      return;
    }

    const wsEnabled = $webSearchConfig.enabled;
    const resolvedRoot = $activeProjectRoot || activePath || null;
    const curSess = $activeCodeSession;
    const curProj = findUserProject(curSess?.projectId ?? $activeCodeProjectId);
    const projName = curProj?.name ?? null;
    const projInstructions = curProj?.instructions ?? null;
    const sessTitle = curSess?.title && curSess.title !== 'New Chat' ? curSess.title : null;
    const msgs = messages;
    const sig = msgs.map(m => `${m.id}:${(m.content || '').length}:${(m.reasoning || '').length}`).join('|');

    const payloadMsgs = msgs.map(m => ({
      id: m.id,
      role: m.role,
      content: m.content || '',
      reasoning: m.reasoning || '',
    }));

    if (ctxBreakdownTimer) clearTimeout(ctxBreakdownTimer);
    const seq = ++ctxBreakdownSeq;
    const delay = isGenerating ? 450 : 260;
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
            mode: 'code',
            webSearchEnabled: wsEnabled,
            web_search_enabled: wsEnabled,
            systemPrompt: '',
            system_prompt: '',
            userSystemPrompt: null,
            user_system_prompt: null,
            enabledTools: null,
            enabled_tools: null,
            messages: payloadMsgs,
            cloudModel: cloud || null,
            cloud_model: cloud || null,
            projectRoot: resolvedRoot,
            project_root: resolvedRoot,
            projectName: projName,
            project_name: projName,
            projectInstructions: projInstructions,
            project_instructions: projInstructions,
            chatTitle: sessTitle,
            chat_title: sessTitle,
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
            toolsTokens: rep.tools_tokens,
            msgMap: nextMap,
          };
        } catch {}
      })();
    }, delay);

    void runningModel;
    void sig;
  });

  const smillsSystemTokens = $derived($cloudModel || $engine.running ? ctxBreakdown.smillsSystemTokens : 0);
  const userSystemTokens = $derived($cloudModel || $engine.running ? ctxBreakdown.userSystemTokens : 0);
  const systemTokens = $derived(smillsSystemTokens + userSystemTokens);
  const toolsTokens = $derived($cloudModel || $engine.running ? ctxBreakdown.toolsTokens : 0);

  const userTokens = $derived.by(() => {
    if (!$cloudModel && !$engine.running) return 0;
    let total = 0;
    for (const m of messages) {
      if (m.role !== 'user') continue;
      total += ctxBreakdown.msgMap[m.id]?.content ?? Math.ceil((m.content || '').length / 3.5);
      if (m.attachments && m.attachments.length > 0) {
        for (const att of m.attachments) {
          total += estimateAttachmentTokensLocal(att);
        }
      }
    }
    for (const att of attachments) {
      total += estimateAttachmentTokensLocal(att);
    }
    return total;
  });

  function estimateCodeToolCallTokens(m: any): number {
    if (!m) return 0;
    let chars = 0;
    if (Array.isArray(m.fileWrites)) {
      for (const fw of m.fileWrites) {
        chars += (fw?.path?.length || 0) + (fw?.content?.length || 0);
      }
    }
    if (Array.isArray(m.fileEdits)) {
      for (const fe of m.fileEdits) {
        chars += (fe?.path?.length || 0) + (fe?.target?.length || 0) + (fe?.replacement?.length || 0);
        if (Array.isArray(fe?.edits)) {
          for (const ed of fe.edits) {
            chars += (ed?.target?.length || 0) + (ed?.replacement?.length || 0);
          }
        }
      }
    }
    if (Array.isArray(m.terminal)) {
      for (const t of m.terminal) {
        chars += t?.command?.length || 0;
      }
    }
    if (Array.isArray(m.searches)) {
      for (const s of m.searches) {
        chars += s?.query?.length || 0;
      }
    }
    if (Array.isArray(m.fetches)) {
      for (const f of m.fetches) {
        chars += f?.url?.length || 0;
      }
    }
    if (Array.isArray(m.toolCalls)) {
      for (const tc of m.toolCalls) {
        chars += (tc?.name?.length || 0) + (tc?.arguments?.length || 0);
      }
    }
    return Math.ceil(chars / 4);
  }

  const modelTokenSplit = $derived.by(() => {
    if (!$cloudModel && !$engine.running) return { answer: 0, thinking: 0 };
    let answer = 0;
    let thinking = 0;
    for (const m of messages) {
      if (m.role !== 'assistant') continue;
      const entry = ctxBreakdown.msgMap[m.id];
      let msgAns = entry?.content ?? Math.ceil((m.content || '').length / 3.5);
      const msgRsn = entry?.reasoning ?? Math.ceil((m.reasoning || '').length / 3.5);
      if (m.steps && m.steps.length > 0) {
        let stepChars = 0;
        for (const st of m.steps) {
          stepChars += (st.title?.length || 0) + (st.detail?.length || 0);
        }
        msgAns += Math.ceil(stepChars / 4);
      }
      msgAns += estimateCodeToolCallTokens(m);
      answer += msgAns;
      thinking += msgRsn;
    }
    return { answer, thinking };
  });

  let liveRoundPromptTokens = $state(0);
  let liveRoundCachedTokens = $state(0);
  let liveToolOutputTokens = $state(0);
  let liveToolCallTokens = $state(0);

  $effect(() => {
    void $activeCodeSession?.id;
    if (messages.length === 0) {
      liveRoundPromptTokens = 0;
      liveRoundCachedTokens = 0;
      liveToolOutputTokens = 0;
      liveToolCallTokens = 0;
    }
  });

  $effect(() => {
    setCodeGenerating(isGenerating);
  });

  const rawAnswerTokens = $derived(Math.max(modelTokenSplit.answer, liveToolCallTokens));
  const thinkingTokens = $derived(modelTokenSplit.thinking);
  const latestAssistantWithStats = $derived.by(() => {
    for (let i = messages.length - 1; i >= 0; i--) {
      const m = messages[i];
      if (m.role === 'assistant' && m.stats && m.stats.prompt_tokens > 0) return m;
    }
    return null;
  });
  const lastPromptTokens = $derived(latestAssistantWithStats?.stats?.prompt_tokens ?? 0);
  const lastCachedTokens = $derived(latestAssistantWithStats?.stats?.cached_tokens ?? 0);
  const toolOutputTokens = $derived(
    liveToolOutputTokens > 0
      ? liveToolOutputTokens
      : ((latestAssistantWithStats?.stats as any)?.last_round_tool_output_tokens ?? 0),
  );
  const lastRoundPromptTokens = $derived(
    liveRoundPromptTokens > 0
      ? liveRoundPromptTokens
      : ((latestAssistantWithStats?.stats as any)?.last_round_prompt_tokens ?? lastPromptTokens),
  );
  const rawLastRoundCachedTokens = $derived(
    liveRoundPromptTokens > 0
      ? liveRoundCachedTokens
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
    if ($cloudModel) {
      void groqStore.ensureInitialized();
      void geminiStore.ensureInitialized();
      void openrouterStore.ensureInitialized();
    }
    void loadWebSearchConfig();
  });

  const contextMax = $derived.by(() => {
    if ($cloudModel) {
      const id = $cloudModel;
      if (id.startsWith('groq:')) {
        const found = groqStore.models.find(m => m.id === id);
        if (found?.context_window) return found.context_window;
        return 131072;
      }
      if (id.startsWith('gemini:')) {
        const found = geminiStore.models.find(m => m.id === id);
        if (found?.context_window) return found.context_window;
        return 1048576;
      }
      const found = openrouterStore.models.find(m => m.id === id);
      if (found?.context_length) return found.context_length;
      return 128000;
    }
    return $loadedCtx || 8192;
  });

  const contextPct = $derived(Math.min(100, Math.round((contextUsed / Math.max(1, contextMax)) * 100)));
  const contextLabel = $derived(
    contextMax >= 1000000
      ? `${(contextUsed / 1000).toFixed(1)}K / ${(contextMax / 1000000).toFixed(1)}M`
      : `${(contextUsed / 1000).toFixed(1)}K / ${Math.round(contextMax / 1000)}K`
  );

  const canSend = $derived(
    inputText.trim().length > 0 || attachments.length > 0 || composerMentions.length > 0 || composerQuotes.length > 0
  );
  const isSendActive = $derived(canSend || isGenerating);

  let arrowReturning = $state(false);
  let arrowReturnTimer: ReturnType<typeof setTimeout> | null = null;
  let prevGenerating = false;

  $effect(() => {
    const gen = isGenerating;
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
    if (isGenerating) {
      stopGeneration();
    } else if (canSend) {
      if (dictation.isDictating) dictation.abortAndFlush();
      send();
    }
  }

  let timers: ReturnType<typeof setTimeout>[] = [];
  let activeListeners: Array<() => void> = [];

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
      codeCanScrollTop = false;
      codeCanScrollBottom = false;
      stickToBottom = true;
      return;
    }
    if (scrollBtnLaunching) return;
    const dist = messagesEl.scrollHeight - messagesEl.scrollTop - messagesEl.clientHeight;
    codeCanScrollTop = messagesEl.scrollTop > 4;
    codeCanScrollBottom = dist > 4;
    stickToBottom = dist < 96;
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
    stickToBottom = true;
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

  async function scrollToBottom(smooth = true, force = false) {
    if (!force && !stickToBottom) return;
    await tick();
    if (messagesEl) {
      messagesEl.scrollTo({
        top: messagesEl.scrollHeight,
        behavior: smooth ? 'smooth' : 'auto',
      });
      updateScrollBottomState();
    }
  }

  function toggleSteps(msgId: string) {
    openSteps[msgId] = !openSteps[msgId];
  }

  function toggleStepDetail(stepId: string) {
    expandedStepIds[stepId] = !expandedStepIds[stepId];
  }

  $effect(() => {
    if ($workspaceRefreshTick > 0) void loadWorkspacePaths();
  });

  function isStepExpandable(step: CodeStep): boolean {
    if (step.kind === 'skill') return false;
    if (step.kind === 'flock') {
      return step.flockAction === 'add' || step.flockAction === 'plan' || step.flockAction === 'read_board' || step.flockAction === 'post_message';
    }
    if (step.status !== 'running') return true;
    return step.kind === 'command' || step.kind === 'terminal_group' || step.kind === 'reasoning';
  }

  function toggleGroup(groupId: string) {
    expandedGroupIds[groupId] = !expandedGroupIds[groupId];
  }

  function loadProjects() {
    try {
      projects = JSON.parse(localStorage.getItem(PROJECTS_KEY) ?? '[]') as Project[];
      activePath = localStorage.getItem(ACTIVE_KEY);
      if (activePath && !projects.some(p => p.path === activePath)) activePath = null;
      activeProjectRoot.set(activePath);
    } catch {
      projects = [];
      activePath = null;
      activeProjectRoot.set(null);
    }
  }

  function persistProjects() {
    try {
      localStorage.setItem(PROJECTS_KEY, JSON.stringify(projects));
      if (activePath) localStorage.setItem(ACTIVE_KEY, activePath);
      else localStorage.removeItem(ACTIVE_KEY);
      activeProjectRoot.set(activePath);
    } catch {}
  }

  const PICKER_W = 200;

  function openPicker(e: MouseEvent) {
    e.stopPropagation();
    if (pickerOpen) {
      pickerOpen = false;
      return;
    }
    const rect = (e.currentTarget as HTMLElement).getBoundingClientRect();
    const y = rect.bottom + 8;
    pickerPos = {
      x: Math.max(12, Math.min(rect.left - 4, window.innerWidth - PICKER_W - 12)),
      y,
      up: false,
    };
    pickerOpen = true;
    pickError = '';
  }

  function closePicker() {
    pickerOpen = false;
  }

  function resetSubagentsSession() {
    clearSubagentsStore();
    void import('@tauri-apps/api/core')
      .then(({ invoke }) => invoke('clear_subagents'))
      .catch(() => {});
  }

  function selectProject(p: Project) {
    activePath = p.path;
    persistProjects();
    clearSessionFiles();
    resetSubagentsSession();
    mentionOpen = false;
    void loadWorkspacePaths();
    closePicker();
  }

  function selectNoProject() {
    activePath = null;
    persistProjects();
    clearSessionFiles();
    resetSubagentsSession();
    mentionOpen = false;
    void loadWorkspacePaths();
    closePicker();
  }

  async function openFolder() {
    if (picking) return;
    pickError = '';
    picking = true;
    try {
      const { invoke } = await import('@tauri-apps/api/core');
      const selected = await invoke<string | null>('pick_workspace_folder');
      if (selected && typeof selected === 'string') {
        const path = selected.replace(/[\\/]+$/, '');
        const name = path.split(/[\\/]/).pop() || path;
        if (!projects.some(p => p.path === path)) {
          projects = [...projects, { name, path }];
        }
        activePath = path;
        persistProjects();
        clearSessionFiles();
        resetSubagentsSession();
        mentionOpen = false;
        void loadWorkspacePaths();
        closePicker();
      }
    } catch (e) {
      pickError = String(e).replace(/^Error:\s*/, '') || 'Could not open folder.';
    } finally {
      picking = false;
    }
  }

  function removeProject(path: string, e: MouseEvent) {
    e.stopPropagation();
    const wasActive = activePath === path;
    projects = projects.filter(p => p.path !== path);
    if (wasActive) {
      activePath = projects[0]?.path ?? null;
      clearSessionFiles();
      mentionOpen = false;
    }
    persistProjects();
    if (wasActive) {
      void loadWorkspacePaths();
    }
  }

  let previewImage = $state<{ url: string; name: string; kind: 'image' | 'video' } | null>(null);
  let zoomLevel = $state(1);

  const IMAGE_EXTS = ['png', 'jpg', 'jpeg', 'webp', 'gif', 'bmp'];
  const VIDEO_EXTS = ['mp4', 'webm', 'mov', 'mkv', 'avi', 'm4v'];
  const AUDIO_EXTS = ['mp3', 'wav', 'ogg', 'm4a', 'flac', 'aac', 'opus'];
  const ALL_ACCEPT_EXTS = '.png,.jpg,.jpeg,.webp,.gif,.bmp,.mp4,.webm,.mov,.mkv,.avi,.m4v,.mp3,.wav,.ogg,.m4a,.flac,.aac,.opus,.pdf,.txt,.md,.csv,.tsv,.json,.jsonl,.xml,.yaml,.yml,.toml,.ini,.env,.log,.sql,.py,.js,.jsx,.ts,.tsx,.svelte,.vue,.html,.css,.scss,.rs,.go,.java,.kt,.c,.cpp,.h,.hpp,.cs,.php,.rb,.sh,.bat,.ps1';
  const MAX_ATTACHMENTS = 10;

  function extOf(name: string): string {
    const i = name.lastIndexOf('.');
    return i === -1 ? '' : name.slice(i + 1).toLowerCase();
  }

  function fmtBytes(n: number): string {
    if (n >= 1024 * 1024) return `${(n / (1024 * 1024)).toFixed(1)} MB`;
    if (n >= 1024) return `${(n / 1024).toFixed(1)} KB`;
    return `${n} B`;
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
        showNotchFromError(String(e), 'attach', { tag: 'code-notice' });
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

  function openImagePreview(url: string, name: string) {
    zoomLevel = 1;
    previewImage = { url, name, kind: 'image' };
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

  function removeAttachment(idOrName: string) {
    attachments = attachments.filter(a => a.id !== idOrName && a.name !== idOrName);
  }

  function togglePlusMenu(which: 'hero' | 'docked', e: MouseEvent) {
    e.stopPropagation();
    if (plusMenuOpen === which) {
      plusMenuOpen = null;
      return;
    }
    const btn = e.currentTarget as HTMLElement;
    const rect = btn.getBoundingClientRect();
    const spaceBelow = window.innerHeight - rect.bottom;
    popoverDirection = spaceBelow > 190 ? 'down' : 'up';
    plusMenuOpen = which;
  }

  function spinPlus(e: MouseEvent, enter: boolean) {
    const btn = e.currentTarget as HTMLElement | null;
    const rotor = btn?.querySelector('.plus-rotor') as HTMLElement | null;
    if (!rotor) return;
    rotor.style.transform = enter ? 'rotate(90deg)' : 'rotate(0deg)';
  }

  async function pickAttachments() {
    if (attachments.length >= MAX_ATTACHMENTS) {
      showNotchNotice(
        'Too many attachments',
        `You can attach up to ${MAX_ATTACHMENTS} files per message.`,
        { kind: 'error', tag: 'code-notice' }
      );
      return;
    }
    try {
      const picked = await invoke<ChatAttachment[]>('pick_chat_attachments', {
        maxRemaining: MAX_ATTACHMENTS - attachments.length,
      });
      if (picked && picked.length > 0) {
        attachments = [...attachments, ...picked].slice(0, MAX_ATTACHMENTS);
      }
    } catch {
      fileInputEl?.click();
    }
  }

  function handleUploadFiles() {
    plusMenuOpen = null;
    void pickAttachments();
  }

  function handleToggleWebSearch() {
    plusMenuOpen = null;
    if (!$webSearchConfig.enabled) {
      showNotchNotice('Web search is off', 'Enable Web search in Settings -> General.', {
        kind: 'info',
        tag: 'code-notice',
      });
      return;
    }
    webSearchActive = !webSearchActive;
  }

  function fileToBase64(file: File): Promise<string> {
    return new Promise((resolve, reject) => {
      const reader = new FileReader();
      reader.onload = () => resolve(String(reader.result || ''));
      reader.onerror = () => reject(new Error('Failed to read file'));
      reader.readAsDataURL(file);
    });
  }

  async function attachFilesFromBrowser(files: File[]) {
    if (files.length === 0) return;
    if (attachments.length >= MAX_ATTACHMENTS) {
      showNotchNotice(
        'Too many attachments',
        `You can attach up to ${MAX_ATTACHMENTS} files per message.`,
        { kind: 'error', tag: 'code-notice' }
      );
      return;
    }
    const added: ChatAttachment[] = [];
    for (const file of files) {
      if (attachments.length + added.length >= MAX_ATTACHMENTS) break;
      try {
        const b64 = await fileToBase64(file);
        const rawB64 = b64.includes(',') ? b64.split(',')[1] : b64;
        const saved = await invoke<ChatAttachment>('save_chat_attachment', {
          name: file.name || `file_${Date.now()}`,
          mime: file.type || null,
          base64Data: rawB64,
        });
        added.push(saved);
      } catch (err) {
        showNotchFromError(String(err), 'attach', { tag: 'code-notice' });
      }
    }
    if (added.length > 0) {
      attachments = [...attachments, ...added].slice(0, MAX_ATTACHMENTS);
    }
  }

  async function handleFileInputChange(e: Event) {
    const input = e.currentTarget as HTMLInputElement;
    const files = Array.from(input.files || []);
    input.value = '';
    await attachFilesFromBrowser(files);
  }

  function handleDragEnter(e: DragEvent) {
    if (!e.dataTransfer?.types?.includes('Files')) return;
    e.preventDefault();
    dragDepth += 1;
    isDragging = true;
  }

  function handleDragOver(e: DragEvent) {
    if (!e.dataTransfer?.types?.includes('Files')) return;
    e.preventDefault();
    if (e.dataTransfer) e.dataTransfer.dropEffect = 'copy';
  }

  function handleDragLeave(e: DragEvent) {
    if (!e.dataTransfer?.types?.includes('Files')) return;
    e.preventDefault();
    dragDepth = Math.max(0, dragDepth - 1);
    if (dragDepth === 0) isDragging = false;
  }

  async function handleDrop(e: DragEvent) {
    e.preventDefault();
    dragDepth = 0;
    isDragging = false;
    const files = Array.from(e.dataTransfer?.files || []);
    if (files.length === 0) return;
    await attachFilesFromBrowser(files);
  }

  async function prepareAttachmentsForSend(query: string, list: ChatAttachment[]): Promise<ChatAttachment[]> {
    if (list.length === 0) return [];
    const maxCharsPerDoc = Math.max(8000, Math.floor(contextMax * 0.45 * 3.2));
    const result: ChatAttachment[] = [];
    for (const att of list) {
      if (att.kind === 'text' && att.textContent && att.textContent.length > maxCharsPerDoc) {
        try {
          const chunks = await invoke<Array<{ index: number; startLine: number; endLine: number; text: string }>>(
            'chunk_document',
            { text: att.textContent, query, maxChars: maxCharsPerDoc }
          );
          if (chunks && chunks.length > 0) {
            const excerpt = chunks.map(c => `[Lines ${c.startLine}-${c.endLine}]\n${c.text}`).join('\n\n');
            result.push({ ...att, textContent: excerpt, chunks });
            continue;
          }
        } catch {}
      }
      result.push(att);
    }
    return result;
  }

  async function handlePaste(e: ClipboardEvent) {
    const clipboardData = e.clipboardData;
    if (!clipboardData) return;

    const items = Array.from(clipboardData.items || []);
    const files = Array.from(clipboardData.files || []);
    const pastedFiles: File[] = [];

    for (const item of items) {
      if (item.kind === 'file') {
        const f = item.getAsFile();
        if (f) {
          if (f.type.startsWith('image/') && (!f.name || f.name === 'image.png')) {
            const ext = extOf(f.name) || 'png';
            const renamed = new File([f], `image_${Date.now().toString().slice(-4)}.${ext}`, { type: f.type });
            pastedFiles.push(renamed);
          } else {
            pastedFiles.push(f);
          }
        }
      }
    }
    if (pastedFiles.length === 0 && files.length > 0) {
      pastedFiles.push(...files);
    }

    if (pastedFiles.length > 0) {
      e.preventDefault();
      await attachFilesFromBrowser(pastedFiles);
      return;
    }

    e.preventDefault();
    const plain = clipboardData.getData('text/plain');
    if (plain) {
      insertTextAtSelection(plain.replace(/\r\n/g, '\n'));
      syncFromComposer();
      void detectMentionAtCaret();
    }
  }

  async function loadWorkspacePaths() {
    try {
      const { invoke } = await import('@tauri-apps/api/core');
      const list = await invoke<WorkspacePathEntry[]>('list_workspace_tree', {
        projectRoot: activePath,
      });
      if (Array.isArray(list)) {
        workspacePaths = list.map(w => ({ ...w, path: w.path.replace(/\\/g, '/') }));
      }
    } catch {
      workspacePaths = [];
    }
  }

  function openFileFromChip(path: string, line?: number) {
    const norm = path.replace(/\\/g, '/');
    const hasDiff = Boolean($sessionFiles[norm]?.diffInfo);
    openFileTab(norm, { line, mode: hasDiff && !line ? 'diff' : 'code' });
  }

  interface TurnChangedFile {
    path: string;
    fileName: string;
    linesAdded: number;
    linesRemoved: number;
    isNew: boolean;
  }

  function getTurnChangedFiles(msg: CodeMessage): { files: TurnChangedFile[]; totalAdded: number; totalRemoved: number } {
    const map = new Map<string, TurnChangedFile>();
    const seenStepIds = new Set<string>();

    const collectEditStep = (s: CodeStep) => {
      const p = (s.detail || s.fileName || '').replace(/\\/g, '/');
      if (!p) return;
      const added = s.linesAdded ?? s.linesDelta ?? 0;
      const removed = s.linesRemoved ?? 0;
      const prev = map.get(p);
      if (prev) {
        prev.linesAdded += added;
        prev.linesRemoved += removed;
      } else {
        map.set(p, {
          path: p,
          fileName: s.fileName || p.split('/').pop() || p,
          linesAdded: added,
          linesRemoved: removed,
          isNew: s.kind === 'write' && removed === 0,
        });
      }
    };

    for (const s of msg.steps || []) {
      if ((s.kind === 'write' || s.kind === 'edit') && s.status === 'done') {
        collectEditStep(s);
      } else if (s.kind === 'subagent' && s.subagentId) {
        const subRec = $subagentsStore[s.subagentId];
        if (subRec) {
          for (const subMsg of subRec.messages) {
            if (subMsg.role !== 'assistant') continue;
            for (const subStep of subMsg.steps || []) {
              if (
                (subStep.kind === 'write' || subStep.kind === 'edit') &&
                subStep.status === 'done' &&
                !seenStepIds.has(subStep.id)
              ) {
                seenStepIds.add(subStep.id);
                collectEditStep(subStep);
              }
            }
          }
        }
      }
    }
    const hasFlockStep = (msg.steps || []).some(s => s.detail === 'open_flock');
    if (hasFlockStep && $flockStore) {
      for (const m of $flockStore.members) {
        const subRec = $subagentsStore[m.subagent_id];
        if (!subRec) continue;
        for (const subMsg of subRec.messages) {
          if (subMsg.role !== 'assistant') continue;
          for (const subStep of subMsg.steps || []) {
            if (
              (subStep.kind === 'write' || subStep.kind === 'edit') &&
              subStep.status === 'done' &&
              !seenStepIds.has(subStep.id)
            ) {
              seenStepIds.add(subStep.id);
              collectEditStep(subStep);
            }
          }
        }
      }
    }
    const files = Array.from(map.values());
    const totalAdded = files.reduce((acc, f) => acc + f.linesAdded, 0);
    const totalRemoved = files.reduce((acc, f) => acc + f.linesRemoved, 0);
    return { files, totalAdded, totalRemoved };
  }

  function toggleReviewFiles(msgId: string) {
    expandedReviewIds[msgId] = !expandedReviewIds[msgId];
  }

  function getInlineMentionIconHtml(fileName: string): string {
    const ext = (fileName.split('.').pop() || '').toLowerCase();
    if (ext === 'svelte') {
      return '<svg width="13" height="13" viewBox="0 0 24 24" fill="none"><path d="M19.5 6.4c-1.4-2-4.2-2.6-6.3-1.3L7.5 8.7c-1.4.9-2.2 2.5-1.9 4.2.2.8.6 1.6 1.2 2.2-.4.7-.5 1.5-.3 2.3.4 1.7 1.8 3 3.5 3.3 1 .2 2 0 2.9-.5l5.7-3.6c1.4-.9 2.2-2.5 1.9-4.2-.2-.8-.6-1.6-1.2-2.2.4-.7.5-1.5.3-2.3l-.1-.5Z" fill="#FF3E00"/><path d="M10.7 17.6c-1.2.8-2.8.4-3.6-.8-.3-.5-.4-1.1-.3-1.7l.2-.7.6.4c.7.5 1.5.9 2.3 1.1l.2.1v.2c0 .6.2 1.1.6 1.4Zm4.9-8.8c1.2-.8 2.8-.4 3.6.8.3.5.4 1.1.3 1.7l-.2.7-.6-.4c-.7-.5-1.5-.9-2.3-1.1l-.2-.1v-.2c0-.6-.2-1.1-.6-1.4Z" fill="#ffffff"/></svg>';
    }
    if (ext === 'ts' || ext === 'tsx' || ext === 'mts') {
      return '<svg width="13" height="13" viewBox="0 0 24 24"><rect x="2" y="2" width="20" height="20" rx="4" fill="#3178C6"/><text x="12" y="16" text-anchor="middle" font-size="10.5" font-weight="800" fill="#fff" font-family="sans-serif">TS</text></svg>';
    }
    if (ext === 'rs') {
      return '<svg width="13" height="13" viewBox="0 0 24 24"><rect x="2" y="2" width="20" height="20" rx="4" fill="#F74C00" fill-opacity="0.24" stroke="#F74C00" stroke-width="1.8"/><text x="12" y="15.5" text-anchor="middle" font-size="10" font-weight="800" fill="#F74C00" font-family="sans-serif">Rs</text></svg>';
    }
    if (ext === 'js' || ext === 'mjs' || ext === 'cjs' || ext === 'jsx') {
      return '<svg width="13" height="13" viewBox="0 0 24 24"><rect x="2" y="2" width="20" height="20" rx="4" fill="#F7DF1E"/><text x="12" y="16" text-anchor="middle" font-size="10.5" font-weight="800" fill="#111" font-family="sans-serif">JS</text></svg>';
    }
    if (ext === 'py') {
      return '<svg width="13" height="13" viewBox="0 0 24 24"><rect x="2" y="2" width="20" height="20" rx="4" fill="#38BDF8" fill-opacity="0.24" stroke="#38BDF8" stroke-width="1.8"/><text x="12" y="15.5" text-anchor="middle" font-size="10" font-weight="800" fill="#38BDF8" font-family="sans-serif">Py</text></svg>';
    }
    if (ext === 'html' || ext === 'htm' || ext === 'svg') {
      return '<svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="#F97316" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"><polyline points="8 7 3 12 8 17"/><polyline points="16 7 21 12 16 17"/><line x1="14" y1="5" x2="10" y2="19"/></svg>';
    }
    if (ext === 'css' || ext === 'scss') {
      return '<svg width="13" height="13" viewBox="0 0 24 24"><rect x="2" y="2" width="20" height="20" rx="4" fill="#2563EB"/><text x="12" y="16" text-anchor="middle" font-size="11" font-weight="800" fill="#fff" font-family="sans-serif">#</text></svg>';
    }
    if (ext === 'json' || ext === 'toml' || ext === 'yaml' || ext === 'yml') {
      return '<svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="#FBBF24" stroke-width="2.1"><path d="M8 4c-2 0-2 2-2 4v2c0 1-1 2-2 2 1 0 2 1 2 2v2c0 2 0 4 2 4M16 4c2 0 2 2 2 4v2c0 1 1 2 2 2-1 0-2 1-2 2v2c0 2 0 4-2 4"/></svg>';
    }
    return '<svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="#7cb3ff" stroke-width="2"><path d="M14 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8z"/><path d="M14 2v6h6"/></svg>';
  }

  function highlightMatchSegments(name: string, query: string): Array<{ text: string; hit: boolean }> {
    const q = query.trim().toLowerCase();
    if (!q) return [{ text: name, hit: false }];
    const lower = name.toLowerCase();
    const hitFlags = new Array<boolean>(name.length).fill(false);

    const exactIdx = lower.indexOf(q);
    if (exactIdx >= 0) {
      for (let i = exactIdx; i < exactIdx + q.length; i++) {
        hitFlags[i] = true;
      }
    } else {
      let qi = 0;
      for (let i = 0; i < lower.length && qi < q.length; i++) {
        if (lower[i] === q[qi]) {
          hitFlags[i] = true;
          qi++;
        }
      }
    }

    const segs: Array<{ text: string; hit: boolean }> = [];
    for (let i = 0; i < name.length; i++) {
      const hit = hitFlags[i];
      if (segs.length > 0 && segs[segs.length - 1].hit === hit) {
        segs[segs.length - 1].text += name[i];
      } else {
        segs.push({ text: name[i], hit });
      }
    }
    return segs;
  }

  function serializeComposer(): {
    segments: UserMessageSegment[];
    mentions: Array<{ path: string; name: string }>;
    quotes: Array<{ id: string; text: string }>;
    slashCommands: Array<{ id: string; name: string }>;
    plainText: string;
  } {
    if (!composerEl) return { segments: [], mentions: [], quotes: [], slashCommands: [], plainText: '' };

    const rawSegments: UserMessageSegment[] = [];
    const pushText = (t: string) => {
      const clean = t.replace(/\u200B/g, '').replace(/\u00A0/g, ' ');
      if (!clean) return;
      const last = rawSegments[rawSegments.length - 1];
      if (last && last.type === 'text') {
        last.text += clean;
      } else {
        rawSegments.push({ type: 'text', text: clean });
      }
    };

    const walk = (node: Node) => {
      if (node.nodeType === Node.TEXT_NODE) {
        pushText(node.textContent || '');
        return;
      }
      if (node.nodeType !== Node.ELEMENT_NODE) return;
      const el = node as HTMLElement;
      if (el.classList.contains('inline-quote')) {
        const id = el.dataset.quoteId || '';
        const text = el.dataset.quoteText || '';
        if (id && text) {
          rawSegments.push({ type: 'quote', id, text });
        }
        return;
      }
      if (el.classList.contains('inline-slash')) {
        const id = (el.dataset.slashId || 'subagent') as 'subagent' | 'flock' | 'ask';
        const name = el.dataset.slashName || id;
        rawSegments.push({ type: 'slash', id, name });
        return;
      }
      if (el.classList.contains('inline-mention')) {
        const path = el.dataset.path || '';
        const name = el.dataset.name || path.split('/').pop() || path;
        if (path) {
          rawSegments.push({ type: 'mention', path, name });
        }
        return;
      }
      if (el.tagName === 'BR') {
        pushText('\n');
        return;
      }
      const isBlock = el.tagName === 'DIV' || el.tagName === 'P';
      if (isBlock && rawSegments.length > 0) {
        const last = rawSegments[rawSegments.length - 1];
        if (!(last.type === 'text' && last.text.endsWith('\n'))) {
          pushText('\n');
        }
      }
      for (const child of Array.from(el.childNodes)) {
        walk(child);
      }
    };

    for (const child of Array.from(composerEl.childNodes)) {
      walk(child);
    }

    const mentionMap = new Map<string, { path: string; name: string }>();
    for (const seg of rawSegments) {
      if (seg.type === 'mention' && !mentionMap.has(seg.path)) {
        mentionMap.set(seg.path, { path: seg.path, name: seg.name });
      }
    }

    const quoteMap = new Map<string, { id: string; text: string }>();
    for (const seg of rawSegments) {
      if (seg.type === 'quote' && !quoteMap.has(seg.id)) {
        quoteMap.set(seg.id, { id: seg.id, text: seg.text });
      }
    }

    const slashMap = new Map<string, { id: string; name: string }>();
    for (const seg of rawSegments) {
      if (seg.type === 'slash' && !slashMap.has(seg.id)) {
        slashMap.set(seg.id, { id: seg.id, name: seg.name });
      }
    }

    const plainText = rawSegments
      .map(s => (s.type === 'mention' ? `@${s.name}` : s.type === 'slash' ? `/${s.name}` : s.type === 'quote' ? '' : s.text))
      .join('');

    return {
      segments: rawSegments,
      mentions: Array.from(mentionMap.values()),
      quotes: Array.from(quoteMap.values()),
      slashCommands: Array.from(slashMap.values()),
      plainText,
    };
  }

  function syncFromComposer() {
    if (!composerEl) {
      inputText = '';
      composerMentions = [];
      composerQuotes = [];
      isComposerEmpty = true;
      return;
    }
    const { mentions, quotes, plainText } = serializeComposer();
    const emptyText = plainText.replace(/\r?\n/g, '') === '';
    if (mentions.length === 0 && quotes.length === 0 && emptyText) {
      if (composerEl.innerHTML !== '') {
        composerEl.innerHTML = '';
      }
      inputText = '';
      composerMentions = [];
      composerQuotes = [];
      isComposerEmpty = true;
      return;
    }
    inputText = plainText;
    composerMentions = mentions;
    composerQuotes = quotes;
    isComposerEmpty = false;
  }

  function clearComposer() {
    clearSelectedChip();
    hideFileTooltip();
    if (composerEl) {
      composerEl.innerHTML = '';
    }
    inputText = '';
    composerMentions = [];
    composerQuotes = [];
    isComposerEmpty = true;
    mentionOpen = false;
    mentionQuery = '';
    activeMentionRange = null;
  }

  function insertTextAtSelection(text: string) {
    if (!composerEl) return;
    composerEl.focus();
    const sel = window.getSelection();
    if (!sel || sel.rangeCount === 0 || !composerEl.contains(sel.anchorNode)) {
      composerEl.appendChild(document.createTextNode(text));
      return;
    }
    const range = sel.getRangeAt(0);
    range.deleteContents();
    const node = document.createTextNode(text);
    range.insertNode(node);
    range.setStart(node, node.data.length);
    range.collapse(true);
    sel.removeAllRanges();
    sel.addRange(range);
  }

  interface SelectionAskState {
    text: string;
    msgId?: string;
    top: number;
    left: number;
    beamTop: number;
    beamLeft: number;
    beamWidth: number;
    beamHeight: number;
  }

  interface QuoteBeamState {
    id: string;
    top: number;
    left: number;
    width: number;
    height: number;
  }

  let selectionAsk = $state<SelectionAskState | null>(null);
  let quoteBeams = $state<QuoteBeamState[]>([]);
  let quoteAnchors = new Map<string, { top: number; left: number; width: number; height: number; msgId?: string }>();

  function spawnQuoteBeam(rect: { top: number; left: number; width: number; height: number }) {
    const id = 'beam_' + Date.now() + '_' + Math.random().toString(36).slice(2, 6);
    quoteBeams = [...quoteBeams, { id, ...rect }];
    setTimeout(() => {
      quoteBeams = quoteBeams.filter(b => b.id !== id);
    }, 1150);
  }

  function replayQuoteBeam(quoteId: string) {
    const anchor = quoteAnchors.get(quoteId);
    if (!anchor || !messagesEl) return;
    messagesEl.scrollTo({
      top: Math.max(0, anchor.top - messagesEl.clientHeight * 0.32),
      behavior: 'smooth',
    });
    setTimeout(() => spawnQuoteBeam(anchor), 180);
  }

  function updateSelectionAsk() {
    if (!messagesEl || !codeContainerEl || !convInnerEl) { selectionAsk = null; return; }
    const sel = window.getSelection();
    if (!sel || sel.isCollapsed || sel.rangeCount === 0) {
      selectionAsk = null;
      return;
    }
    const text = sel.toString().trim();
    if (text.length < 3) {
      selectionAsk = null;
      return;
    }
    const range = sel.getRangeAt(0);
    const common = range.commonAncestorContainer;
    const el = (common.nodeType === Node.ELEMENT_NODE ? common : common.parentElement) as HTMLElement | null;
    if (!el || !messagesEl.contains(el) || el.closest('.composer-editor')) {
      selectionAsk = null;
      return;
    }
    const rects = Array.from(range.getClientRects()).filter(r => r.width >= 2 && r.height >= 2);
    const targetRect = rects[rects.length - 1] ?? range.getBoundingClientRect();
    if (targetRect.width < 4 && targetRect.height < 4) {
      selectionAsk = null;
      return;
    }
    const msgRow = el.closest('[data-msg-id]') as HTMLElement | null;
    const hostRect = codeContainerEl.getBoundingClientRect();
    const innerRect = convInnerEl.getBoundingClientRect();
    const rawX = targetRect.left - hostRect.left + targetRect.width / 2;
    const edgePad = Math.min(92, Math.max(52, hostRect.width / 2 - 8));
    const x = Math.max(edgePad, Math.min(rawX, hostRect.width - edgePad));
    const y = targetRect.bottom - hostRect.top + 4;
    selectionAsk = {
      text,
      msgId: msgRow?.dataset.msgId,
      top: y,
      left: x,
      beamTop: targetRect.top - innerRect.top,
      beamLeft: targetRect.left - innerRect.left,
      beamWidth: Math.max(24, targetRect.width),
      beamHeight: Math.max(18, targetRect.height),
    };
  }

  function buildInlineQuoteSpan(id: string, text: string): HTMLSpanElement {
    const span = document.createElement('span');
    span.className = 'inline-mention inline-quote';
    span.contentEditable = 'false';
    span.dataset.quoteId = id;
    span.dataset.quoteText = text;
    span.tabIndex = -1;

    const icon = document.createElement('span');
    icon.className = 'inline-quote-icon';
    icon.textContent = '❝';

    const label = document.createElement('span');
    label.className = 'inline-mention-name';
    const oneLine = text.replace(/\s+/g, ' ').trim();
    label.textContent = oneLine.length > 34 ? oneLine.slice(0, 34) + '…' : oneLine;

    span.appendChild(icon);
    span.appendChild(label);
    return span;
  }

  function triggerAskFromSelection() {
    if (!selectionAsk) return;
    const { text, msgId, beamTop, beamLeft, beamWidth, beamHeight } = selectionAsk;
    const quoteId = 'q_' + Date.now() + '_' + Math.random().toString(36).slice(2, 6);
    const anchor = { top: beamTop, left: beamLeft, width: beamWidth, height: beamHeight, msgId };
    quoteAnchors.set(quoteId, anchor);

    if (composerEl) {
      composerEl.focus();
      const chip = buildInlineQuoteSpan(quoteId, text);
      const space = document.createTextNode('\u00A0');
      const sel = window.getSelection();
      if (sel && sel.rangeCount > 0 && composerEl.contains(sel.anchorNode)) {
        const range = sel.getRangeAt(0);
        range.collapse(false);
        range.insertNode(space);
        range.insertNode(chip);
        range.setStartAfter(space);
        range.collapse(true);
        sel.removeAllRanges();
        sel.addRange(range);
      } else {
        composerEl.appendChild(chip);
        composerEl.appendChild(space);
        const range = document.createRange();
        range.setStartAfter(space);
        range.collapse(true);
        sel?.removeAllRanges();
        sel?.addRange(range);
      }
      syncFromComposer();
    }
    selectionAsk = null;
  }

  function triggerSideQuestionFromSelection() {
    if (!selectionAsk) return;
    const { text, msgId } = selectionAsk;
    const srcMsg = msgId ? messages.find(m => m.id === msgId) : undefined;
    const sourceContext = srcMsg?.content?.trim() || undefined;
    const oneLine = text.replace(/\s+/g, ' ').trim();
    const tabTitle = oneLine ? (oneLine.length > 26 ? oneLine.slice(0, 26) + '…' : oneLine) : 'Side Question';
    const sqId = createSideQuestion(text, sourceContext);
    openSideQuestionTab(sqId, tabTitle);
    selectionAsk = null;
    try {
      window.getSelection()?.removeAllRanges();
    } catch {}
  }

  function buildInlineMentionSpan(path: string, name: string): HTMLSpanElement {
    const span = document.createElement('span');
    span.className = 'inline-mention';
    span.contentEditable = 'false';
    span.dataset.path = path;
    span.dataset.name = name;

    const iconWrap = document.createElement('span');
    iconWrap.className = 'im-icon';
    iconWrap.innerHTML = getInlineMentionIconHtml(name);

    const label = document.createElement('span');
    label.className = 'im-name';
    label.textContent = name;

    span.appendChild(iconWrap);
    span.appendChild(label);
    return span;
  }

  function filterWorkspacePathsLocal(query: string): WorkspacePathEntry[] {
    const q = query.trim();
    if (!q) return workspacePaths.slice(0, 12);
    const scored: Array<{ score: number; item: WorkspacePathEntry }> = [];
    for (const it of workspacePaths) {
      const score = scorePathMatch(it, q);
      if (score >= 0) scored.push({ score, item: it });
    }
    scored.sort((a, b) => b.score - a.score || a.item.path.localeCompare(b.item.path));
    return scored.slice(0, 12).map(s => s.item);
  }

  async function detectMentionAtCaret() {
    if (!composerEl) {
      mentionOpen = false;
      return;
    }
    const sel = window.getSelection();
    if (!sel || sel.rangeCount === 0 || !sel.isCollapsed || !composerEl.contains(sel.anchorNode)) {
      mentionOpen = false;
      activeMentionRange = null;
      return;
    }
    const anchorEl =
      sel.anchorNode?.nodeType === Node.ELEMENT_NODE
        ? (sel.anchorNode as HTMLElement)
        : sel.anchorNode?.parentElement;
    if (anchorEl?.closest('.inline-mention') || anchorEl?.closest('.inline-slash')) {
      mentionOpen = false;
      activeMentionRange = null;
      return;
    }
    if (sel.anchorNode?.nodeType !== Node.TEXT_NODE) {
      mentionOpen = false;
      activeMentionRange = null;
      return;
    }

    const textNode = sel.anchorNode as Text;
    const caret = sel.anchorOffset;
    const before = textNode.data.slice(0, caret);
    const match = before.match(/(?:^|[\s\u00A0])@([^\s@\u00A0]*)$/);
    if (!match) {
      mentionOpen = false;
      activeMentionRange = null;
      return;
    }

    const q = match[1] || '';
    const atOffset = before.length - q.length - 1;
    activeMentionRange = { node: textNode, atOffset, endOffset: caret, query: q };
    mentionQuery = q;
    mentionActiveIdx = 0;
    mentionOpen = true;
    slashOpen = false;
    activeSlashRange = null;
    mentionResults = filterWorkspacePathsLocal(q);

    try {
      const { invoke } = await import('@tauri-apps/api/core');
      const res = await invoke<WorkspacePathEntry[]>('search_workspace_paths', {
        projectRoot: activePath,
        query: q,
        limit: 12,
      });
      if (mentionOpen && mentionQuery === q && Array.isArray(res)) {
        mentionResults = res;
      }
    } catch {}
  }

  function detectSlashAtCaret() {
    if (!composerEl) {
      slashOpen = false;
      activeSlashRange = null;
      return;
    }
    const sel = window.getSelection();
    if (!sel || sel.rangeCount === 0 || !sel.isCollapsed || !composerEl.contains(sel.anchorNode)) {
      slashOpen = false;
      activeSlashRange = null;
      return;
    }
    const anchorEl =
      sel.anchorNode?.nodeType === Node.ELEMENT_NODE
        ? (sel.anchorNode as HTMLElement)
        : sel.anchorNode?.parentElement;
    if (anchorEl?.closest('.inline-slash') || anchorEl?.closest('.inline-mention')) {
      slashOpen = false;
      activeSlashRange = null;
      return;
    }
    if (sel.anchorNode?.nodeType !== Node.TEXT_NODE) {
      slashOpen = false;
      activeSlashRange = null;
      return;
    }

    const textNode = sel.anchorNode as Text;
    const caret = sel.anchorOffset;
    const before = textNode.data.slice(0, caret);
    const match = before.match(/(?:^|[\s\u00A0])\/([a-zA-Z0-9_-]*)$/);
    if (!match) {
      slashOpen = false;
      activeSlashRange = null;
      return;
    }

    const q = match[1] || '';
    const slashOffset = before.length - q.length - 1;
    activeSlashRange = { node: textNode, slashOffset, endOffset: caret, query: q };
    slashQuery = q;
    slashActiveIdx = 0;
    slashOpen = true;
    mentionOpen = false;
    activeMentionRange = null;
  }

  function selectSlashAction(action: SlashActionDef) {
    if (!composerEl) return;
    const rangeInfo = activeSlashRange;
    slashOpen = false;
    activeSlashRange = null;
    slashQuery = '';

    const chip = document.createElement('span');
    chip.className = 'inline-slash';
    chip.contentEditable = 'false';
    chip.dataset.slashId = action.id;
    chip.dataset.slashName = action.name;
    chip.innerHTML = `<span class="is-ico">${slashIconSvg(action.icon)}</span><span class="is-name">${action.name}</span>`;

    const sel = window.getSelection();
    if (rangeInfo && composerEl.contains(rangeInfo.node)) {
      const r = document.createRange();
      r.setStart(rangeInfo.node, rangeInfo.slashOffset);
      r.setEnd(rangeInfo.node, rangeInfo.endOffset);
      r.deleteContents();
      const space = document.createTextNode('\u00A0');
      r.insertNode(space);
      r.insertNode(chip);
      if (sel) {
        const after = document.createRange();
        after.setStartAfter(space);
        after.collapse(true);
        sel.removeAllRanges();
        sel.addRange(after);
      }
    } else if (sel && sel.rangeCount > 0) {
      const r = sel.getRangeAt(0);
      r.deleteContents();
      const space = document.createTextNode('\u00A0');
      r.insertNode(space);
      r.insertNode(chip);
      const after = document.createRange();
      after.setStartAfter(space);
      after.collapse(true);
      sel.removeAllRanges();
      sel.addRange(after);
    }

    syncFromComposer();
    composerEl.focus();
  }

  function onComposerInput() {
    clearSelectedChip();
    hideFileTooltip();
    syncFromComposer();
    void detectMentionAtCaret();
    detectSlashAtCaret();
  }

  function onComposerKeyup(e: KeyboardEvent) {
    if (['ArrowLeft', 'ArrowRight', 'Home', 'End'].includes(e.key)) {
      void detectMentionAtCaret();
      detectSlashAtCaret();
    }
  }

  async function scrollActiveMentionIntoView() {
    await tick();
    const row = mentionPopoverEl?.querySelector(`[data-mention-idx="${mentionActiveIdx}"]`) as HTMLElement | null;
    row?.scrollIntoView({ block: 'nearest' });
  }

  function selectMentionFile(entry: WorkspacePathEntry) {
    if (!composerEl) return;
    composerEl.focus();
    const sel = window.getSelection();

    const range = document.createRange();
    if (activeMentionRange && composerEl.contains(activeMentionRange.node)) {
      const maxLen = activeMentionRange.node.data.length;
      const start = Math.max(0, Math.min(activeMentionRange.atOffset, maxLen));
      const end = Math.max(start, Math.min(activeMentionRange.endOffset, maxLen));
      range.setStart(activeMentionRange.node, start);
      range.setEnd(activeMentionRange.node, end);
      range.deleteContents();
    } else if (sel && sel.rangeCount > 0 && composerEl.contains(sel.anchorNode)) {
      const cur = sel.getRangeAt(0);
      range.setStart(cur.startContainer, cur.startOffset);
      range.collapse(true);
    } else {
      range.selectNodeContents(composerEl);
      range.collapse(false);
    }

    const chip = buildInlineMentionSpan(entry.path, entry.name);
    const spaceNode = document.createTextNode(' ');
    range.insertNode(spaceNode);
    range.insertNode(chip);

    const afterRange = document.createRange();
    afterRange.setStart(spaceNode, spaceNode.data.length);
    afterRange.collapse(true);
    if (sel) {
      sel.removeAllRanges();
      sel.addRange(afterRange);
    }

    mentionOpen = false;
    mentionQuery = '';
    activeMentionRange = null;
    syncFromComposer();
  }

  let selectedChipEl = $state<HTMLElement | null>(null);

  function clearSelectedChip() {
    if (selectedChipEl) {
      selectedChipEl.classList.remove('is-selected');
      selectedChipEl = null;
    }
  }

  function selectChip(chip: HTMLElement) {
    if (selectedChipEl && selectedChipEl !== chip) {
      selectedChipEl.classList.remove('is-selected');
    }
    chip.classList.add('is-selected');
    selectedChipEl = chip;
  }

  function isActiveMentionChip(node: Node | null | undefined): node is HTMLElement {
    return (
      !!node &&
      node.nodeType === Node.ELEMENT_NODE &&
      (node as HTMLElement).classList.contains('inline-mention') &&
      (node as HTMLElement).dataset.removing !== '1'
    );
  }

  function placeCaretAdjacent(chip: HTMLElement, side: 'before' | 'after') {
    if (!composerEl) return;
    const sel = window.getSelection();
    if (!sel) return;
    const range = document.createRange();
    if (side === 'before') {
      range.setStartBefore(chip);
    } else {
      const next = chip.nextSibling;
      if (next?.nodeType === Node.TEXT_NODE && ((next as Text).data.startsWith(' ') || (next as Text).data.startsWith('\u00A0'))) {
        range.setStart(next, 1);
      } else {
        range.setStartAfter(chip);
      }
    }
    range.collapse(true);
    sel.removeAllRanges();
    sel.addRange(range);
  }

  function removeChipSmoothly(chip: HTMLElement) {
    hideFileTooltip();
    clearSelectedChip();
    chip.dataset.removing = '1';
    chip.classList.add('is-removing');
    const next = chip.nextSibling;
    if (next?.nodeType === Node.TEXT_NODE && ((next as Text).data === ' ' || (next as Text).data === '\u00A0')) {
      next.remove();
    } else if (next?.nodeType === Node.TEXT_NODE && ((next as Text).data.startsWith(' ') || (next as Text).data.startsWith('\u00A0'))) {
      (next as Text).deleteData(0, 1);
    }
    window.setTimeout(() => {
      chip.remove();
      syncFromComposer();
    }, 145);
  }

  function findAdjacentInlineMention(dir: 'before' | 'after', allowSingleSpace: boolean): HTMLElement | null {
    if (!composerEl) return null;
    const sel = window.getSelection();
    if (!sel || !sel.isCollapsed || sel.rangeCount === 0 || !composerEl.contains(sel.anchorNode)) {
      return null;
    }

    const anchor = sel.anchorNode;
    const offset = sel.anchorOffset;

    if (dir === 'before') {
      if (anchor === composerEl && offset > 0) {
        const prev = composerEl.childNodes[offset - 1];
        if (isActiveMentionChip(prev)) return prev;
        if (
          allowSingleSpace &&
          prev?.nodeType === Node.TEXT_NODE &&
          ((prev as Text).data === ' ' || (prev as Text).data === '\u00A0') &&
          isActiveMentionChip(prev.previousSibling)
        ) {
          return prev.previousSibling;
        }
      }
      if (anchor?.nodeType === Node.TEXT_NODE) {
        const txt = anchor as Text;
        if (offset === 0 && isActiveMentionChip(txt.previousSibling)) {
          return txt.previousSibling;
        }
        if (
          allowSingleSpace &&
          offset === 1 &&
          (txt.data === ' ' || txt.data === '\u00A0') &&
          isActiveMentionChip(txt.previousSibling)
        ) {
          return txt.previousSibling;
        }
      }
    } else {
      if (anchor === composerEl && offset < composerEl.childNodes.length) {
        const next = composerEl.childNodes[offset];
        if (isActiveMentionChip(next)) return next;
      }
      if (anchor?.nodeType === Node.TEXT_NODE) {
        const txt = anchor as Text;
        if (offset === txt.data.length && isActiveMentionChip(txt.nextSibling)) {
          return txt.nextSibling;
        }
      }
    }

    return null;
  }

  function handleInlineMentionKeydown(e: KeyboardEvent): boolean {
    if (!composerEl) return false;

    if (selectedChipEl && composerEl.contains(selectedChipEl)) {
      if (e.key === 'Backspace' || e.key === 'Delete') {
        e.preventDefault();
        removeChipSmoothly(selectedChipEl);
        return true;
      }
      if (e.key === 'ArrowLeft') {
        e.preventDefault();
        const chip = selectedChipEl;
        clearSelectedChip();
        placeCaretAdjacent(chip, 'before');
        return true;
      }
      if (e.key === 'ArrowRight' || e.key === 'Escape') {
        e.preventDefault();
        const chip = selectedChipEl;
        clearSelectedChip();
        placeCaretAdjacent(chip, 'after');
        return true;
      }
      if (e.key === 'Enter') {
        clearSelectedChip();
        return false;
      }
      if (e.key.length === 1 && !e.ctrlKey && !e.metaKey && !e.altKey) {
        const chip = selectedChipEl;
        clearSelectedChip();
        placeCaretAdjacent(chip, 'after');
        return false;
      }
      clearSelectedChip();
      return false;
    }

    if (e.key === 'Backspace') {
      const targetChip = findAdjacentInlineMention('before', true);
      if (targetChip) {
        e.preventDefault();
        selectChip(targetChip);
        return true;
      }
    }

    if (e.key === 'ArrowLeft') {
      const targetChip = findAdjacentInlineMention('before', true);
      if (targetChip) {
        e.preventDefault();
        selectChip(targetChip);
        return true;
      }
    }

    if (e.key === 'ArrowRight') {
      const targetChip = findAdjacentInlineMention('after', false);
      if (targetChip) {
        e.preventDefault();
        selectChip(targetChip);
        return true;
      }
    }

    return false;
  }

  function handleChipHoverIn(e: MouseEvent) {
    const chip = (e.target as HTMLElement | null)?.closest?.(
      '.inline-mention, .user-inline-mention',
    ) as HTMLElement | null;
    if (!chip) return;
    if (chip.classList.contains('inline-quote')) {
      const qText = chip.dataset.quoteText;
      if (qText) showFileTooltip(chip, qText);
      return;
    }
    const relPath = chip.dataset.path;
    if (!relPath) return;
    showFileTooltip(chip, formatFullFilePath(activePath, relPath));
  }

  function handleChipHoverOut(e: MouseEvent) {
    const chip = (e.target as HTMLElement | null)?.closest?.(
      '.inline-mention, .user-inline-mention',
    ) as HTMLElement | null;
    if (!chip) return;
    const rel = e.relatedTarget as Node | null;
    if (rel && chip.contains(rel)) return;
    hideFileTooltip();
  }

  function handleComposerKeydown(e: KeyboardEvent) {
    const items = groupedMentions.flat;
    if (mentionOpen && items.length > 0) {
      if (e.key === 'ArrowDown') {
        e.preventDefault();
        mentionActiveIdx = (mentionActiveIdx + 1) % items.length;
        void scrollActiveMentionIntoView();
        return;
      }
      if (e.key === 'ArrowUp') {
        e.preventDefault();
        mentionActiveIdx = (mentionActiveIdx - 1 + items.length) % items.length;
        void scrollActiveMentionIntoView();
        return;
      }
      if (e.key === 'Enter' || e.key === 'Tab') {
        e.preventDefault();
        selectMentionFile(items[mentionActiveIdx] || items[0]);
        return;
      }
      if (e.key === 'Escape') {
        e.preventDefault();
        mentionOpen = false;
        activeMentionRange = null;
        return;
      }
    }

    if (slashOpen && filteredSlashActions.length > 0) {
      const items = filteredSlashActions;
      if (e.key === 'ArrowDown') {
        e.preventDefault();
        slashActiveIdx = (slashActiveIdx + 1) % items.length;
        return;
      }
      if (e.key === 'ArrowUp') {
        e.preventDefault();
        slashActiveIdx = (slashActiveIdx - 1 + items.length) % items.length;
        return;
      }
      if (e.key === 'Enter' || e.key === 'Tab') {
        e.preventDefault();
        selectSlashAction(items[slashActiveIdx] || items[0]);
        return;
      }
      if (e.key === 'Escape') {
        e.preventDefault();
        slashOpen = false;
        activeSlashRange = null;
        return;
      }
    }

    if (e.key === 'Backspace' && composerEl) {
      const sel = window.getSelection();
      if (sel && sel.rangeCount > 0 && sel.isCollapsed && composerEl.contains(sel.anchorNode)) {
        const node = sel.anchorNode;
        const offset = sel.anchorOffset;
        if (node?.nodeType === Node.TEXT_NODE) {
          const txt = node as Text;
          const prevSib = txt.previousSibling;
          if (
            prevSib instanceof HTMLElement &&
            prevSib.classList.contains('inline-slash') &&
            (offset === 0 || (offset === 1 && /^[\s\u00A0]$/.test(txt.data.slice(0, 1))))
          ) {
            e.preventDefault();
            if (offset === 1) txt.deleteData(0, 1);
            prevSib.remove();
            syncFromComposer();
            return;
          }
        } else if (node === composerEl && offset > 0) {
          const prevNode = composerEl.childNodes[offset - 1];
          if (prevNode instanceof HTMLElement && prevNode.classList.contains('inline-slash')) {
            e.preventDefault();
            prevNode.remove();
            syncFromComposer();
            return;
          }
        }
      }
    }

    if (handleInlineMentionKeydown(e)) {
      return;
    }

    if (e.key === 'Enter' && e.shiftKey) {
      e.preventDefault();
      insertTextAtSelection('\n');
      syncFromComposer();
      return;
    }

    if (e.key === 'Enter' && !e.shiftKey) {
      e.preventDefault();
      if (dictation.isDictating && inputText.trim()) {
        dictation.abortAndFlush();
      }
      send();
    }
  }

  function getCodeLines(step: CodeStep): string[] {
    const raw = step.fileContent || step.content || '';
    return raw.split('\n');
  }

  function splitRelPath(path: string): { fileName: string; fileDir: string } {
    const clean = path.replace(/\\/g, '/').replace(/^\/+/, '');
    const parts = clean.split('/');
    const fileName = parts.pop() || clean;
    const fileDir = parts.length ? parts.join('/') + '/' : '';
    return { fileName, fileDir };
  }

  function findStepOrSub(steps: CodeStep[], targetId: string) {
    for (const s of steps) {
      if (s.id === targetId) {
        return { step: s, sub: undefined as NonNullable<CodeStep['subCommands']>[number] | undefined };
      }
      if (s.kind === 'terminal_group' && s.subCommands) {
        const sub = s.subCommands.find(sc => sc.id === targetId);
        if (sub) {
          return { step: s, sub };
        }
      }
    }
    return { step: undefined, sub: undefined };
  }

  async function send() {
    const serialized = serializeComposer();
    const prompt = (serialized.plainText || inputText).trim();
    const currentMentions = serialized.mentions.length > 0 ? serialized.mentions : [...composerMentions];
    const currentQuotes = serialized.quotes || [];
    const currentSlashes = serialized.slashCommands || [];
    const currentSegments = serialized.segments.length > 0
      ? serialized.segments
      : prompt
        ? [{ type: 'text' as const, text: prompt }]
        : [];
    if (!prompt && attachments.length === 0 && currentMentions.length === 0 && currentQuotes.length === 0 && currentSlashes.length === 0) return;

    const usingCloud = !!$cloudModel;
    if (!usingCloud && !$engine.running) {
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

    if (isGenerating) {
      stopGeneration();
      return;
    }

    const wasEmptyHero = messages.length === 0;
    let startPillRect: DOMRect | null = null;
    const userMsgId = 'u_' + Date.now();
    const assistantId = 'a_' + (Date.now() + 1);
    if (wasEmptyHero) {
      startPillRect = heroPillEl?.getBoundingClientRect() ?? null;
      const cRect = codeContainerEl?.getBoundingClientRect();
      const pRect = heroPhraseContainerEl?.getBoundingClientRect();
      const projRect = heroProjectEl?.getBoundingClientRect();
      if (cRect && pRect && currentPhraseChars.length > 0) {
        leavingHeroPhrase = {
          chars: currentPhraseChars.map(c => ({ ...c })),
          top: pRect.top - cRect.top,
          left: pRect.left - cRect.left,
          width: pRect.width,
          height: pRect.height,
        };
      }
      if (cRect && projRect) {
        leavingProjectLabel = {
          name: activeProject ? activeProject.name : 'No Project',
          hasProject: !!activeProject,
          top: projRect.top - cRect.top,
          left: projRect.left - cRect.left,
          width: projRect.width,
        };
      }
      if (leavingPhraseTimer) clearTimeout(leavingPhraseTimer);
      leavingPhraseTimer = setTimeout(() => {
        leavingHeroPhrase = null;
        leavingProjectLabel = null;
        leavingPhraseTimer = null;
      }, 320);

      heroEnterIds = {
        [userMsgId]: 'user',
        [assistantId]: 'assistant',
      };
    }

    clearComposer();

    const pendingAttachSnapshot = [...attachments];
    const hasMedia = pendingAttachSnapshot.some(a => a.kind === 'image' || a.kind === 'video' || a.kind === 'audio');
    if (hasMedia) {
      try {
        const mods = await invoke<string[]>('get_model_modalities', {
          cloudModel: $cloudModel || null,
          cloud_model: $cloudModel || null,
        });
        const modSet = new Set(mods || ['text']);
        const missing: string[] = [];
        if (pendingAttachSnapshot.some(a => a.kind === 'image') && !modSet.has('image')) missing.push('image');
        if (pendingAttachSnapshot.some(a => a.kind === 'video') && !modSet.has('video')) missing.push('video');
        if (pendingAttachSnapshot.some(a => a.kind === 'audio') && !modSet.has('audio')) missing.push('audio');
        if (missing.length > 0) {
          showNotchFromError(
            `The active model does not support ${missing.join('/')} input.`,
            'attach',
            { tag: 'code-notice' }
          );
          return;
        }
      } catch {}
    }

    const preparedAttachments = pendingAttachSnapshot.length > 0
      ? await prepareAttachmentsForSend(prompt, pendingAttachSnapshot)
      : [];
    const useWebSearchThisTurn = webSearchActive && $webSearchConfig.enabled;
    if (webSearchActive) webSearchActive = false;

    const slashDirectives = await Promise.all(currentSlashes.map(s => resolveSlashDirective(s.id)));
    const slashDirective = slashDirectives.length > 0 ? slashDirectives.join('\n\n') : '';

    const quotedPrefix = currentQuotes.length > 0
      ? currentQuotes.map(q => `<quoted_excerpt>\n${q.text}\n</quoted_excerpt>`).join('\n')
      : '';
    const webSearchDirective = useWebSearchThisTurn
      ? 'Use the web_search tool to look up current information for this request.'
      : '';
    const rawUserContent = prompt || currentMentions.map(f => `@${f.name}`).join(', ') || preparedAttachments.map(a => `[${a.name}]`).join(', ') || (currentQuotes.length > 0 ? 'Explain the quoted excerpt.' : '');
    const llmUserContent = [webSearchDirective, slashDirective, quotedPrefix, rawUserContent].filter(Boolean).join('\n\n');

    const userMsg: CodeMessage = {
      id: userMsgId,
      role: 'user',
      content: llmUserContent,
      segments: currentSegments.length > 0 ? currentSegments : undefined,
      attachments: preparedAttachments.length > 0 ? preparedAttachments : undefined,
      mentionedFiles: currentMentions.length > 0 ? currentMentions : undefined,
      quotedExcerpts: currentQuotes.length > 0 ? currentQuotes : undefined,
      timestamp: Date.now(),
    };
    attachments = [];

    const assistantMsg: CodeMessage = {
      id: assistantId,
      role: 'assistant',
      content: '',
      reasoning: '',
      steps: [],
      timestamp: Date.now(),
    };

    const sessionId = ensureActiveCodeSession(activePath);
    lastSyncedResetNonce = get(codeSessionResetNonce);
    messages = [...messages, userMsg, assistantMsg];
    saveCodeSessionMessages(sessionId, messages, activePath);
    notifyGridPromptSent();
    liveToolHint = '';
    liveActivityLabel = '';
    liveWorking = false;
    planUpdatingTurnId = null;
    activeTurnId = assistantId;
    glyphVisibleTurn = assistantId;
    generatingSessionId = sessionId;
    isGenerating = true;
    timerStart = Date.now();
    activeTimerSecs = 1;
    openSteps[assistantId] = true;

    if (timerInterval) clearInterval(timerInterval);
    timerInterval = setInterval(() => {
      if (!activeAskUser) activeTimerSecs += 1;
    }, 1000);

    await tick();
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

    stickToBottom = true;
    await scrollToBottom(true, true);

    const historyPayload: Array<{ role: string; content: any; attachments?: any[]; created_at?: number }> = messages
      .slice(0, -1)
      .map(m => ({
        role: m.role,
        content: m.content,
        ...(m.role === 'user' && typeof m.timestamp === 'number' && Number.isFinite(m.timestamp) && m.timestamp > 0
          ? { created_at: Math.trunc(m.timestamp) }
          : {}),
        attachments: m.attachments?.map(a => ({
          name: a.name,
          ext: a.ext,
          mime: a.mime,
          kind: a.kind,
          storagePath: a.storagePath,
          dataUrl: a.previewUrl,
          textContent: a.textContent,
          lineCount: a.lineCount,
        })),
      }));

    let referencedFilesContext = '';
    if (currentMentions.length > 0) {
      try {
        const { invoke } = await import('@tauri-apps/api/core');
        const refParts: string[] = [];
        for (const mf of currentMentions) {
          try {
            const res = await invoke<{ path: string; content: string; is_binary: boolean; size: number }>(
              'read_workspace_file',
              { projectRoot: activePath, path: mf.path }
            );
            if (!res.is_binary && res.size <= 12 * 1024) {
              const numbered = res.content
                .split('\n')
                .map((l, idx) => `${String(idx + 1).padStart(4, ' ')} | ${l}`)
                .join('\n');
              refParts.push(`<file path="${mf.path}">\n${numbered}\n</file>`);
            } else {
              refParts.push(
                `<file path="${mf.path}" size="${res.size}" binary="${res.is_binary}">\n[File too large or binary; inspect via read_file if needed.]\n</file>`
              );
            }
          } catch {
            refParts.push(`<file path="${mf.path}" />`);
          }
        }
        if (refParts.length > 0) {
          referencedFilesContext = `<referenced_files>\n${refParts.join('\n\n')}\n</referenced_files>`;
        }
      } catch {}
    }

    if ((referencedFilesContext || slashDirective) && historyPayload.length > 0) {
      let finalPromptText = prompt;
      if (referencedFilesContext) {
        finalPromptText = finalPromptText
          ? `${referencedFilesContext}\n\n${finalPromptText}`
          : referencedFilesContext;
      }
      if (slashDirective) {
        finalPromptText = finalPromptText
          ? `${slashDirective}\n\n${finalPromptText}`
          : slashDirective;
      }
      const lastIdx = historyPayload.length - 1;
      historyPayload[lastIdx] = {
        ...historyPayload[lastIdx],
        content: finalPromptText,
      };
    }

    let pendingContentDelta = '';
    let pendingReasoningDelta = '';
    let pendingContentActivity = false;
    const pendingTermOutputs = new Map<string, { command?: string; chunk: string }>();
    let streamFlushRaf = 0;

    const cancelStreamFlush = () => {
      if (streamFlushRaf) {
        cancelAnimationFrame(streamFlushRaf);
        streamFlushRaf = 0;
      }
    };

    const flushStreamDeltas = () => {
      cancelStreamFlush();
      const idx = messages.findIndex(m => m.id === assistantId);
      if (idx < 0) {
        pendingContentDelta = '';
        pendingReasoningDelta = '';
        pendingTermOutputs.clear();
        return;
      }
      let dirty = false;

      if (pendingReasoningDelta) {
        const rDelta = pendingReasoningDelta;
        pendingReasoningDelta = '';
        liveToolHint = '';
        liveWorking = false;
        liveActivityLabel = '';
        messages[idx].reasoning = (messages[idx].reasoning || '') + rDelta;
        let steps = messages[idx].steps || [];
        const lastStep = steps.length > 0 ? steps[steps.length - 1] : null;
        let reasonStep = (lastStep && lastStep.kind === 'reasoning' && lastStep.status === 'running')
          ? lastStep
          : null;
        if (!reasonStep) {
          reasonStep = {
            id: 'step_reason_' + Date.now() + '_' + Math.random().toString(36).slice(2, 6),
            kind: 'reasoning',
            title: 'Thinking',
            content: rDelta,
            status: 'running',
            timestamp: Date.now(),
          };
          steps = [...steps, reasonStep];
        } else {
          reasonStep.content = (reasonStep.content || '') + rDelta;
        }
        messages[idx].steps = steps;
        dirty = true;
      }

      if (pendingContentDelta) {
        const cDelta = pendingContentDelta;
        pendingContentDelta = '';
        if (pendingContentActivity) {
          pendingContentActivity = false;
          notifyGridToken();
          liveToolHint = '';
          liveWorking = false;
          liveActivityLabel = '';
        }
        messages[idx].content += cDelta;
        if (messages[idx].steps) {
          messages[idx].steps = messages[idx].steps!.map(s => {
            if (s.kind === 'reasoning' && s.status === 'running') {
              const dur = Math.max(1, Math.round((Date.now() - s.timestamp) / 1000));
              return {
                ...s,
                status: 'done',
                title: `Thought for ${fmtDuration(dur)}`,
              };
            }
            return s;
          });
        }
        dirty = true;
      }

      if (pendingTermOutputs.size > 0) {
        const currentSteps = messages[idx].steps || [];
        for (const [termId, entry] of pendingTermOutputs) {
          const { step, sub } = findStepOrSub(currentSteps, termId);
          if (sub) {
            if (entry.command && !sub.command) sub.command = entry.command;
            const nextContent = (sub.content || '') + entry.chunk;
            sub.content = nextContent.length > 24000 ? nextContent.slice(-24000) : nextContent;
            dirty = true;
          } else if (step) {
            if (entry.command) {
              step.detail = entry.command;
              step.title = `Terminal · ${entry.command}`;
            }
            const nextContent = (step.content || '') + entry.chunk;
            step.content = nextContent.length > 24000 ? nextContent.slice(-24000) : nextContent;
            dirty = true;
          }
        }
        pendingTermOutputs.clear();
      }

      if (dirty) {
        messages = [...messages];
        scrollToBottom(false);
      }
    };

    const scheduleStreamFlush = () => {
      if (!streamFlushRaf) {
        streamFlushRaf = requestAnimationFrame(flushStreamDeltas);
      }
    };

    try {
      const { invoke } = await import('@tauri-apps/api/core');
      const { listen } = await import('@tauri-apps/api/event');

      activeListeners.forEach(u => u());
      activeListeners = [];

      let doneResolve: () => void;
      let doneReject: (e: any) => void;
      const donePromise = new Promise<void>((res, rej) => {
        doneResolve = res;
        doneReject = rej;
      });

      activeListeners.push(
        await listen<{ delta: string; kind?: string }>('stream-token', e => {
          const p: any = e.payload;
          if (p?.is_subagent_stream) return;
          if (p?.mode && p.mode !== 'code') return;
          if (p?.client_stream_id && p.client_stream_id !== assistantId) return;

          if (e.payload.kind === 'reasoning') {
            pendingReasoningDelta += e.payload.delta;
          } else {
            if (e.payload.delta) pendingContentActivity = true;
            pendingContentDelta += e.payload.delta;
          }
          scheduleStreamFlush();
        })
      );

      activeListeners.push(
        await listen<{ phase?: string; tool?: string; label?: string }>('stream-activity', e => {
          const p: any = e.payload;
          if (p?.is_subagent_stream) return;
          if (p?.mode && p.mode !== 'code') return;
          if (p?.client_stream_id && p.client_stream_id !== assistantId) return;
          flushStreamDeltas();
          const idx = messages.findIndex(m => m.id === assistantId);
          if (idx >= 0 && messages[idx].steps) {
            let changed = false;
            messages[idx].steps = messages[idx].steps!.map(s => {
              if (s.kind === 'reasoning' && s.status === 'running') {
                changed = true;
                const dur = Math.max(1, Math.round((Date.now() - s.timestamp) / 1000));
                return {
                  ...s,
                  status: 'done',
                  title: `Thought for ${fmtDuration(dur)}`,
                };
              }
              return s;
            });
            if (changed) {
              messages = [...messages];
            }
          }
          liveWorking = true;
          if (p?.label) liveActivityLabel = p.label;
          scrollToBottom(false);
        })
      );

      const handleToolCall = (payload: any) => {
        if (payload?.is_subagent_stream) return;
        if (payload?.mode && payload.mode !== 'code') return;
        if (payload?.client_stream_id && payload.client_stream_id !== assistantId) return;
        flushStreamDeltas();
        const idx = messages.findIndex(m => m.id === assistantId);
        if (idx < 0) return;

        const { id, name, description, path, command, query, pattern, process_id, lines, lines_added, lines_removed, partial_content } = payload;

        if (messages[idx].steps) {
          messages[idx].steps = messages[idx].steps!.map(s => {
            if (s.kind === 'reasoning' && s.status === 'running') {
              const dur = Math.max(1, Math.round((Date.now() - s.timestamp) / 1000));
              return {
                ...s,
                status: 'done',
                title: `Thought for ${fmtDuration(dur)}`,
              };
            }
            return s;
          });
        }

        if (name === 'todo_write') {
          liveToolHint = 'Updating plan';
          planUpdatingTurnId = assistantId;
          messages = [...messages];
          return;
        }
        liveToolHint = '';

        const currentSteps = messages[idx].steps || [];
        const { step: existing, sub: existingSub } = findStepOrSub(currentSteps, id);

        if (existingSub) {
          if (command) {
            existingSub.command = command;
          }
          messages = [...messages];
          return;
        }

        if (existing) {
          if (path) {
            const parsed = splitRelPath(path);
            existing.fileName = parsed.fileName;
            existing.fileDir = parsed.fileDir;
            existing.detail = path;
            if (name === 'write_file') existing.title = `Write ${existing.fileName}`;
            if (name === 'edit_file' || name === 'patch_lines' || name === 'edit_file_lines') {
              existing.title = `Edit ${existing.fileName}`;
            }
          }
          if (name === 'run_command') {
            if (description) existing.description = String(description).trim();
            if (command) existing.detail = command;
            const dLabel = existing.description || existing.detail || '';
            existing.title = dLabel ? `Running ${dLabel}` : 'Preparing command...';
          }
          if (name === 'read_process' && (process_id || existing.detail)) {
            const pid = process_id || existing.detail || '';
            existing.detail = pid;
            existing.title = `Process logs · ${pid}`;
          }
          if (name === 'stop_process' && (process_id || existing.detail)) {
            const pid = process_id || existing.detail || '';
            existing.detail = pid;
            existing.title = `Stop process · ${pid}`;
          }
          if (name === 'todo_write') {
            existing.title = 'Updated task plan';
          }
          if (name === 'glob' && (pattern || query)) {
            const pat = pattern || query;
            existing.detail = pat;
            existing.title = `Find files "${pat}"`;
          }
          if (name === 'grep' && (pattern || query)) {
            const pat = pattern || query;
            existing.detail = pat;
            existing.title = `Search "${pat}"`;
          }
          if (name === 'search_in_files' && query) {
            existing.detail = query;
            existing.title = `Search "${query}" in files`;
          }
          if (name === 'web_search' && query) {
            existing.detail = query;
            existing.title = `Web search "${query}"`;
          }
          if (lines !== undefined && lines > 0) existing.liveLines = lines;
          if (lines_added !== undefined && lines_added > 0) existing.linesAdded = lines_added;
          if (lines_removed !== undefined && lines_removed > 0) existing.linesRemoved = lines_removed;
          if (partial_content !== undefined && name !== 'run_command') {
            existing.fileContent = partial_content;
          }
          messages = [...messages];
          return;
        }

        if (messages[idx].content && messages[idx].content.trim().length > 0) {
          const interText = messages[idx].content.trim();
          messages[idx].content = '';
          const interStep: CodeStep = {
            id: 'step_text_' + Date.now() + '_' + Math.random().toString(36).slice(2, 6),
            kind: 'commentary',
            title: '',
            content: interText,
            status: 'done',
            timestamp: Date.now(),
          };
          messages[idx].steps = [...(messages[idx].steps || []), interStep];
        }

        const updatedSteps = messages[idx].steps || [];
        let kind: CodeStep['kind'] = 'command';
        let fileName = '';
        let fileDir = '';

        if (path) {
          const parsed = splitRelPath(path);
          fileName = parsed.fileName;
          fileDir = parsed.fileDir;
        }

        let title = `Running ${name}...`;
        if (name === 'write_file') {
          kind = 'write';
          title = fileName ? `Write ${fileName}` : 'Preparing file...';
        } else if (name === 'edit_file' || name === 'edit_file_lines' || name === 'patch_lines') {
          kind = 'edit';
          title = fileName ? `Edit ${fileName}` : 'Preparing edit...';
        } else if (name === 'read_file') {
          kind = 'read';
          title = fileName ? `Read ${fileName}` : 'Reading file...';
        } else if (name === 'list_dir') {
          kind = 'list_dir';
          title = path && path !== '.' ? `Listing directory ${path}...` : 'Listing project files...';
        } else if (name === 'run_command') {
          const lastStep = updatedSteps.length > 0 ? updatedSteps[updatedSteps.length - 1] : null;
          const isPrevRunCmd =
            lastStep &&
            (lastStep.kind === 'terminal_group' ||
              (lastStep.kind === 'command' &&
                !lastStep.title.startsWith('Process logs') &&
                !lastStep.title.startsWith('Stop process')));
          const cmdDesc = typeof description === 'string' ? description.trim() : '';
          if (isPrevRunCmd && lastStep) {
            const count = (lastStep.commandCount || 1) + 1;
            lastStep.kind = 'terminal_group';
            lastStep.commandCount = count;
            lastStep.title = `Terminal · ${count} commands`;
            lastStep.description = cmdDesc || lastStep.description;
            lastStep.subCommands = lastStep.subCommands || [
              {
                id: lastStep.id,
                command: lastStep.detail || '',
                content: lastStep.content || '',
                status: lastStep.status,
                durationMs: lastStep.durationMs,
              }
            ];
            lastStep.subCommands.push({
              id,
              command: command || '',
              content: '',
              status: 'running',
            });
            lastStep.status = 'running';
            messages = [...messages];
            scrollToBottom(false);
            return;
          }
          kind = 'command';
          title = cmdDesc
            ? `Running ${cmdDesc}`
            : (command ? `Running ${command}` : 'Preparing command...');
        } else if (name === 'read_process') {
          kind = 'command';
          title = process_id ? `Process logs · ${process_id}` : 'Process logs...';
        } else if (name === 'stop_process') {
          kind = 'command';
          title = process_id ? `Stop process · ${process_id}` : 'Stopping process...';
        } else if (name === 'todo_write') {
          kind = 'activity';
          title = 'Updated task plan';
        } else if (name === 'glob') {
          kind = 'search';
          const pat = pattern || query || '';
          title = pat ? `Find files "${pat}"` : 'Finding files...';
        } else if (name === 'grep') {
          kind = 'search';
          const pat = pattern || query || '';
          title = pat ? `Search "${pat}"` : 'Searching files...';
        } else if (name === 'search_in_files') {
          kind = 'search';
          title = query ? `Search "${query}" in files` : 'Searching files...';
        } else if (name === 'web_search') {
          kind = 'search';
          title = query ? `Web search "${query}"` : 'Searching web...';
        } else if (name === 'ask_user') {
          kind = 'question';
          title = payload.question || 'Waiting for user input...';
        } else if (name === 'spawn_subagent' || name === 'message_subagent' || name === 'close_subagent') {
          kind = 'subagent';
          const sName = payload.subagent_name || payload.subagent_id || 'subagent';
          title = name === 'spawn_subagent'
            ? `Started ${sName}`
            : name === 'message_subagent'
              ? `Messaging ${sName}`
              : `Closing ${sName}`;
        } else if (name === 'flock') {
          kind = 'flock';
          title = 'Coordinating flock...';
        } else if (name === 'post_message') {
          kind = 'flock';
          title = 'Posting to flock board...';
        } else if (name === 'read_board') {
          kind = 'flock';
          title = 'Reading flock board...';
        } else if (name === 'flock_wait') {
          kind = 'flock';
          title = 'Waiting on flock board...';
        } else if (name === 'read_skill') {
          kind = 'skill';
          title = 'Loading skill...';
        }

        const newStep: CodeStep = {
          id,
          kind,
          title,
          description: typeof description === 'string' && description.trim() ? description.trim() : undefined,
          fileName,
          fileDir,
          linesDelta: undefined,
          liveLines: lines || lines_added || 0,
          linesAdded: lines_added || 0,
          linesRemoved: lines_removed || 0,
          fileContent: name === 'run_command' ? '' : (partial_content || ''),
          detail: path || command || process_id || pattern || query || '',
          questionText: name === 'ask_user' ? payload.question : undefined,
          subagentId: payload.subagent_id || undefined,
          subagentName: payload.subagent_name || undefined,
          subagentSlug: payload.slug || undefined,
          subagentAction: name === 'spawn_subagent' ? 'spawn' : name === 'message_subagent' ? 'message' : name === 'close_subagent' ? 'close' : undefined,
          status: 'running',
          timestamp: Date.now(),
        };

        messages[idx].steps = [...updatedSteps, newStep];
        openSteps[assistantId] = true;
        messages = [...messages];
        scrollToBottom(false);
      };

      activeListeners.push(await listen('stream-tool-call', e => handleToolCall(e.payload as any)));

      activeListeners.push(
        await listen<any>('stream-ask-user', e => {
          const p = e.payload;
          if (p?.mode && p.mode !== 'code') return;
          if (p?.client_stream_id && p.client_stream_id !== assistantId) return;
          flushStreamDeltas();
          liveWorking = false;
          liveActivityLabel = 'Waiting for user input';
          activeAskUser = {
            id: p.id,
            request_id: p.request_id,
            question: p.question,
            options: Array.isArray(p.options) ? p.options : [],
            allow_custom: p.allow_custom !== false,
          };
          scrollToBottom(true);
        })
      );

      activeListeners.push(
        await listen<any>('stream-ask-user-resolved', e => {
          const p = e.payload;
          if (p?.mode && p.mode !== 'code') return;
          if (p?.client_stream_id && p.client_stream_id !== assistantId) return;
          if (activeAskUser?.request_id === p.request_id) {
            activeAskUser = null;
          }
          liveActivityLabel = '';
        })
      );

      activeListeners.push(
        await listen<any>('stream-tool-delta', e => {
          const p: any = e.payload;
          if (p?.is_subagent_stream) return;
          if (p?.mode && p.mode !== 'code') return;
          if (p?.client_stream_id && p.client_stream_id !== assistantId) return;
          flushStreamDeltas();
          const idx = messages.findIndex(m => m.id === assistantId);
          if (idx < 0) return;

          const { id, name, description, path, command, query, pattern, process_id, lines, lines_added, lines_removed, partial_content } = e.payload;

          if (messages[idx].steps) {
            messages[idx].steps = messages[idx].steps!.map(s => {
              if (s.kind === 'reasoning' && s.status === 'running') {
                const dur = Math.max(1, Math.round((Date.now() - s.timestamp) / 1000));
                return {
                  ...s,
                  status: 'done',
                  title: `Thought for ${fmtDuration(dur)}`,
                };
              }
              return s;
            });
          }

          if (name === 'todo_write') {
            liveToolHint = 'Updating plan';
            planUpdatingTurnId = assistantId;
            messages = [...messages];
            return;
          }
          liveToolHint = '';

          const currentSteps = messages[idx].steps || [];
          const { step, sub } = findStepOrSub(currentSteps, id);

          if (!step && !sub) {
            handleToolCall({ id, name, description, path, command, query, pattern, process_id, lines, lines_added, lines_removed, partial_content });
            return;
          }

          if (sub) {
            const cmdText = command || (name === 'run_command' ? partial_content : '') || '';
            if (cmdText) {
              sub.command = cmdText;
            }
            messages = [...messages];
            return;
          }

          if (step) {
            if (path) {
              const parsed = splitRelPath(path);
              step.fileName = parsed.fileName;
              step.fileDir = parsed.fileDir;
              step.detail = path;
              if (name === 'write_file') step.title = `Write ${step.fileName}`;
              if (name === 'edit_file' || name === 'patch_lines' || name === 'edit_file_lines') {
                step.title = `Edit ${step.fileName}`;
              }
            }

            if (name === 'run_command') {
              if (description) step.description = String(description).trim();
              const cmdText = command || partial_content || '';
              if (cmdText) step.detail = cmdText;
              const dLabel = step.description || step.detail || '';
              if (dLabel) step.title = `Running ${dLabel}`;
            } else if (name === 'read_process' && (process_id || partial_content)) {
              const pid = process_id || partial_content || '';
              step.detail = pid;
              step.title = `Process logs · ${pid}`;
            } else if (name === 'stop_process' && (process_id || partial_content)) {
              const pid = process_id || partial_content || '';
              step.detail = pid;
              step.title = `Stop process · ${pid}`;
            } else if (name === 'todo_write') {
              step.title = 'Updated task plan';
            } else if (name === 'glob' && (pattern || query || partial_content)) {
              const pat = pattern || query || partial_content || '';
              step.detail = pat;
              step.title = `Find files "${pat}"`;
            } else if (name === 'grep' && (pattern || query || partial_content)) {
              const pat = pattern || query || partial_content || '';
              step.detail = pat;
              step.title = `Search "${pat}"`;
            } else if (name === 'search_in_files' && (query || partial_content)) {
              const q = query || partial_content || '';
              step.detail = q;
              step.title = `Search "${q}" in files`;
            } else if (name === 'web_search' && (query || partial_content)) {
              const q = query || partial_content || '';
              step.detail = q;
              step.title = `Web search "${q}"`;
            }

            if (lines !== undefined && lines > 0) step.liveLines = lines;
            if (lines_added !== undefined) step.linesAdded = lines_added;
            if (lines_removed !== undefined) step.linesRemoved = lines_removed;
            if (partial_content !== undefined && name !== 'run_command') {
              step.fileContent = partial_content;
            }

            openSteps[assistantId] = true;
            messages = [...messages];
          }
        })
      );

      activeListeners.push(
        await listen<{ id: string; command?: string; chunk: string }>('stream-terminal-output', e => {
          const p: any = e.payload;
          if (p?.is_subagent_stream) return;
          if (p?.mode && p.mode !== 'code') return;
          if (p?.client_stream_id && p.client_stream_id !== assistantId) return;
          const { id, command, chunk } = e.payload;
          const prev = pendingTermOutputs.get(id);
          const combined = (prev?.chunk || '') + chunk;
          pendingTermOutputs.set(id, {
            command: command || prev?.command,
            chunk: combined.length > 24000 ? combined.slice(-24000) : combined,
          });
          scheduleStreamFlush();
        })
      );

      activeListeners.push(
        await listen<any>('stream-tool-result', e => {
          const p: any = e.payload;
          if (p?.is_subagent_stream) return;
          if (p?.mode && p.mode !== 'code') return;
          if (p?.client_stream_id && p.client_stream_id !== assistantId) return;
          flushStreamDeltas();
          const idx = messages.findIndex(m => m.id === assistantId);
          if (idx < 0) return;

          const { id, name, description, path, command, query, pattern, process_id, todos, content, file_content, lines_added, lines_removed, start_line, diff_entries, error } = e.payload;

          if (name === 'todo_write') {
            if (Array.isArray(todos)) {
              messages[idx].todos = todos as TodoItem[];
              if (planExpandedByMsg[assistantId] === undefined) {
                planExpandedByMsg = { ...planExpandedByMsg, [assistantId]: true };
              }
              messages = [...messages];
            }
            if (planUpdatingTurnId === assistantId) planUpdatingTurnId = null;
            liveToolHint = '';
            liveWorking = isGenerating;
            return;
          }

          if (path && (name === 'write_file' || name === 'edit_file' || name === 'patch_lines' || name === 'edit_file_lines')) {
            const diffInfo = diff_entries && diff_entries.length > 0 ? {
              diffEntries: diff_entries,
              linesAdded: lines_added,
              linesRemoved: lines_removed,
            } : undefined;
            registerCanvasFile(path, file_content || content || '', diffInfo);
            void loadWorkspacePaths();
          }

          let curSteps = messages[idx].steps || [];
          curSteps = curSteps.map(s => {
            if (s.kind === 'reasoning' && s.status === 'running') {
              const dur = Math.max(1, Math.round((Date.now() - s.timestamp) / 1000));
              return { ...s, status: 'done', title: `Thought for ${fmtDuration(dur)}` };
            }
            return s;
          });

          const { step: foundStep, sub: foundSub } = findStepOrSub(curSteps, id);

          const buildCompletedMeta = (existing?: CodeStep) => {
            let finalTitle = existing?.title || `Ran ${name}`;
            let linesCount: number | undefined;
            let updatedFileName = existing?.fileName || '';
            let updatedFileDir = existing?.fileDir || '';

            if (path) {
              const parsed = splitRelPath(path);
              updatedFileName = parsed.fileName;
              updatedFileDir = parsed.fileDir;
            }

            if (name === 'write_file' && updatedFileName) {
              const mLines = content ? content.match(/(\d+)\s*lines/) : null;
              linesCount = mLines ? parseInt(mLines[1], 10) : (file_content ? file_content.split('\n').length : existing?.liveLines);
              finalTitle = `Wrote ${updatedFileName}`;
            } else if ((name === 'edit_file' || name === 'edit_file_lines' || name === 'patch_lines') && updatedFileName) {
              finalTitle = `Edited ${updatedFileName}`;
            } else if (name === 'read_file' && path) {
              finalTitle = `Read file ${path}`;
            } else if (name === 'list_dir') {
              finalTitle = path && path !== '.' ? `Listed directory ${path}` : 'Listed project files';
            } else if (name === 'run_command') {
              const cmdDesc = (description || existing?.description || '').trim();
              const cmdLabel = cmdDesc || command || existing?.detail || '';
              finalTitle = cmdLabel ? `Ran ${cmdLabel}` : 'Ran command';
            } else if (name === 'read_process') {
              const pid = process_id || existing?.detail || '';
              finalTitle = pid ? `Process logs · ${pid}` : 'Process logs';
            } else if (name === 'stop_process') {
              const pid = process_id || existing?.detail || '';
              finalTitle = pid ? `Stop process · ${pid}` : 'Stopped process';
            } else if (name === 'glob') {
              finalTitle = `Found files "${pattern || query || existing?.detail || ''}"`;
            } else if (name === 'grep') {
              finalTitle = `Searched "${pattern || query || existing?.detail || ''}"`;
            } else if (name === 'search_in_files') {
              finalTitle = `Searched "${query || existing?.detail || ''}" in files`;
            } else if (name === 'web_search') {
              finalTitle = `Web search "${query || existing?.detail || ''}"`;
            } else if (name === 'ask_user') {
              const qText = e.payload.question || existing?.questionText || '';
              finalTitle = e.payload.skipped ? `Skipped "${qText}"` : `Answered "${qText}"`;
            } else if (name === 'spawn_subagent' || name === 'message_subagent' || name === 'close_subagent') {
              const sName = e.payload.subagent_name || existing?.subagentName || e.payload.subagent_id || 'subagent';
              finalTitle = name === 'close_subagent' ? `Closed ${sName}` : `Message from ${sName}`;
            } else if (name === 'flock') {
              const act = e.payload.action || '';
              finalTitle = act === 'title'
                ? `Titled flock "${e.payload.title || ''}"`
                : act === 'plan'
                  ? 'Updated flock mission'
                  : act === 'add'
                    ? `Spawned @${e.payload.member || 'worker'}`
                    : act === 'kill'
                      ? `Stopped @${e.payload.member || 'worker'}`
                      : 'Checked flock status';
            } else if (name === 'post_message') {
              finalTitle = e.payload.seq ? `Posted #${e.payload.seq}` : 'Posted to flock board';
            } else if (name === 'read_board') {
              finalTitle = 'Read flock board';
            } else if (name === 'flock_wait') {
              finalTitle = 'Flock board update';
            } else if (name === 'read_skill') {
              finalTitle = e.payload.skill_name ? `Loaded /${e.payload.skill_name}` : 'Loaded skill';
            }

            const kind: CodeStep['kind'] = existing?.kind ?? (
              name === 'write_file' ? 'write'
              : (name === 'edit_file' || name === 'edit_file_lines' || name === 'patch_lines') ? 'edit'
              : name === 'read_file' ? 'read'
              : name === 'read_skill' ? 'skill'
              : name === 'list_dir' ? 'list_dir'
              : (name === 'glob' || name === 'grep' || name === 'search_in_files' || name === 'web_search') ? 'search'
              : name === 'ask_user' ? 'question'
              : (name === 'flock' || name === 'post_message' || name === 'read_board' || name === 'flock_wait') ? 'flock'
              : (name === 'spawn_subagent' || name === 'message_subagent' || name === 'close_subagent') ? 'subagent'
              : 'command'
            );

            return {
              kind,
              finalTitle,
              linesCount,
              updatedFileName,
              updatedFileDir,
              resolvedDesc: (description || existing?.description || '').trim() || undefined,
            };
          };

          if (!foundStep && !foundSub) {
            if (messages[idx].content && messages[idx].content.trim().length > 0) {
              const interText = messages[idx].content.trim();
              messages[idx].content = '';
              curSteps = [
                ...curSteps,
                {
                  id: 'step_text_' + Date.now() + '_' + Math.random().toString(36).slice(2, 6),
                  kind: 'commentary',
                  title: '',
                  content: interText,
                  status: 'done',
                  timestamp: Date.now(),
                },
              ];
            }
            const meta = buildCompletedMeta();
            const newDoneStep: CodeStep = {
              id,
              kind: meta.kind,
              title: meta.finalTitle,
              description: meta.resolvedDesc,
              detail: name === 'flock' && e.payload.action === 'add' ? 'open_flock' : (path || command || process_id || pattern || query || ''),
              fileName: meta.updatedFileName,
              fileDir: meta.updatedFileDir,
              linesDelta: meta.linesCount ?? lines_added ?? 0,
              linesAdded: lines_added ?? 0,
              linesRemoved: lines_removed ?? 0,
              startLine: start_line,
              diffEntries: diff_entries,
              todos: Array.isArray(todos) ? (todos as TodoItem[]) : undefined,
              content: content || error || '',
              fileContent: file_content || content || '',
              status: (error ? 'error' : 'done') as CodeStep['status'],
              error: error || undefined,
              timestamp: Date.now(),
              questionText: name === 'ask_user' ? e.payload.question : undefined,
              questionSkipped: name === 'ask_user' ? Boolean(e.payload.skipped) : undefined,
              answerText: name === 'ask_user' ? (e.payload.answer || undefined) : undefined,
              subagentId: e.payload.subagent_id || undefined,
              subagentName: e.payload.subagent_name || undefined,
              subagentSlug: e.payload.slug || undefined,
              subagentAction: name === 'spawn_subagent' ? 'spawn' : name === 'message_subagent' ? 'message' : name === 'close_subagent' ? 'close' : undefined,
            };
            messages[idx].steps = [...curSteps, newDoneStep];
          } else {
            messages[idx].steps = curSteps.map(s => {
              if (s.kind === 'terminal_group' && s.subCommands) {
                const subIdx = s.subCommands.findIndex(sc => sc.id === id);
                if (subIdx >= 0) {
                  if (command) s.subCommands[subIdx].command = command;
                  s.subCommands[subIdx].content = content || error || '';
                  s.subCommands[subIdx].status = error ? 'error' : 'done';
                  const hasRunning = s.subCommands.some(sc => sc.status === 'running');
                  const hasError = s.subCommands.some(sc => sc.status === 'error');
                  s.status = hasRunning ? 'running' : (hasError ? 'error' : 'done');
                  s.title = `Terminal · ${s.subCommands.length} commands`;
                  return s;
                }
              }

              if (s.id !== id) return s;

              const meta = buildCompletedMeta(s);
              return {
                ...s,
                title: meta.finalTitle,
                description: meta.resolvedDesc,
                detail: path || command || process_id || pattern || query || s.detail,
                fileName: meta.updatedFileName,
                fileDir: meta.updatedFileDir,
                linesDelta: meta.linesCount ?? lines_added ?? s.liveLines ?? 0,
                liveLines: undefined,
                linesAdded: lines_added !== undefined ? lines_added : s.linesAdded,
                linesRemoved: lines_removed !== undefined ? lines_removed : s.linesRemoved,
                startLine: start_line,
                diffEntries: diff_entries,
                todos: Array.isArray(todos) ? (todos as TodoItem[]) : s.todos,
                content: content || error || '',
                fileContent: file_content || content || s.fileContent || '',
                status: (error ? 'error' : 'done') as CodeStep['status'],
                error: error || undefined,
                durationMs: Date.now() - s.timestamp,
                questionText: name === 'ask_user' ? (e.payload.question || s.questionText) : s.questionText,
                questionSkipped: name === 'ask_user' ? Boolean(e.payload.skipped) : s.questionSkipped,
                answerText: name === 'ask_user' ? (e.payload.answer || undefined) : s.answerText,
                subagentId: e.payload.subagent_id || s.subagentId,
                subagentName: e.payload.subagent_name || s.subagentName,
                subagentSlug: e.payload.slug || s.subagentSlug,
              };
            });
          }

          if (isGenerating && activeTurnId === assistantId && !hasRunningTerminalStep(messages[idx])) {
            liveWorking = true;
          }
          openSteps[assistantId] = true;
          messages = [...messages];
          scrollToBottom(false);
        })
      );

      activeListeners.push(
        await listen<{ todos?: TodoItem[] }>('stream-todo-update', e => {
          const p: any = e.payload;
          if (p?.is_subagent_stream) return;
          if (p?.mode && p.mode !== 'code') return;
          if (p?.client_stream_id && p.client_stream_id !== assistantId) return;
          const idx = messages.findIndex(m => m.id === assistantId);
          if (idx >= 0 && Array.isArray(p?.todos)) {
            messages[idx].todos = p.todos as TodoItem[];
            if (planExpandedByMsg[assistantId] === undefined) {
              planExpandedByMsg = { ...planExpandedByMsg, [assistantId]: true };
            }
            if (planUpdatingTurnId === assistantId) planUpdatingTurnId = null;
            messages = [...messages];
            scrollToBottom(false);
          }
        })
      );

      activeListeners.push(
        await listen<{ content: string }>('stream-content-replace', e => {
          const p: any = e.payload;
          if (p?.is_subagent_stream) return;
          if (p?.mode && p.mode !== 'code') return;
          if (p?.client_stream_id && p.client_stream_id !== assistantId) return;
          pendingContentDelta = '';
          pendingContentActivity = false;
          flushStreamDeltas();
          const idx = messages.findIndex(m => m.id === assistantId);
          if (idx >= 0) {
            messages[idx].content = e.payload.content;
            messages = [...messages];
          }
        })
      );

      activeListeners.push(
        await listen<any>('stream-done', e => {
          const p: any = e.payload;
          if (p?.is_subagent_stream) return;
          if (p?.mode && p.mode !== 'code') return;
          if (p?.client_stream_id && p.client_stream_id !== assistantId) return;
          const idx = messages.findIndex(m => m.id === assistantId);
          if (idx >= 0 && p && typeof p.prompt_tokens === 'number') {
            messages[idx].stats = {
              model_name: p.model_name || '',
              total_time_ms: p.total_time_ms || 0,
              prompt_tokens: p.prompt_tokens || 0,
              completion_tokens: p.completion_tokens || 0,
              tokens_per_sec: p.tokens_per_sec || 0,
              ttft_ms: p.ttft_ms,
              cached_tokens: p.cached_tokens,
              cache_write_tokens: p.cache_write_tokens,
              cost_usd: p.cost_usd,
            };
            messages = [...messages];
          }
          flushStreamDeltas();
          doneResolve();
        })
      );
      activeListeners.push(
        await listen<any>('stream-round-usage', e => {
          const p = e.payload;
          if (p?.mode && p.mode !== 'code') return;
          if (p?.client_stream_id && p.client_stream_id !== assistantId) return;
          if (typeof p?.prompt_tokens === 'number') liveRoundPromptTokens = p.prompt_tokens;
          if (typeof p?.cached_tokens === 'number') liveRoundCachedTokens = p.cached_tokens;
          if (typeof p?.tool_output_tokens === 'number') liveToolOutputTokens = p.tool_output_tokens;
          if (typeof p?.tool_call_tokens === 'number') liveToolCallTokens = p.tool_call_tokens;
        })
      );
      activeListeners.push(
        await listen<{ id: number; message: string }>('stream-error', e => {
          const p: any = e.payload;
          if (p?.is_subagent_stream) return;
          if (p?.mode && p.mode !== 'code') return;
          if (p?.client_stream_id && p.client_stream_id !== assistantId) return;
          flushStreamDeltas();
          doneReject(new Error(e.payload.message));
        })
      );

      const userTurnsCount = messages.filter(m => m.role === 'user').length;
      const curCodeSessId = ensureActiveCodeSession(activePath);
      const curCodeSess = get(activeCodeSession);
      const curCodeProj = findUserProject(curCodeSess?.projectId ?? get(activeCodeProjectId));
      const curCodeTitle = curCodeSess?.title && curCodeSess.title !== 'New Chat' ? curCodeSess.title : null;
      const thinkingParams = getThinkingRequestParams($cloudModel || null, $engine.running ? $engine.running_model : null);
      await invoke('stream_generate', {
        messages: historyPayload,
        projectRoot: activePath,
        project_root: activePath,
        cloudModel: $cloudModel || null,
        cloud_model: $cloudModel || null,
        mode: 'code',
        clientStreamId: assistantId,
        client_stream_id: assistantId,
        resetSlot: userTurnsCount <= 1,
        reset_slot: userTurnsCount <= 1,
        projectName: curCodeProj?.name ?? null,
        project_name: curCodeProj?.name ?? null,
        projectInstructions: curCodeProj?.instructions || null,
        project_instructions: curCodeProj?.instructions || null,
        chatTitle: curCodeTitle,
        chat_title: curCodeTitle,
        thinkingEnabled: thinkingParams.thinkingEnabled,
        thinking_enabled: thinkingParams.thinkingEnabled,
        thinkingEffort: thinkingParams.thinkingEffort,
        thinking_effort: thinkingParams.thinkingEffort,
        thinkingBudget: thinkingParams.thinkingBudget,
        thinking_budget: thinkingParams.thinkingBudget,
      });

      await donePromise;
    } catch (err: any) {
      flushStreamDeltas();
      const errText = String(err?.message || err || 'Generation failed.');
      const isCancelled = errText.toLowerCase().includes('cancelled');
      if (!isCancelled) {
        showNotchFromError(errText, 'chat', { tag: 'code-notice' });
      }
      const idx = messages.findIndex(m => m.id === assistantId);
      if (idx >= 0) {
        if (isCancelled) {
          messages[idx].wasStopped = true;
        } else {
          messages[idx].content += `\n\n**Error:** ${errText}`;
        }
        messages = [...messages];
      }
    } finally {
      cancelStreamFlush();
      liveToolHint = '';
      liveActivityLabel = '';
      liveWorking = false;
      activeAskUser = null;
      if (timerInterval) {
        clearInterval(timerInterval);
        timerInterval = null;
      }

      const idx = messages.findIndex(m => m.id === assistantId);
      if (idx >= 0) {
        messages[idx].durationSecs = activeTimerSecs;
        if (messages[idx].content && messages[idx].content.trim().length > 0) {
          openSteps[assistantId] = false;
        } else {
          openSteps[assistantId] = true;
        }
        if (messages[idx].steps) {
          messages[idx].steps = messages[idx].steps!.map(s => {
            if (s.kind === 'terminal_group' && s.subCommands) {
              s.subCommands = s.subCommands.map(sc =>
                sc.status === 'running' ? { ...sc, status: 'done' } : sc
              );
            }
            return s.status === 'running' ? { ...s, status: 'done' } : s;
          });
        }
        if (messages[idx].todos && messages[idx].todos!.some(t => t.status === 'in_progress')) {
          messages[idx].todos = messages[idx].todos!.map(t =>
            t.status === 'in_progress' ? { ...t, status: 'paused' } : t
          );
          messages = [...messages];
        }
        if (messages[idx].todos && messages[idx].todos!.length > 0 && planExpandedByMsg[assistantId]) {
          collapsePlanSmooth(assistantId);
        }
      }
      if (planUpdatingTurnId === assistantId) planUpdatingTurnId = null;
      isGenerating = false;
      activeTurnId = null;
      setTimeout(() => {
        if (glyphVisibleTurn === assistantId) glyphVisibleTurn = null;
      }, 440);
      activeListeners.forEach(u => u());
      activeListeners = [];
      const doneSessId = ensureActiveCodeSession(activePath);
      saveCodeSessionMessages(doneSessId, messages, activePath);
      const doneSess = get(activeCodeSession);
      if (doneSess && (!doneSess.title || doneSess.title === 'New Chat')) {
        const firstUser = messages.find(m => m.role === 'user');
        const firstAsst = messages.find(m => m.role === 'assistant');
        if (firstUser && firstAsst && (firstAsst.content.trim().length > 0 || (firstAsst.steps?.length ?? 0) > 0)) {
          void autoGenerateCodeTitle(doneSessId, firstUser.content, firstAsst.content || 'Coding task');
        }
      }
      scrollToBottom(true);
    }
  }

  async function autoGenerateCodeTitle(sessionId: string, userText: string, assistantText: string) {
    if (get(appConfig).auto_generate_titles === false) {
      renameCodeSession(sessionId, deriveTitle(userText) || 'Code Session');
      return;
    }

    chatTitling.update(s => ({ ...s, [sessionId]: { stage: 'generating' } }));
    const sysMsg = {
      id: 'title-gen-sys',
      role: 'system',
      content: 'You are a concise title generator. Given a user message and assistant reply, output ONLY a short, descriptive title (2-5 words, max 32 chars) in the same language as the user message. No quotes, no punctuation at the end, no explanations.',
      timestamp: Date.now(),
    };
    const userTurn = {
      id: 'title-gen-u',
      role: 'user',
      content: userText.slice(0, 500),
      timestamp: Date.now(),
    };
    const asstTurn = {
      id: 'title-gen-a',
      role: 'assistant',
      content: assistantText.slice(0, 500),
      timestamp: Date.now(),
    };
    const finalPrompt = {
      id: 'title-gen-ask',
      role: 'user',
      content: 'Generate a short title (2-5 words) for this chat. Output title only:',
      timestamp: Date.now(),
    };
    let title = '';
    try {
      const { invoke } = await import('@tauri-apps/api/core');
      const cm = ($cloudModel || '').trim();
      const provider = cm.startsWith('groq:')
        ? 'groq'
        : cm.startsWith('gemini:')
          ? 'gemini'
          : cm
            ? 'openrouter'
            : undefined;
      const res = await invoke<string>('generate_chat_title', {
        messages: [sysMsg, userTurn, asstTurn, finalPrompt],
        provider,
        cloudModel: cm || undefined,
        cloud_model: cm || undefined,
      });
      if (res && res.trim()) {
        title = res.trim().replace(/^["'«»“]+|["'«»”]+$/g, '').replace(/^[Tt]opic:\s*|^[Tt]itle:\s*/i, '').trim();
      }
    } catch {}
    if (!title || title.length < 2) {
      const cleanUserText = userText.replace(/<slash_skill\b[^>]*>[\s\S]*?<\/slash_skill>/gi, '').replace(/\s+/g, ' ').trim();
      title = cleanUserText.slice(0, 28) || 'Code Session';
    }
    if (title.length > 34) {
      title = title.slice(0, 32).trim() + '...';
    }
    chatTitling.update(s => ({ ...s, [sessionId]: { stage: 'revealing', title } }));
    setTimeout(() => {
      renameCodeSession(sessionId, title);
      chatTitling.update(s => {
        const next = { ...s };
        delete next[sessionId];
        return next;
      });
    }, Math.max(500, title.length * 40 + 280));
  }

  let lastSyncedResetNonce = -1;
  let hydratingSession = false;
  let sessionViewKey = $state(0);

  function sessionSwitchIn(_node: HTMLElement, { duration = 340 } = {}) {
    return {
      duration,
      easing: (t: number) => 1 - Math.pow(1 - t, 3.2),
      css: (t: number) =>
        `opacity: ${t}; transform: translateY(${(1 - t) * 10}px) scale(${0.992 + 0.008 * t}); filter: blur(${(1 - t) * 5}px);`,
    };
  }

  $effect(() => {
    const nonce = $codeSessionResetNonce;
    const sess = $activeCodeSession;
    if (nonce === lastSyncedResetNonce) return;
    lastSyncedResetNonce = nonce;
    sessionViewKey += 1;
    hydratingSession = true;
    messages = sess ? JSON.parse(JSON.stringify(sess.messages)) : [];
    if (sess?.workspacePath && sess.workspacePath !== activePath) {
      activePath = sess.workspacePath;
      activeProjectRoot.set(activePath);
      try {
        if (activePath) localStorage.setItem(ACTIVE_KEY, activePath);
      } catch {}
    }
    openSteps = {};
    expandedStepIds = {};
    expandedGroupIds = {};
    selectionAsk = null;
    hydratingSession = false;
    requestAnimationFrame(() => scrollToBottom(false));
  });

  $effect(() => {
    const msgs = messages;
    const wp = activePath;
    if (hydratingSession || isGenerating) return;
    if (msgs.length > 0 || $activeCodeSessionId) {
      const sid = ensureActiveCodeSession(wp);
      saveCodeSessionMessages(sid, msgs, wp);
    }
  });

  async function stopGeneration() {
    try {
      const { invoke } = await import('@tauri-apps/api/core');
      await invoke('cancel_generate', {});
    } catch {}
    activeAskUser = null;
    isGenerating = false;
    generatingSessionId = null;
    if (timerInterval) {
      clearInterval(timerInterval);
      timerInterval = null;
    }
  }

  onMount(() => {
    void initSubagentListeners();
    void initFlockListener();
    void refreshSkills(activePath);
    loadProjects();
    void loadWorkspacePaths();
    requestAnimationFrame(() => composerEl?.focus());
    initHeroPhrases();
  });

  $effect(() => {
    void refreshSkills(activePath);
  });

  onDestroy(() => {
    timers.forEach(clearTimeout);
    cancelSmoothScroll();
    if (arrowReturnTimer) clearTimeout(arrowReturnTimer);
    if (leavingPhraseTimer) clearTimeout(leavingPhraseTimer);
    if (phraseExitTimer) clearTimeout(phraseExitTimer);
    if (scrollBtnTimer0) clearTimeout(scrollBtnTimer0);
    if (scrollBtnTimer1) clearTimeout(scrollBtnTimer1);
    if (heroPhraseTimer) clearInterval(heroPhraseTimer);
    if (timerInterval) clearInterval(timerInterval);
    dictation.destroy();
    if (!isGenerating) {
      activeListeners.forEach(u => u());
      activeListeners = [];
    }
  });

  $effect(() => {
    const el = messagesEl;
    if (!el) return;
    const onManualScroll = () => cancelSmoothScroll();
    el.addEventListener('wheel', onManualScroll, { passive: true });
    el.addEventListener('touchstart', onManualScroll, { passive: true });
    const ro = new ResizeObserver(() => updateScrollBottomState());
    ro.observe(el);
    updateScrollBottomState();
    return () => {
      el.removeEventListener('wheel', onManualScroll);
      el.removeEventListener('touchstart', onManualScroll);
      ro.disconnect();
    };
  });
</script>

<svelte:window
  onclick={(e) => {
    closePicker();
    const target = e.target as HTMLElement | null;
    if (mentionOpen && !target?.closest('.mention-popover') && !target?.closest('.composer-editor')) {
      mentionOpen = false;
      activeMentionRange = null;
    }
    if (dictation.popoverOpen) {
      if (!target?.closest('[data-stt-popover="true"]') && !target?.closest('.mic-btn')) {
        dictation.closePopover();
      }
    }
  }}
  onkeydown={e => {
    if (e.key === 'Escape') {
      closePicker();
      if (dictation.popoverOpen) dictation.closePopover();
      if (dictation.state === 'listening') void dictation.stopAndFinalize();
      else if (dictation.state === 'loading') dictation.abortAndFlush();
    }
  }}
/>

<div class="code-container" bind:this={codeContainerEl}>
  {#if selectionAsk}
    <div
      class="selection-ask-pill"
      style="top:{selectionAsk.top}px; left:{selectionAsk.left}px;"
      role="toolbar"
      aria-label="Selection actions"
    >
      <button
        type="button"
        class="selection-ask-btn"
        onmousedown={(e) => { e.preventDefault(); triggerAskFromSelection(); }}
      >
        <span class="ask-icon">❝</span>
        <span>Ask</span>
      </button>
      <span class="selection-ask-sep" aria-hidden="true"></span>
      <button
        type="button"
        class="selection-ask-btn"
        onmousedown={(e) => { e.preventDefault(); triggerSideQuestionFromSelection(); }}
        title="Ask in a separate side panel"
      >
        <span>Side Question</span>
      </button>
    </div>
  {/if}
  {#snippet mentionPopoverView()}
    {#if slashOpen && filteredSlashActions.length > 0}
      <div class="mention-popover slash-popover" role="listbox" aria-label="Slash commands">
        <div class="mention-group-label">Actions</div>
        {#each filteredSlashActions as act, sIdx (act.id)}
          <button
            type="button"
            class="mention-row slash-row"
            class:active={sIdx === slashActiveIdx}
            onmouseenter={() => (slashActiveIdx = sIdx)}
            onmousedown={(e) => {
              e.preventDefault();
              selectSlashAction(act);
            }}
            role="option"
            aria-selected={sIdx === slashActiveIdx}
          >
            <span class="mention-icon">{@html slashIconSvg(act.icon)}</span>
            <span class="slash-name">{act.name}</span>
            <span class="slash-desc">{act.description}</span>
          </button>
        {/each}
      </div>
    {:else if mentionOpen && groupedMentions.flat.length > 0}
      <div class="mention-popover" bind:this={mentionPopoverEl} role="listbox" aria-label="Mention file">
        {#if groupedMentions.recent.length > 0}
          <div class="mention-group-label">Recently opened</div>
          {#each groupedMentions.recent as item, rIdx (item.path)}
            <button
              type="button"
              class="mention-row"
              class:active={rIdx === mentionActiveIdx}
              data-mention-idx={rIdx}
              onmouseenter={() => (mentionActiveIdx = rIdx)}
              onmousedown={(e) => {
                e.preventDefault();
                selectMentionFile(item);
              }}
              role="option"
              aria-selected={rIdx === mentionActiveIdx}
            >
              <span class="mention-icon"><FileTypeIcon fileName={item.name} class="w-3.5 h-3.5" /></span>
              <span class="mention-name">
                {#each highlightMatchSegments(item.name, mentionQuery) as seg}
                  <span class:hit={seg.hit}>{seg.text}</span>
                {/each}
              </span>
              {#if item.dir && item.dir !== '.'}
                <span class="mention-dir">{item.dir}</span>
              {/if}
            </button>
          {/each}
        {/if}

        {#if groupedMentions.files.length > 0}
          <div class="mention-group-label">Files</div>
          {#each groupedMentions.files as item, fIdx (item.path)}
            {@const flatIdx = groupedMentions.recent.length + fIdx}
            <button
              type="button"
              class="mention-row"
              class:active={flatIdx === mentionActiveIdx}
              data-mention-idx={flatIdx}
              onmouseenter={() => (mentionActiveIdx = flatIdx)}
              onmousedown={(e) => {
                e.preventDefault();
                selectMentionFile(item);
              }}
              role="option"
              aria-selected={flatIdx === mentionActiveIdx}
            >
              <span class="mention-icon"><FileTypeIcon fileName={item.name} class="w-3.5 h-3.5" /></span>
              <span class="mention-name">
                {#each highlightMatchSegments(item.name, mentionQuery) as seg}
                  <span class:hit={seg.hit}>{seg.text}</span>
                {/each}
              </span>
              {#if item.dir && item.dir !== '.'}
                <span class="mention-dir">{item.dir}</span>
              {/if}
            </button>
          {/each}
        {/if}
      </div>
    {/if}
  {/snippet}
  <input
    type="file"
    accept={ALL_ACCEPT_EXTS}
    multiple
    style="display: none"
    bind:this={fileInputEl}
    onchange={handleFileInputChange}
  />
  {#if leavingHeroPhrase}
    <div
      class="code-hero-phrase-container leaving-hero-phrase"
      style="top: {leavingHeroPhrase.top}px; left: {leavingHeroPhrase.left}px; width: {leavingHeroPhrase.width}px; min-height: {leavingHeroPhrase.height}px;"
      aria-hidden="true"
    >
      <div class="code-hero-phrase">
        {#each leavingHeroPhrase.chars as item (item.key)}
          <span class="hero-char-static">{item.ch === ' ' ? '\u00A0' : item.ch}</span>
        {/each}
      </div>
    </div>
  {/if}
  {#if leavingProjectLabel}
    <div
      class="code-project-wrap leaving-project-wrap"
      style="top: {leavingProjectLabel.top}px; left: {leavingProjectLabel.left}px; width: {leavingProjectLabel.width}px;"
      aria-hidden="true"
    >
      <div class="code-input-shelf">
        <span class="shelf-pill-text">
          <Icon name={leavingProjectLabel.hasProject ? 'folder' : 'folderOff'} size={17} />
          <span>{leavingProjectLabel.name}</span>
          <Icon name="chevron" size={13} />
        </span>
      </div>
    </div>
  {/if}
  {#if messages.length === 0}

    <div class="code-hero-centered">
      <div class="code-hero-phrase-container" class:exiting={phraseExiting} bind:this={heroPhraseContainerEl}>
        <div class="code-hero-phrase" aria-live="polite">
          {#each currentPhraseChars as item, idx (item.key)}
            <span
              class="hero-char"
              style="--char-idx: {idx}; --char-delay: {idx * 18}ms"
            >{item.ch === ' ' ? '\u00A0' : item.ch}</span>
          {/each}
        </div>
      </div>

      <div class="code-input-area">
        {@render mentionPopoverView()}
        <div class="input-pill zcode" bind:this={heroPillEl}>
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
                    in:fly={{ y: 8, duration: 240, easing: cubicOut }}
                    out:fade={{ duration: 120 }}
                    role="button"
                    tabindex="0"
                    onclick={() => void openMediaPreview(att)}
                    onkeydown={(e) => { if (e.key === 'Enter') void openMediaPreview(att); }}
                    title={att.name}
                  >
                    {#if att.kind === 'image' && mediaUrl}
                      <img src={mediaUrl} alt={att.name} draggable="false" />
                    {:else if att.kind === 'video' && mediaUrl}
                      <video src={mediaUrl} muted playsinline preload="metadata"></video>
                      <span class="media-play-badge"><Icon name="play" size={10} strokeWidth={2.2} /></span>
                    {:else}
                      <span class="attach-chip-icon"><Icon name={att.kind === 'video' ? 'video' : 'image'} size={15} /></span>
                    {/if}
                    <button
                      class="attach-tile-remove"
                      onclick={(e) => {
                        e.stopPropagation();
                        removeAttachment(att.id);
                      }}
                      aria-label="Remove {att.name}"
                      title="Remove"
                    >
                      <Icon name="close" size={10} strokeWidth={2.2} />
                    </button>
                  </div>
                {:else}
                  <div
                    class="attach-chip"
                    in:fly={{ y: 8, duration: 240, easing: cubicOut }}
                    out:fade={{ duration: 120 }}
                    role="button"
                    tabindex="0"
                    onclick={() => openAttachmentViewer(att)}
                    onkeydown={(e) => { if (e.key === 'Enter') openAttachmentViewer(att); }}
                    title={att.name}
                  >
                    <span class="attach-chip-icon">
                      {#if att.kind === 'audio'}
                        <Icon name="mic" size={13} strokeWidth={1.8} />
                      {:else}
                        <FileTypeIcon name={att.name} size={14} />
                      {/if}
                    </span>
                    <span class="attach-chip-name">{att.name}</span>
                    <button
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
          <div class="ta-wrap" bind:this={taWrapEl}>
            <div
              class="composer-editor"
              class:is-dictating={dictation.isOverlayActive}
              class:chip-selected={Boolean(selectedChipEl)}
              bind:this={composerEl}
              contenteditable="true"
              role="textbox"
              tabindex="0"
              aria-multiline="true"
              data-empty={isComposerEmpty ? 'true' : 'false'}
              data-placeholder="Ask anything, @ to mention..."
              onfocus={() => { if (dictation.visualPhase === 'settling') dictation.abortAndFlush(); }}
              onblur={() => { clearSelectedChip(); hideFileTooltip(); }}
              oninput={onComposerInput}
              onkeydown={handleComposerKeydown}
              onkeyup={onComposerKeyup}
              onmouseup={() => { void detectMentionAtCaret(); detectSlashAtCaret(); }}
              onmouseover={handleChipHoverIn}
              onmouseout={handleChipHoverOut}
              onpaste={handlePaste}
              onclick={e => {
                e.stopPropagation();
                const quoteEl = (e.target as HTMLElement | null)?.closest?.('[data-quote-id]') as HTMLElement | null;
                if (quoteEl) {
                  e.preventDefault();
                  const qid = quoteEl.getAttribute('data-quote-id');
                  if (qid) replayQuoteBeam(qid);
                  return;
                }
                clearSelectedChip();
                const chip = (e.target as HTMLElement | null)?.closest?.('.inline-mention') as HTMLElement | null;
                if (chip?.dataset.path) {
                  openFileFromChip(chip.dataset.path);
                }
                void detectMentionAtCaret();
              }}
            ></div>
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
                  totalTurnCachedTokens={lastCachedTokens}
                  totalTurnPromptTokens={lastPromptTokens}
                />
              {/if}
              <ThinkingControl
                cloudModel={$cloudModel}
                localModel={$engine.running ? $engine.running_model : null}
                disabled={isGenerating}
              />
              <MicButton
                state={dictation.state}
                disabled={isGenerating}
                onClick={() => dictation.handleMicClick(isGenerating)}
                onContextMenu={dictation.handleMicContextMenu}
              />
              <button
                class="icon-btn send"
                class:ready={isSendActive}
                class:generating={isGenerating}
                class:returning={arrowReturning}
                onclick={handleSendBtnClick}
                disabled={!isSendActive}
                aria-label={isGenerating ? 'Stop' : 'Send'}
              >
                <span class="send-morph">
                  <span class="morph-arrow" class:hidden={isGenerating}>
                    <ArrowPlaneMorph
                      direction="up"
                      launching={isGenerating}
                      returning={arrowReturning}
                      ready={isSendActive}
                      size={18}
                      strokeWidth={2.2}
                    />
                  </span>
                  <span class="morph-stop" class:visible={isGenerating}>
                    <span class="stop-shape"></span>
                  </span>
                </span>
              </button>
            </div>
          </div>
        </div>

        <div class="code-project-wrap" bind:this={heroProjectEl}>
          <div class="code-input-shelf">
            <button class="shelf-pill-text" onclick={openPicker} type="button" title="Choose project" aria-label="Choose project">
              <Icon name={activeProject ? 'folder' : 'folderOff'} size={17} />
              <span class="project-name-slot">
                {#key activeProject ? activeProject.path : '__none__'}
                  <span
                    class="project-name-text"
                    in:blur={{ amount: 5, duration: 420, delay: 230 }}
                    out:blur={{ amount: 5, duration: 220 }}
                  >
                    <span>{activeProject ? activeProject.name : 'No Project'}</span>
                    <Icon name="chevron" size={13} />
                  </span>
                {/key}
              </span>
            </button>
          </div>
        </div>
      </div>
    </div>
  {:else}

    <div
      class="code-conversation"
      class:ask-open={Boolean(activeAskUser)}
      class:fade-top={codeCanScrollTop}
      class:fade-bot={codeCanScrollBottom}
      bind:this={messagesEl}
      onscroll={() => { updateScrollBottomState(); hideFileTooltip(); selectionAsk = null; }}
      onmouseup={() => setTimeout(updateSelectionAsk, 0)}
      onmouseover={handleChipHoverIn}
      onmouseout={handleChipHoverOut}
      role="presentation"
    >
      {#key sessionViewKey}
        <div class="conversation-inner" bind:this={convInnerEl} in:sessionSwitchIn={{ duration: 340 }}>
        {#each quoteBeams as beam (beam.id)}
          <div
            class="quote-beam-highlight"
            style="top:{beam.top}px; left:{beam.left}px; width:{beam.width}px; height:{beam.height}px;"
          >
            <div class="quote-beam-track">
              <div class="quote-beam-ray"></div>
            </div>
          </div>
        {/each}
        {#each messages as msg (msg.id)}
          {#if msg.role === 'user'}
            <div class="code-user-row" data-msg-id={msg.id} class:hero-enter-user={heroEnterIds[msg.id] === 'user'}>
              {#if msg.images && msg.images.length > 0}
                <div class="code-user-images">
                  {#each msg.images as imgUrl}
                    <img class="code-user-thumb" src={imgUrl} alt="attachment" onclick={() => openImagePreview(imgUrl, 'image')} />
                  {/each}
                </div>
              {/if}
              <div class="code-user-pill">
                {#if msg.segments && msg.segments.length > 0}
                  {#each msg.segments as seg}
                    {#if seg.type === 'mention'}
                      <button
                        type="button"
                        class="user-inline-mention"
                        data-path={seg.path}
                        onclick={() => { hideFileTooltip(); openFileFromChip(seg.path); }}
                      >
                        <span class="im-icon"><FileTypeIcon fileName={seg.name} class="w-3.5 h-3.5" /></span>
                        <span class="im-name">{seg.name}</span>
                      </button>
                    {:else if seg.type === 'quote'}
                      <button
                        type="button"
                        class="user-inline-mention inline-quote"
                        data-quote-id={seg.id}
                        data-quote-text={seg.text}
                        onclick={() => { hideFileTooltip(); replayQuoteBeam(seg.id); }}
                      >
                        <span class="inline-quote-icon">❝</span>
                        <span class="im-name">{seg.text.replace(/\s+/g, ' ').trim().length > 34 ? seg.text.replace(/\s+/g, ' ').trim().slice(0, 34) + '…' : seg.text.replace(/\s+/g, ' ').trim()}</span>
                      </button>
                    {:else if seg.type === 'slash'}
                      <span class="user-inline-slash" data-slash-id={seg.id}>
                        <span class="is-ico">{@html slashIconSvg(seg.id)}</span>
                        <span class="is-name">{seg.name}</span>
                      </span>
                    {:else}
                      <span>{seg.text}</span>
                    {/if}
                  {/each}
                {:else}
                  {msg.content}
                {/if}
              </div>
            </div>
          {:else if msg.role === 'assistant'}
            <div class="code-assistant-row" class:hero-enter-asst={heroEnterIds[msg.id] === 'assistant'}>
              {#if (msg.steps && msg.steps.length > 0) || (msg.todos && msg.todos.length > 0) || (isGenerating && activeTurnId === msg.id)}
                <div class="working-header">
                  {#if glyphVisibleTurn === msg.id}
                    <span class="working-glyph-slot" class:exiting={!(isGenerating && activeTurnId === msg.id)}>
                      <WorkingGlyph size={18} />
                    </span>
                  {/if}
                  {#if isGenerating && activeTurnId === msg.id}
                    {@const activeActivityLabel = getActiveStatusLabel(msg)}
                    <button type="button" class="working-toggle-btn" onclick={() => toggleSteps(msg.id)}>
                      <span class="working-pill wave">
                        <span>Working for {fmtDuration(activeTimerSecs)}</span>
                      </span>
                      <span class="worked-chevron" class:open={openSteps[msg.id]}>
                        <Icon name="chevron" size={12} />
                      </span>
                    </button>
                    {#if activeAskUser}
                      <span class="working-sep" aria-hidden="true">·</span>
                      <WaitingInputGlyph label="Waiting for user input..." size={14} />
                    {:else if activeActivityLabel && activeActivityLabel !== 'Working'}
                      <span class="working-sep" aria-hidden="true">·</span>
                      {#key activeActivityLabel}
                        <span class="working-live-action">{activeActivityLabel}</span>
                      {/key}
                    {/if}
                  {:else}
                    <button type="button" class="worked-summary-btn" onclick={() => toggleSteps(msg.id)}>
                      <span>Worked for {fmtDuration(msg.durationSecs || 1)}</span>
                      <span class="worked-chevron" class:open={openSteps[msg.id]}>
                        <Icon name="chevron" size={12} />
                      </span>
                    </button>
                  {/if}

                  {#if msg.todos && msg.todos.length > 0 && !planExpandedByMsg[msg.id]}
                    {@const hDone = msg.todos.filter(t => t.status === 'completed').length}
                    {@const hSkip = msg.todos.filter(t => t.status === 'skipped').length}
                    {@const hActiveTotal = Math.max(1, msg.todos.length - hSkip)}
                    {@const hRatio = Math.min(1, hDone / hActiveTotal)}
                    <button type="button" class="header-plan-chip" onclick={() => toggleMsgPlan(msg.id)}>
                      <svg class="plan-mini-ring" width="13" height="13" viewBox="0 0 20 20" aria-hidden="true">
                        <circle cx="10" cy="10" r="7.5" fill="none" stroke="rgba(255,255,255,0.18)" stroke-width="2.2" />
                        <circle
                          class="plan-ring-fg"
                          cx="10"
                          cy="10"
                          r="7.5"
                          fill="none"
                          stroke="currentColor"
                          stroke-width="2.2"
                          stroke-linecap="round"
                          pathLength="100"
                          stroke-dasharray="100"
                          stroke-dashoffset={100 - Math.round(hRatio * 100)}
                          transform="rotate(-90 10 10)"
                        />
                      </svg>
                      <span>{hDone}/{hActiveTotal} steps{hSkip > 0 ? ` · ${hSkip} skipped` : ''}</span>
                    </button>
                  {/if}
                </div>

                {#if msg.todos && msg.todos.length > 0}
                  {@const doneCount = msg.todos.filter(t => t.status === 'completed').length}
                  {@const skipCount = msg.todos.filter(t => t.status === 'skipped').length}
                  {@const activeTotal = Math.max(1, msg.todos.length - skipCount)}
                  {@const ratio = Math.min(1, doneCount / activeTotal)}
                  {@const isPlanOpen = !!planExpandedByMsg[msg.id]}
                  {@const isPlanClosing = !!planClosingByMsg[msg.id]}

                  {#if isPlanOpen || isPlanClosing}
                    <div class="chat-plan-card" class:closing={isPlanClosing}>
                      <button
                        type="button"
                        class="chat-plan-card-head"
                        onclick={() => toggleMsgPlan(msg.id)}
                      >
                        <span class="plan-ring-wrap">
                          <svg width="14" height="14" viewBox="0 0 20 20" aria-hidden="true">
                            <circle cx="10" cy="10" r="7.5" fill="none" stroke="rgba(255,255,255,0.16)" stroke-width="2.2" />
                            <circle
                              class="plan-ring-fg"
                              cx="10"
                              cy="10"
                              r="7.5"
                              fill="none"
                              stroke="#ffffff"
                              stroke-width="2.2"
                              stroke-linecap="round"
                              pathLength="100"
                              stroke-dasharray="100"
                              stroke-dashoffset={100 - Math.round(ratio * 100)}
                              transform="rotate(-90 10 10)"
                            />
                          </svg>
                        </span>
                        <span class="chat-plan-card-title">Execution Plan</span>
                        <span class="plan-pill-count">{doneCount}/{activeTotal} steps{skipCount > 0 ? ` · ${skipCount} skipped` : ''}</span>
                        <span class="plan-pill-chev" class:open={!isPlanClosing}>
                          <Icon name="chevron" size={12} />
                        </span>
                      </button>

                      <div class="chat-plan-rows">
                        {#each msg.todos as item, idx (item.id || idx)}
                          <div
                            class="plan-row {item.status}"
                            class:closing={isPlanClosing}
                            style="--row-i: {idx}; --rev-i: {Math.max(0, msg.todos.length - 1 - idx)};"
                          >
                            <span class="plan-row-ico">
                              <svg class="pm-state pm-check-svg" class:visible={item.status === 'completed'} width="15" height="15" viewBox="0 0 18 18" fill="none" aria-hidden="true">
                                <circle class="pm-check-ring" cx="9" cy="9" r="6.75" stroke="currentColor" stroke-width="1.4" pathLength="100" />
                                <polyline class="pm-check-tick" points="6.1 9.2 8.2 11.3 12.2 7.0" stroke="currentColor" stroke-width="1.65" stroke-linecap="round" stroke-linejoin="round" pathLength="30" />
                              </svg>

                              <svg class="pm-state plan-morph-svg" class:visible={item.status === 'in_progress'} width="15" height="15" viewBox="0 0 18 18" aria-hidden="true">
                                <g class="pm-dots-group">
                                  <circle class="pm-dot d1" cx="4.5" cy="9" r="1.25" fill="currentColor" />
                                  <circle class="pm-dot d2" cx="9" cy="9" r="1.25" fill="currentColor" />
                                  <circle class="pm-dot d3" cx="13.5" cy="9" r="1.25" fill="currentColor" />
                                </g>
                                <g class="pm-arc-group">
                                  <circle class="pm-arc" cx="9" cy="9" r="5.6" fill="none" stroke="currentColor" stroke-width="1.65" stroke-linecap="round" pathLength="100" />
                                </g>
                              </svg>

                              <svg class="pm-state pm-pause-svg" class:visible={item.status === 'paused'} width="14" height="14" viewBox="0 0 18 18" fill="none" aria-hidden="true">
                                <line x1="7" y1="5.2" x2="7" y2="12.8" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" />
                                <line x1="11" y1="5.2" x2="11" y2="12.8" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" />
                              </svg>

                              <svg class="pm-state pm-skip-svg" class:visible={item.status === 'skipped'} width="14" height="14" viewBox="0 0 18 18" fill="none" aria-hidden="true">
                                <circle class="pm-skip-ring" cx="9" cy="9" r="6" stroke="currentColor" stroke-width="1.4" stroke-dasharray="2.4 2.4" />
                              </svg>

                              <svg class="pm-state pm-pending-svg" class:visible={item.status === 'pending'} width="14" height="14" viewBox="0 0 18 18" fill="none" aria-hidden="true">
                                <circle class="pm-pending-ring" cx="9" cy="9" r="6" stroke="currentColor" stroke-width="1.5" pathLength="100" />
                              </svg>
                            </span>

                            <span class="plan-row-text-wrap">
                              <span class="plan-row-text">{item.content}</span>
                            </span>
                          </div>
                        {/each}
                      </div>
                    </div>
                  {/if}
                {/if}

                {#snippet stepDetailBody(step: CodeStep)}
                  {#if step.status === 'error' && (step.error || step.content) && step.kind !== 'command' && step.kind !== 'terminal_group'}
                    <pre class="step-error-pre" transition:slide={{ duration: 180 }}>{step.error || step.content}</pre>
                  {:else if step.kind === 'reasoning'}
                    <div class="think-body open">
                      <div class="think-clip">
                        <div class="think-scroll">
                          <Markdown
                            source={step.isStreaming ? prepareStreamingSource(step.content ?? '') : (step.content ?? '')}
                            streaming={!!step.isStreaming}
                          />
                        </div>
                      </div>
                    </div>
                  {:else if step.kind === 'edit' && step.diffEntries && step.diffEntries.length > 0}
                    <div class="diff-smart-wrap" transition:slide={{ duration: 200, easing: cubicOut }}>
                      <SmartDiffViewer
                        filePath={step.fileName || step.detail || 'file'}
                        diffEntries={step.diffEntries}
                        fileContent={step.fileContent}
                        linesAdded={step.linesAdded}
                        linesRemoved={step.linesRemoved}
                        compact={true}
                        maxHeight="380px"
                      />
                    </div>
                  {:else if step.kind === 'read' && step.title?.startsWith('Loaded ')}
                    <div class="step-native-card" transition:slide={{ duration: 200, easing: cubicOut }}>
                      <Markdown source={step.fileContent || step.content || ''} />
                    </div>
                  {:else if step.kind === 'write' || step.kind === 'edit' || step.kind === 'read'}
                    <div class="code-panel" transition:slide={{ duration: 200, easing: cubicOut }}>
                      <div class="code-scroll">
                        {#each getCodeLines(step) as line, idx}
                          <div class="code-line-row">
                            <span class="code-num">{idx + 1}</span>
                            <span class="code-text">{line}</span>
                          </div>
                        {/each}
                      </div>
                    </div>
                  {:else if step.kind === 'terminal_group'}
                    <div class="cmd-panel" transition:slide={{ duration: 200, easing: cubicOut }}>
                      {#if step.subCommands && step.subCommands.length > 0}
                        {#each step.subCommands as sub (sub.id)}
                          <div class="sub-cmd-row">
                            <div class="cmd-run-text">> {sub.command || 'preparing command...'}</div>
                            {#if sub.content}
                              <pre class="cmd-output-pre" use:stickPre={sub.status === 'running'}>{sub.content}</pre>
                            {/if}
                          </div>
                        {/each}
                      {:else}
                        <div class="cmd-run-text">> {step.detail}</div>
                        <pre class="cmd-output-pre" use:stickPre={step.status === 'running'}>{step.content}</pre>
                      {/if}
                    </div>
                  {:else if step.kind === 'activity'}
                    <div class="cmd-panel" transition:slide={{ duration: 200, easing: cubicOut }}>
                      {#if step.todos && step.todos.length > 0}
                        <div class="todo-list-view">
                          {#each step.todos as td (td.id)}
                            <div class="todo-row" class:done={td.status === 'completed'} class:active={td.status === 'in_progress'}>
                              <span class="todo-mark">
                                {#if td.status === 'completed'}✓{:else if td.status === 'in_progress'}→{:else}○{/if}
                              </span>
                              <span class="todo-text">{td.content}</span>
                            </div>
                          {/each}
                        </div>
                      {:else}
                        <pre class="cmd-output-pre">{step.content || step.detail}</pre>
                      {/if}
                    </div>
                  {:else if step.kind === 'command'}
                    <div class="cmd-panel" transition:slide={{ duration: 200, easing: cubicOut }}>
                      <div class="cmd-run-text">> {step.detail || 'preparing command...'}</div>
                      <div class="cmd-output-label">OUTPUT</div>
                      <pre class="cmd-output-pre" use:stickPre={step.status === 'running'}>{step.content || (step.status === 'running' ? 'Running...' : '')}</pre>
                    </div>
                  {:else if step.kind === 'search'}
                    <div class="search-panel" transition:slide={{ duration: 200, easing: cubicOut }}>
                      <pre class="search-output-pre">{step.content || step.detail}</pre>
                    </div>
                  {:else if step.kind === 'question'}
                    <div class="question-detail-card" transition:slide={{ duration: 200, easing: cubicOut }}>
                      <div class="q-detail-row">
                        <span class="q-detail-k">Question</span>
                        <span class="q-detail-v">{step.questionText || step.title}</span>
                      </div>
                      <div class="q-detail-row">
                        <span class="q-detail-k">Answer</span>
                        <span class="q-detail-v" class:muted={step.questionSkipped}>
                          {step.questionSkipped ? 'Skipped by user' : (step.answerText || '—')}
                        </span>
                      </div>
                    </div>
                  {:else if step.kind === 'subagent'}
                    <div class="subagent-detail-card" transition:slide={{ duration: 200, easing: cubicOut }}>
                      <Markdown
                        source={step.content ?? ''}
                        enableFileChips={true}
                        knownFiles={knownFilePaths}
                        onOpenFile={(p, line) => openFileFromChip(p, line)}
                      />
                    </div>
                  {:else if step.content}
                    <pre class="step-generic-pre" transition:slide={{ duration: 180 }}>{step.content}</pre>
                  {/if}
                {/snippet}

                {#if openSteps[msg.id]}
                  <div class="steps-container steps-fade-scroll" use:edgeFadeMask transition:slide={{ duration: 220, easing: cubicOut }}>
                    {#each groupStepsForDisplay(msg.steps || []) as entry (entry.type === 'single' ? entry.step.id : entry.id)}
                      {#if entry.type === 'group'}
                        <div class="step-group">
                          <button
                            class="step-row"
                            class:running={entry.running}
                            onclick={() => toggleGroup(entry.id)}
                            aria-expanded={!!expandedGroupIds[entry.id]}
                          >
                            <span class="step-icon" class:active-tool={entry.running}>
                              {#if entry.groupKind === 'search'}
                                <span class="search-icon-wrap" class:is-active={entry.running}>
                                  <Icon name="search" size={13} strokeWidth={1.7} />
                                </span>
                              {:else if entry.groupKind === 'explore'}
                                <span class="folder-icon-wrap" class:is-active={entry.running}>
                                  <Icon name="folder" size={13} strokeWidth={1.7} />
                                </span>
                              {:else}
                                <span class="file-icon-wrap" class:is-active={entry.running}>
                                  <Icon name="file" size={13} strokeWidth={1.7} />
                                </span>
                              {/if}
                            </span>

                            <div class="step-content-row">
                              {#key entry.running}
                                <div class="step-state-morph">
                                  {#if entry.running}
                                    <span class="step-plain-title wave">{entry.label}</span>
                                  {:else}
                                    <span class="step-plain-title">{entry.label}</span>
                                  {/if}
                                </div>
                              {/key}
                            </div>

                            <span class="step-chevron" class:open={expandedGroupIds[entry.id]}>
                              <Icon name="chevron" size={12} />
                            </span>
                          </button>

                          {#if expandedGroupIds[entry.id]}
                            <div class="step-group-drawer" transition:slide={{ duration: 220, easing: cubicOut }}>
                              <div class="step-group-items">
                                {#each entry.steps as subStep, sIdx (subStep.id)}
                                  <div class="step-group-item" style="--item-idx: {sIdx}">
                                    <button
                                      class="step-row"
                                      class:running={subStep.status === 'running'}
                                      class:has-error={subStep.status === 'error'}
                                      class:non-expandable={!isStepExpandable(subStep)}
                                      onclick={() => isStepExpandable(subStep) && toggleStepDetail(subStep.id)}
                                    >
                                      <span class="step-icon" class:active-tool={subStep.status === 'running'}>
                                        {#if subStep.kind === 'search'}
                                          <span class="search-icon-wrap" class:is-active={subStep.status === 'running'}>
                                            <Icon name="search" size={13} strokeWidth={1.7} />
                                          </span>
                                        {:else if subStep.kind === 'list_dir'}
                                          <span class="folder-icon-wrap" class:is-active={subStep.status === 'running'}>
                                            <Icon name="folder" size={13} strokeWidth={1.7} />
                                          </span>
                                        {:else}
                                          <span class="file-icon-wrap" class:is-active={subStep.status === 'running'}>
                                            <Icon name="file" size={13} strokeWidth={1.7} />
                                          </span>
                                        {/if}
                                      </span>

                                      <div class="step-content-row">
                                        {#key subStep.status === 'running'}
                                          <div class="step-state-morph">
                                            {#if subStep.status === 'running'}
                                              <span class="step-plain-title wave">
                                                {#if subStep.kind === 'read'}
                                                  {subStep.fileName ? `Reading ${subStep.fileName}` : 'Reading file...'}
                                                {:else}
                                                  {subStep.title || (subStep.kind === 'search' ? 'Searching...' : 'Listing files...')}
                                                {/if}
                                              </span>
                                            {:else}
                                              <span class="step-plain-title">{subStep.title}</span>
                                              {#if subStep.status === 'error'}
                                                <span class="step-error-badge">Blocked</span>
                                              {/if}
                                            {/if}
                                          </div>
                                        {/key}
                                      </div>

                                      {#if isStepExpandable(subStep)}
                                        <span class="step-chevron" class:open={expandedStepIds[subStep.id]}>
                                          <Icon name="chevron" size={12} />
                                        </span>
                                      {/if}
                                    </button>

                                    {#if expandedStepIds[subStep.id] && isStepExpandable(subStep)}
                                      {@render stepDetailBody(subStep)}
                                    {/if}
                                  </div>
                                {/each}
                              </div>
                            </div>
                          {/if}
                        </div>
                      {:else}
                        {@const step = entry.step}
                        {#if step.kind === 'commentary'}
                          <div class="step-inter-text">
                            <Markdown source={step.content ?? ''} />
                          </div>
                        {:else}
                          <div class="step-wrapper">
                            <button
                              class="step-row"
                              class:running={step.status === 'running'}
                              class:has-error={step.status === 'error'}
                              class:non-expandable={!isStepExpandable(step) && !(step.kind === 'skill' && step.content)}
                              onclick={() => {
                                if (step.kind === 'skill') {
                                  if (step.content) {
                                    const sName = step.skillName || (step.title?.startsWith('Loaded /') ? step.title.slice('Loaded /'.length) : step.title?.startsWith('Loaded ') ? step.title.slice('Loaded '.length) : 'skill');
                                    openMarkdownTab(
                                      `skill:${sName}`,
                                      `/${sName}`,
                                      step.content,
                                      sName === 'flock' ? 'flock' : 'skill',
                                    );
                                  }
                                  return;
                                }
                                if (isStepExpandable(step)) toggleStepDetail(step.id);
                              }}
                            >
                              <span class="step-icon" class:active-tool={step.status === 'running'}>
                                {#if step.kind === 'flock' || (step.kind === 'skill' && (step.skillName === 'flock' || step.title === 'Loaded /flock'))}
                                  <FlockGlyph live={step.status === 'running'} size={13} />
                                {:else if step.kind === 'skill'}
                                  {@const skillKey = step.skillName || (step.title?.startsWith('Loaded /') ? step.title.slice('Loaded /'.length) : 'skill')}
                                  {@html slashIconSvg(skillKey)}
                                {:else if step.kind === 'reasoning'}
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
                                    class:is-active={step.status === 'running'}
                                    aria-hidden="true"
                                  >
                                    <defs>
                                      <clipPath id="bulb-clip-{step.id.replace(/[^a-zA-Z0-9_-]/g, '_')}">
                                        <path d="M12 3a6.5 6.5 0 0 0-3.7 11.8c.7.5 1.2 1.3 1.2 2.2h5c0-.9.5-1.7 1.2-2.2A6.5 6.5 0 0 0 12 3z" />
                                      </clipPath>
                                    </defs>
                                    <path d="M9 18h6" />
                                    <path d="M10 21h4" />
                                    <path d="M12 3a6.5 6.5 0 0 0-3.7 11.8c.7.5 1.2 1.3 1.2 2.2h5c0-.9.5-1.7 1.2-2.2A6.5 6.5 0 0 0 12 3z" />
                                    {#if step.status === 'running'}
                                      <g clip-path="url(#bulb-clip-{step.id.replace(/[^a-zA-Z0-9_-]/g, '_')})">
                                        <rect class="bulb-liquid" x="2" y="2" width="20" height="20" />
                                      </g>
                                    {/if}
                                  </svg>
                                {:else if step.kind === 'read'}
                                  <span class="file-icon-wrap" class:is-active={step.status === 'running'}>
                                    <Icon name="file" size={13} strokeWidth={1.7} />
                                  </span>
                                {:else if step.kind === 'write' || step.kind === 'edit'}
                                  <span class="pencil-icon-wrap" class:is-active={step.status === 'running'}>
                                    <Icon name="pencil" size={13} strokeWidth={1.7} />
                                  </span>
                                {:else if step.kind === 'terminal_group' || step.kind === 'command'}
                                  <span class="terminal-icon-wrap" class:is-active={step.status === 'running'}>
                                    <Icon name="terminal" size={13} strokeWidth={1.7} />
                                  </span>
                                {:else if step.kind === 'activity'}
                                  <span class="activity-icon-wrap" class:is-active={step.status === 'running'}>
                                    <Icon name="browser" size={13} strokeWidth={1.7} />
                                  </span>
                                {:else if step.kind === 'list_dir'}
                                  <span class="folder-icon-wrap" class:is-active={step.status === 'running'}>
                                    <Icon name="folder" size={13} strokeWidth={1.7} />
                                  </span>
                                {:else if step.kind === 'search'}
                                  <span class="search-icon-wrap" class:is-active={step.status === 'running'}>
                                    <Icon name="search" size={13} strokeWidth={1.7} />
                                  </span>
                                {:else if step.kind === 'question'}
                                  <span class="question-icon-wrap" class:is-active={step.status === 'running'}>
                                    <svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
                                      <path d="M21 11.5a8.38 8.38 0 0 1-.9 3.8 8.5 8.5 0 0 1-7.6 4.7 8.38 8.38 0 0 1-3.8-.9L3 21l1.9-5.7a8.38 8.38 0 0 1-.9-3.8 8.5 8.5 0 0 1 4.7-7.6 8.38 8.38 0 0 1 3.8-.9h.5a8.48 8.48 0 0 1 8 8v.5z" />
                                      <path d="M9.75 9.25a2.35 2.35 0 0 1 4.45.8c0 1.45-2.2 2.05-2.2 2.05" />
                                      <circle cx="12" cy="15.2" r="0.7" fill="currentColor" stroke="none" />
                                    </svg>
                                  </span>
                                {:else if step.kind === 'subagent'}
                                  {@const subRec = step.subagentId ? $subagentsStore[step.subagentId] : undefined}
                                  <SubagentGlyph status={step.status === 'running' ? 'running' : (step.subagentAction === 'close' ? 'completed' : (subRec?.status ?? 'idle'))} size={14} />
                                {/if}
                              </span>

                              <div class="step-content-row">
                                {#if step.kind === 'reasoning'}
                                  <span class="step-plain-title" class:wave={step.status === 'running'}>
                                    {step.title}
                                  </span>
                                {:else}
                                  {#key step.status === 'running'}
                                    <div class="step-state-morph">
                                      {#if step.status === 'running'}
                                        {#if step.kind === 'terminal_group' || step.kind === 'command'}
                                          {@const activeCmdText = step.kind === 'terminal_group'
                                            ? ((step.subCommands?.filter(sc => sc.status === 'running').pop()?.command) || step.detail || '')
                                            : (step.detail || '')}
                                          {#if step.kind === 'terminal_group' && step.subCommands && step.subCommands.length > 1}
                                            <span class="step-plain-title wave">
                                              {activeCmdText ? `Terminal · ${step.subCommands.length} commands · ${activeCmdText}` : `Terminal · ${step.subCommands.length} commands`}
                                            </span>
                                          {:else if step.title.startsWith('Process logs') || step.title.startsWith('Stop process')}
                                            <span class="step-plain-title wave">{step.title}</span>
                                          {:else if step.description}
                                            <span class="step-plain-title wave">{formatCmdDescription(step.description, true)}</span>
                                          {:else if activeCmdText}
                                            <span class="step-plain-title wave">Running {activeCmdText}</span>
                                          {:else}
                                            <span class="step-working-wave">Working</span>
                                          {/if}
                                        {:else if step.kind === 'read'}
                                          <span class="step-plain-title wave">
                                            {step.fileName ? `Reading ${step.fileName}` : 'Reading file...'}
                                          </span>
                                        {:else if step.kind === 'question'}
                                          <WaitingInputGlyph label={step.questionText || 'Waiting for user input...'} size={13} />
                                        {:else if step.kind === 'subagent'}
                                          <span class="step-action-tag">
                                            {step.subagentAction === 'message' ? 'Messaging' : step.subagentAction === 'close' ? 'Closing' : 'Started'}
                                          </span>
                                          {#if step.subagentId}
                                            <span
                                              role="button"
                                              tabindex="0"
                                              class="subagent-step-chip"
                                              onclick={e => {
                                                e.stopPropagation();
                                                openSubagentTab(step.subagentId!, step.subagentName || 'Subagent', step.subagentSlug);
                                              }}
                                              onkeydown={e => {
                                                if (e.key === 'Enter' || e.key === ' ') {
                                                  e.stopPropagation();
                                                  openSubagentTab(step.subagentId!, step.subagentName || 'Subagent', step.subagentSlug);
                                                }
                                              }}
                                            >
                                              {step.subagentName || step.subagentId}
                                            </span>
                                          {:else}
                                            <span class="step-plain-title">{step.subagentName || 'Subagent'}</span>
                                          {/if}
                                          <span class="step-plain-title wave">Waiting for response...</span>
                                        {:else}
                                          <span class="step-plain-title wave">
                                            {step.title || (step.kind === 'search' ? 'Searching...' : 'Listing files...')}
                                          </span>
                                        {/if}
                                      {:else if step.kind === 'write' || step.kind === 'edit'}
                                        <span class="step-action-tag" class:edited={step.kind === 'edit' && step.status === 'done'}>
                                          {#if step.kind === 'edit'}
                                            {step.status === 'done' ? 'Edited' : 'Edit failed'}
                                          {:else}
                                            {step.status === 'done' ? 'Wrote' : 'Write failed'}
                                          {/if}
                                        </span>

                                        <span class="file-type-icon-holder">
                                          <FileTypeIcon fileName={step.fileName || step.detail || ''} class="w-3.5 h-3.5" />
                                        </span>

                                        <span
                                          role="button"
                                          tabindex="0"
                                          class="step-file-name clickable"
                                          onclick={(e) => {
                                            e.stopPropagation();
                                            openFileTab(step.detail || step.fileName || '', {
                                              mode: 'diff',
                                              content: step.fileContent,
                                              diffInfo: {
                                                diffEntries: step.diffEntries || [],
                                                linesAdded: step.linesAdded,
                                                linesRemoved: step.linesRemoved,
                                              },
                                            });
                                          }}
                                          onkeydown={(e) => {
                                            if (e.key === 'Enter' || e.key === ' ') {
                                              e.stopPropagation();
                                              openFileTab(step.detail || step.fileName || '', {
                                                mode: 'diff',
                                                content: step.fileContent,
                                                diffInfo: {
                                                  diffEntries: step.diffEntries || [],
                                                  linesAdded: step.linesAdded,
                                                  linesRemoved: step.linesRemoved,
                                                },
                                              });
                                            }
                                          }}
                                          title="Open in Files panel"
                                        >
                                          {step.fileName || step.detail || 'file'}
                                        </span>

                                        {#if step.fileDir}
                                          <span class="step-file-dir">{step.fileDir}</span>
                                        {/if}

                                        {#if step.status !== 'error'}
                                          {@const liveAdded = step.kind === 'edit'
                                            ? (step.linesAdded ?? 0)
                                            : (step.linesAdded ?? step.linesDelta ?? step.liveLines ?? 0)}
                                          {@const liveRemoved = step.linesRemoved ?? 0}
                                          {#if liveAdded > 0 || liveRemoved > 0}
                                            <span class="line-delta-group" in:fade={{ duration: 150 }}>
                                              {#if liveAdded > 0}
                                                <span class="line-delta added">
                                                  <Odometer value={'+' + fmtCount(liveAdded)} />
                                                </span>
                                              {/if}
                                              {#if liveRemoved > 0}
                                                <span class="line-delta removed">
                                                  <Odometer value={'-' + fmtCount(liveRemoved)} />
                                                </span>
                                              {/if}
                                            </span>
                                          {/if}
                                        {/if}
                                      {:else if step.kind === 'question'}
                                        {#if step.questionSkipped}
                                          <span class="step-action-tag">Skipped</span>
                                          <span class="step-plain-title">{step.questionText || step.title}</span>
                                        {:else}
                                          <span class="step-action-tag">Answered</span>
                                          <span class="step-plain-title">{step.questionText || step.title}</span>
                                          {#if step.answerText}
                                            <span class="step-answer-chip">{step.answerText}</span>
                                          {/if}
                                        {/if}
                                      {:else if step.kind === 'subagent'}
                                        {#if step.detail === 'open_flock'}
                                          <span class="step-plain-title">{step.title}</span>
                                          <span
                                            role="button"
                                            tabindex="0"
                                            class="subagent-step-chip"
                                            onclick={e => {
                                              e.stopPropagation();
                                              openFlockTab($flockStore?.title);
                                            }}
                                            onkeydown={e => {
                                              if (e.key === 'Enter' || e.key === ' ') {
                                                e.stopPropagation();
                                                openFlockTab($flockStore?.title);
                                              }
                                            }}
                                          >
                                            <FlockGlyph live={Boolean($flockStore?.active)} size={12} />
                                            Open Flock
                                          </span>
                                        {:else}
                                          <span class="step-action-tag">
                                            {step.subagentAction === 'close' ? 'Closed' : 'Message from'}
                                          </span>
                                          {#if step.subagentId}
                                            <span
                                              role="button"
                                              tabindex="0"
                                              class="subagent-step-chip"
                                              onclick={e => {
                                                e.stopPropagation();
                                                openSubagentTab(step.subagentId!, step.subagentName || 'Subagent', step.subagentSlug);
                                              }}
                                              onkeydown={e => {
                                                if (e.key === 'Enter' || e.key === ' ') {
                                                  e.stopPropagation();
                                                  openSubagentTab(step.subagentId!, step.subagentName || 'Subagent', step.subagentSlug);
                                                }
                                              }}
                                            >
                                              {step.subagentName || step.subagentId}
                                            </span>
                                          {:else}
                                            <span class="step-plain-title">{step.subagentName || step.title}</span>
                                          {/if}
                                        {/if}
                                      {:else}
                                        {@const cmdExit = (step.kind === 'command') ? parseCommandExitCode(step.content) : null}
                                        <span class="step-plain-title">
                                          {step.kind === 'command' && step.description ? formatCmdDescription(step.description, false) : step.title}
                                        </span>
                                        {#if cmdExit !== null && cmdExit !== 0}
                                          <span class="step-exit-badge">Exited with code {cmdExit}</span>
                                        {:else if step.status === 'error'}
                                          <span class="step-error-badge">Blocked</span>
                                        {/if}
                                      {/if}
                                    </div>
                                  {/key}
                                {/if}
                              </div>

                              {#if step.kind !== 'skill' && isStepExpandable(step)}
                                <span class="step-chevron" class:open={expandedStepIds[step.id]}>
                                  <Icon name="chevron" size={12} />
                                </span>
                              {/if}
                            </button>

                            {#if step.kind !== 'skill' && expandedStepIds[step.id] && isStepExpandable(step)}
                              {@render stepDetailBody(step)}
                            {/if}
                          </div>
                        {/if}
                      {/if}
                    {/each}
                    {#if hasActiveFileOrPlanWork(msg)}
                      <div class="single-working-row" in:fade={{ duration: 150 }} out:fade={{ duration: 120 }}>
                        <span class="step-working-wave">Working</span>
                      </div>
                    {/if}
                  </div>
                {/if}
              {/if}

              {#if msg.content}
                <div class="code-assistant-text">
                  <Markdown
                    source={(isGenerating && activeTurnId === msg.id) ? prepareStreamingSource(msg.content) : msg.content}
                    streaming={isGenerating && activeTurnId === msg.id}
                    enableFileChips={true}
                    knownFiles={knownFilePaths}
                    onOpenFile={(p, line) => openFileFromChip(p, line)}
                  />
                </div>
              {:else if isGenerating && activeTurnId === msg.id && !hasActiveFileOrPlanWork(msg) && (!msg.steps || !msg.steps.some(s => s.status === 'running'))}
                <div class="code-typing-dots">
                  <span class="typing-dots"><span></span><span></span><span></span></span>
                </div>
              {/if}

              {#if msg.wasStopped && !(isGenerating && activeTurnId === msg.id)}
                <div class="stopped-info">
                  <span class="stopped-icon"><Icon name="info" size={13} /></span>
                  <span class="stopped-text">The generation was stopped by you!</span>
                </div>
              {/if}

              {#if !(isGenerating && activeTurnId === msg.id)}
                {@const review = getTurnChangedFiles(msg)}
                {#if review.files.length > 0}
                  <div class="review-bar">
                    <div class="review-bar-head">
                      <button
                        type="button"
                        class="review-summary-btn"
                        onclick={() => toggleReviewFiles(msg.id)}
                      >
                        <span class="review-count">{review.files.length} {review.files.length === 1 ? 'file' : 'files'} changed</span>
                        {#if review.totalAdded > 0}
                          <span class="rv-add">+{fmtCount(review.totalAdded)}</span>
                        {/if}
                        {#if review.totalRemoved > 0}
                          <span class="rv-rem">-{fmtCount(review.totalRemoved)}</span>
                        {/if}
                        <span class="review-chev" class:open={expandedReviewIds[msg.id]}>
                          <Icon name="chevron" size={11} />
                        </span>
                      </button>

                      <button
                        type="button"
                        class="review-action-btn"
                        onclick={() => openReviewTab(review.files[0].path)}
                      >
                        <Icon name="file" size={12} strokeWidth={1.9} />
                        <span>Review</span>
                      </button>
                    </div>

                    {#if expandedReviewIds[msg.id]}
                      <div class="review-file-list" transition:slide={{ duration: 180, easing: cubicOut }}>
                        {#each review.files as rf (rf.path)}
                          <button
                            type="button"
                            class="review-file-row"
                            onclick={() => openFileTab(rf.path, { mode: 'diff' })}
                          >
                            <FileTypeIcon fileName={rf.fileName} class="w-3.5 h-3.5" />
                            <span class="rf-name">{rf.fileName}</span>
                            <span class="rf-path">{rf.path}</span>
                            <span class="rf-stats">
                              {#if rf.linesAdded > 0}<span class="rv-add">+{rf.linesAdded}</span>{/if}
                              {#if rf.linesRemoved > 0}<span class="rv-rem">-{rf.linesRemoved}</span>{/if}
                            </span>
                          </button>
                        {/each}
                      </div>
                    {/if}
                  </div>
                {/if}
              {/if}
            </div>
          {/if}
        {/each}
        <div class="scroll-anchor" bind:this={bottomEl}></div>
        </div>
      {/key}
    </div>

    <div class="code-docked-input" bind:this={dockedAreaEl}>
      <div class="code-input-area docked">
        {@render mentionPopoverView()}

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
        {#if activeAskUser}
          <AskUserPanel request={activeAskUser} onSubmit={handleAskUserSubmit} />
        {/if}
        <div class="input-pill zcode" class:ask-dimmed={Boolean(activeAskUser)} bind:this={dockedPillEl}>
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
                    in:fly={{ y: 8, duration: 240, easing: cubicOut }}
                    out:fade={{ duration: 120 }}
                    role="button"
                    tabindex="0"
                    onclick={() => void openMediaPreview(att)}
                    onkeydown={(e) => { if (e.key === 'Enter') void openMediaPreview(att); }}
                    title={att.name}
                  >
                    {#if att.kind === 'image' && mediaUrl}
                      <img src={mediaUrl} alt={att.name} draggable="false" />
                    {:else if att.kind === 'video' && mediaUrl}
                      <video src={mediaUrl} muted playsinline preload="metadata"></video>
                      <span class="media-play-badge"><Icon name="play" size={10} strokeWidth={2.2} /></span>
                    {:else}
                      <span class="attach-chip-icon"><Icon name={att.kind === 'video' ? 'video' : 'image'} size={15} /></span>
                    {/if}
                    <button
                      class="attach-tile-remove"
                      onclick={(e) => {
                        e.stopPropagation();
                        removeAttachment(att.id);
                      }}
                      aria-label="Remove {att.name}"
                      title="Remove"
                    >
                      <Icon name="close" size={10} strokeWidth={2.2} />
                    </button>
                  </div>
                {:else}
                  <div
                    class="attach-chip"
                    in:fly={{ y: 8, duration: 240, easing: cubicOut }}
                    out:fade={{ duration: 120 }}
                    role="button"
                    tabindex="0"
                    onclick={() => openAttachmentViewer(att)}
                    onkeydown={(e) => { if (e.key === 'Enter') openAttachmentViewer(att); }}
                    title={att.name}
                  >
                    <span class="attach-chip-icon">
                      {#if att.kind === 'audio'}
                        <Icon name="mic" size={13} strokeWidth={1.8} />
                      {:else}
                        <FileTypeIcon name={att.name} size={14} />
                      {/if}
                    </span>
                    <span class="attach-chip-name">{att.name}</span>
                    <button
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
          <div class="ta-wrap" bind:this={taWrapEl}>
            <div
              class="composer-editor"
              class:is-dictating={dictation.isOverlayActive}
              class:chip-selected={Boolean(selectedChipEl)}
              bind:this={composerEl}
              contenteditable="true"
              role="textbox"
              tabindex="0"
              aria-multiline="true"
              data-empty={isComposerEmpty ? 'true' : 'false'}
              data-placeholder="Describe what to build, @ to mention, / for actions..."
              onfocus={() => { if (dictation.visualPhase === 'settling') dictation.abortAndFlush(); }}
              onblur={() => { clearSelectedChip(); hideFileTooltip(); }}
              oninput={onComposerInput}
              onkeydown={handleComposerKeydown}
              onkeyup={onComposerKeyup}
              onmouseup={() => { void detectMentionAtCaret(); detectSlashAtCaret(); }}
              onmouseover={handleChipHoverIn}
              onmouseout={handleChipHoverOut}
              onpaste={handlePaste}
              onclick={e => {
                e.stopPropagation();
                const quoteEl = (e.target as HTMLElement | null)?.closest?.('[data-quote-id]') as HTMLElement | null;
                if (quoteEl) {
                  e.preventDefault();
                  const qid = quoteEl.getAttribute('data-quote-id');
                  if (qid) replayQuoteBeam(qid);
                  return;
                }
                clearSelectedChip();
                const chip = (e.target as HTMLElement | null)?.closest?.('.inline-mention') as HTMLElement | null;
                if (chip?.dataset.path) {
                  openFileFromChip(chip.dataset.path);
                }
                void detectMentionAtCaret();
              }}
            ></div>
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
                  totalTurnCachedTokens={lastCachedTokens}
                  totalTurnPromptTokens={lastPromptTokens}
                />
              {/if}
              <ThinkingControl
                cloudModel={$cloudModel}
                localModel={$engine.running ? $engine.running_model : null}
                disabled={isGenerating}
              />
              <MicButton
                state={dictation.state}
                disabled={isGenerating}
                onClick={() => dictation.handleMicClick(isGenerating)}
                onContextMenu={dictation.handleMicContextMenu}
              />
              <button
                class="icon-btn send"
                class:ready={isSendActive}
                class:generating={isGenerating}
                class:returning={arrowReturning}
                onclick={handleSendBtnClick}
                disabled={!isSendActive}
                aria-label={isGenerating ? 'Stop' : 'Send'}
              >
                <span class="send-morph">
                  <span class="morph-arrow" class:hidden={isGenerating}>
                    <ArrowPlaneMorph
                      direction="up"
                      launching={isGenerating}
                      returning={arrowReturning}
                      ready={isSendActive}
                      size={18}
                      strokeWidth={2.2}
                    />
                  </span>
                  <span class="morph-stop" class:visible={isGenerating}>
                    <span class="stop-shape"></span>
                  </span>
                </span>
              </button>
            </div>
          </div>
        </div>
      </div>
    </div>
  {/if}

  {#if pickerOpen && pickerPos}
    <PopoverTray
      class="project-picker"
      direction={pickerPos.up ? 'up' : 'down'}
      align="start"
      style="left: {pickerPos.x}px; top: {pickerPos.y}px;"
      onclick={e => e.stopPropagation()}
      role="menu"
    >
      <div class="picker-section">
        <button class="picker-item" data-popover-item onclick={openFolder} role="menuitem">
          <span class="picker-folder-icon"><Icon name="folderPlus" size={17} /></span>
          <span class="picker-name">New Project</span>
        </button>
        <button class="picker-item" data-popover-item onclick={selectNoProject} role="menuitem">
          <span class="picker-folder-icon"><Icon name="folderOff" size={17} /></span>
          <span class="picker-name">No Project</span>
          {#if !activePath}
            <span class="picker-check"><Icon name="check" size={15} strokeWidth={2.4} /></span>
          {/if}
        </button>
      </div>

      {#if projects.length > 0}
        <div class="bluma-divider"></div>
        <div class="picker-section">
          {#each projects as p (p.path)}
            <div class="picker-row" class:active={p.path === activePath} data-popover-item>
              <button class="picker-item" onclick={() => selectProject(p)} role="menuitem">
                <span class="picker-folder-icon"><Icon name="folder" size={16} /></span>
                <span class="picker-name">{p.name}</span>
                {#if p.path === activePath}
                  <span class="picker-check"><Icon name="check" size={15} strokeWidth={2.4} /></span>
                {/if}
              </button>
              <button
                class="picker-del-btn"
                onclick={e => removeProject(p.path, e)}
                title="Remove project"
                aria-label="Remove project"
              >
                <Icon name="close" size={13} />
              </button>
            </div>
          {/each}
        </div>
      {/if}

      {#if pickError}
        <div class="picker-error">{pickError}</div>
      {/if}
    </PopoverTray>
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
      aria-label="Image preview"
      tabindex="-1"
    >
      <div class="image-preview-stage">
        <div class="image-preview-viewport">
          <img
            class="image-preview-img"
            style="transform: scale({zoomLevel});"
            src={previewImage.url}
            alt={previewImage.name}
          />
        </div>
        <div class="image-preview-bar">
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

<style>
  .code-container {
    flex: 1;
    display: flex;
    flex-direction: column;
    overflow: hidden;
    position: relative;
    height: 100%;
    min-height: 0;
    background: transparent;
  }

  .code-hero-centered {
    flex: 1;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 12px;
    padding: 74px 24px 30px;
  }

  .code-input-area:not(.docked) .input-pill {
    animation: pill-frost-in 760ms cubic-bezier(0.16, 1, 0.3, 1) 0ms both !important;
  }

  :global(.light-theme) .code-input-area:not(.docked) .input-pill {
    animation: pill-frost-in-light 760ms cubic-bezier(0.16, 1, 0.3, 1) 0ms both !important;
  }

  .code-input-area:not(.docked) .composer-editor,
  .code-input-area:not(.docked) .input-bottom {
    animation: tab-blur-in 720ms cubic-bezier(0.16, 1, 0.3, 1) 120ms both;
  }

  .code-hero-phrase-container {
    animation: tab-blur-in 760ms cubic-bezier(0.16, 1, 0.3, 1) 240ms both;
  }

  .code-messages {
    animation: tab-blur-in 740ms cubic-bezier(0.16, 1, 0.3, 1) 60ms both;
  }

  .code-user-row.hero-enter-user {
    animation: code-hero-first-user-in 420ms cubic-bezier(0.22, 1, 0.36, 1) 230ms both;
  }

  .code-assistant-row.hero-enter-asst {
    animation: code-hero-first-assistant-in 420ms cubic-bezier(0.22, 1, 0.36, 1) 390ms both;
  }

  @keyframes code-hero-first-user-in {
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

  @keyframes code-hero-first-assistant-in {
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

  .leaving-hero-phrase,
  .leaving-project-wrap {
    position: absolute;
    z-index: 4;
    pointer-events: none;
    margin: 0;
    animation: code-leaving-dissolve 300ms cubic-bezier(0.22, 1, 0.36, 1) both !important;
  }

  .hero-char-static {
    display: inline-block;
  }

  @keyframes code-leaving-dissolve {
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

  .code-project-wrap {
    position: relative;
    z-index: 5 !important;
    animation: tab-blur-in 740ms cubic-bezier(0.16, 1, 0.3, 1) 380ms both;
  }

  :global(.view-layer.is-leaving) .code-hero-phrase-container,
  :global(.view-layer.is-leaving) .code-project-wrap,
  :global(.view-layer.is-leaving) .code-messages,
  :global(.view-layer.is-leaving) .code-input-area .composer-editor,
  :global(.view-layer.is-leaving) .code-input-area .input-bottom,
  :global(.view-layer.is-leaving) .code-input-area.docked {
    animation: tab-blur-out 320ms cubic-bezier(0.4, 0, 0.2, 1) both !important;
  }

  :global(.view-layer.is-leaving) .code-input-area:not(.docked) .input-pill {
    animation: pill-frost-out 340ms cubic-bezier(0.4, 0, 0.2, 1) both !important;
  }

  :global(.light-theme) :global(.view-layer.is-leaving) .code-input-area:not(.docked) .input-pill {
    animation: pill-frost-out-light 340ms cubic-bezier(0.4, 0, 0.2, 1) both !important;
  }

  .code-hero-phrase-container {
    display: flex;
    align-items: center;
    justify-content: center;
    text-align: center;
    max-width: 800px;
    min-height: 44px;
    padding: 0 16px;
    position: relative;
    user-select: none;
  }

  .code-hero-phrase-container.exiting {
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

  .code-hero-phrase {
    font-size: 24px;
    font-weight: 700;
    letter-spacing: -0.35px;
    color: #ffffff;
    text-shadow: 0 0 24px rgba(255, 255, 255, 0.16);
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
    0% { opacity: 0; transform: translateY(14px) scale(0.85); filter: blur(8px); }
    60% { transform: translateY(-2px) scale(1.04); filter: blur(0px); }
    100% { opacity: 1; transform: translateY(0) scale(1); filter: blur(0px); }
  }

  .code-input-area {
    width: 100%;
    max-width: 800px;
    display: flex;
    flex-direction: column;
    padding: 0;
    position: relative;
    z-index: 80 !important;
    overflow: visible !important;
  }

  .code-input-shelf {
    display: flex;
    align-items: center;
    gap: 8px;
    margin-top: 8px;
    padding: 0 8px;
  }

  .shelf-pill-text {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    color: rgba(255, 255, 255, 0.70);
    text-shadow: 0 1px 2px rgba(0, 0, 0, 0.4);
    filter: drop-shadow(0 1px 2px rgba(0, 0, 0, 0.4));
    font-size: 13.5px;
    font-weight: 500;
    font-family: var(--font-sans);
    cursor: pointer;
    background: transparent;
    border: none;
    padding: 0;
    transition: color 0.15s ease;
    outline: none;
    user-select: none;
  }

  .shelf-pill-text:hover { color: #ffffff; }
  .project-name-slot {
    display: inline-grid;
    align-items: center;
  }
  .project-name-text {
    grid-area: 1 / 1;
    display: inline-flex;
    align-items: center;
    gap: 6px;
    white-space: nowrap;
  }
  .shelf-pill-text :global(svg) {
    color: inherit;
    flex-shrink: 0;
    transition: transform 220ms cubic-bezier(0.16, 1, 0.3, 1);
  }
  .shelf-pill-text:hover :global(svg:first-child) { transform: rotate(-6deg) scale(1.08); }
  .shelf-pill-text:hover :global(svg:last-child) { transform: translateY(1.5px); }

  :global(.light-theme) .shelf-pill-text {
    color: rgba(0, 0, 0, 0.65);
    text-shadow: none;
    filter: none;
  }

  :global(.light-theme) .shelf-pill-text:hover { color: #000000; }
  .shelf-pill-text :global(svg) { color: inherit; flex-shrink: 0; }

  .ta-wrap {
    position: relative;
    width: 100%;
    display: flex;
    flex-direction: column;
  }

  .ta-wrap .composer-editor {
    display: block;
    width: 100%;
    min-height: 34px;
    max-height: 220px;
    padding: 4px 2px 6px;
    font-size: 14px;
    line-height: 1.5;
    box-sizing: border-box;
    overflow-y: auto;
    background: transparent;
    border: none;
    outline: none;
    color: var(--text, #ffffff);
    font-family: var(--font-sans);
    white-space: pre-wrap;
    overflow-wrap: break-word;
    word-break: break-word;
    position: relative;
  }

  .ta-wrap .composer-editor[data-empty='true']::before {
    content: attr(data-placeholder);
    color: rgba(255, 255, 255, 0.70);
    text-shadow: 0 1px 2px rgba(0, 0, 0, 0.4);
    pointer-events: none;
  }

  :global(.light-theme) .ta-wrap .composer-editor[data-empty='true']::before {
    color: rgba(0, 0, 0, 0.60);
    text-shadow: none;
  }

  .ta-wrap .composer-editor.is-dictating,
  :global(.light-theme) .ta-wrap .composer-editor.is-dictating {
    color: transparent !important;
    caret-color: transparent !important;
    padding: 4px 54px 6px 2px;
  }

  .ta-wrap .composer-editor.is-dictating :global(.inline-mention) {
    opacity: 0;
  }

  .ta-wrap .composer-editor.is-dictating[data-empty='true']::before,
  :global(.light-theme) .ta-wrap .composer-editor.is-dictating[data-empty='true']::before {
    color: transparent !important;
    text-shadow: none !important;
  }

  .ta-wrap .composer-editor.chip-selected {
    caret-color: transparent;
  }

  .ta-wrap .composer-editor :global(.inline-mention),
  .code-user-pill :global(.user-inline-mention) {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    vertical-align: baseline;
    padding: 0 5px;
    margin: 0 1px;
    border: none;
    outline: none;
    border-radius: 7px;
    background: transparent;
    color: #7bb2ff;
    font-family: inherit;
    font-size: inherit;
    font-weight: 500;
    line-height: inherit;
    user-select: none;
    cursor: pointer;
    transition:
      background 160ms cubic-bezier(0.16, 1, 0.3, 1),
      color 160ms ease,
      transform 140ms cubic-bezier(0.16, 1, 0.3, 1),
      opacity 140ms ease,
      filter 140ms ease;
  }

  .code-user-pill :global(.user-inline-mention) {
    text-shadow: none;
  }

  .ta-wrap .composer-editor :global(.inline-mention:hover),
  .code-user-pill :global(.user-inline-mention:hover) {
    background: rgba(255, 255, 255, 0.08);
    color: #a8cdff;
  }

  .ta-wrap .composer-editor :global(.inline-mention.is-selected) {
    background: rgba(255, 255, 255, 0.13);
    color: #cfe3ff;
  }

  .ta-wrap .composer-editor :global(.inline-mention.is-removing) {
    opacity: 0;
    filter: blur(4px);
    transform: scale(0.92);
    pointer-events: none;
  }

  :global(.light-theme) .ta-wrap .composer-editor :global(.inline-mention),
  :global(.light-theme) .code-user-pill :global(.user-inline-mention) {
    color: #1d4ed8;
  }

  :global(.light-theme) .ta-wrap .composer-editor :global(.inline-mention:hover),
  :global(.light-theme) .code-user-pill :global(.user-inline-mention:hover) {
    background: rgba(0, 0, 0, 0.065);
    color: #1e40af;
  }

  :global(.light-theme) .ta-wrap .composer-editor :global(.inline-mention.is-selected) {
    background: rgba(0, 0, 0, 0.11);
    color: #1e3a8a;
  }

  .ta-wrap .composer-editor :global(.im-icon),
  .code-user-pill :global(.im-icon) {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    flex-shrink: 0;
    transform: translateY(1px);
  }

  .ta-wrap .composer-editor :global(.im-name),
  .code-user-pill :global(.im-name) {
    white-space: nowrap;
  }

  .input-pill,
  .input-pill.zcode {
    position: relative;
    z-index: 50 !important;
    max-width: none;
    margin: 0;
    animation: none !important;
    display: flex;
    flex-direction: column;
    align-items: stretch;
    gap: 0;
    padding: 10px 12px 8px;
    background: rgba(24, 24, 24, 0.26);
    backdrop-filter: blur(10px);
    -webkit-backdrop-filter: blur(10px);
    border: none !important;
    outline: none !important;
    border-radius: 26px;
    min-height: 72px;
    overflow: visible !important;
    box-shadow: none !important;
    transition: background 0.3s ease;
  }

  :global(.light-theme) .input-pill,
  :global(.light-theme) .input-pill.zcode {
    background: rgba(240, 240, 240, 0.48);
    backdrop-filter: blur(10px);
    -webkit-backdrop-filter: blur(10px);
  }

  .input-pill.zcode.ask-dimmed {
    opacity: 0.42;
    transition: opacity 220ms ease;
  }

  .input-pill.zcode.ask-dimmed .ta-wrap,
  .input-pill.zcode.ask-dimmed .input-left {
    pointer-events: none;
  }

  .question-icon-wrap {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    color: rgba(255, 255, 255, 0.56);
  }

  .question-icon-wrap.is-active {
    color: rgba(255, 255, 255, 0.92);
  }

  :global(.light-theme) .question-icon-wrap {
    color: rgba(0, 0, 0, 0.52);
  }

  :global(.light-theme) .question-icon-wrap.is-active {
    color: #111111;
  }

  .step-answer-chip {
    padding: 1px 8px;
    border-radius: 999px;
    background: rgba(255, 255, 255, 0.1);
    color: #ffffff;
    font-size: 11px;
    font-weight: 550;
    max-width: 240px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    flex-shrink: 0;
  }

  .subagent-step-chip {
    padding: 1px 8px;
    border-radius: 999px;
    background: rgba(255, 255, 255, 0.09);
    color: #ffffff;
    font-size: 11.5px;
    font-weight: 600;
    cursor: pointer;
    transition: background 140ms ease;
    flex-shrink: 0;
  }

  .subagent-step-chip:hover {
    background: rgba(255, 255, 255, 0.16);
  }

  :global(.light-theme) .subagent-step-chip {
    background: rgba(0, 0, 0, 0.08);
    color: #111111;
  }

  :global(.light-theme) .subagent-step-chip:hover {
    background: rgba(0, 0, 0, 0.14);
  }

  .ta-wrap .composer-editor :global(.inline-slash),
  .code-user-pill :global(.user-inline-slash) {
    display: inline;
    padding: 0;
    margin: 0 4px 0 0;
    border: none;
    background: transparent;
    color: #ffffff;
    font-family: inherit;
    font-size: inherit;
    font-weight: 650;
    line-height: inherit;
    white-space: nowrap;
    user-select: none;
    cursor: default;
  }

  :global(.light-theme) .ta-wrap .composer-editor :global(.inline-slash),
  :global(.light-theme) .code-user-pill :global(.user-inline-slash) {
    color: #111111;
  }

  .ta-wrap .composer-editor :global(.inline-slash .is-ico),
  .code-user-pill :global(.user-inline-slash .is-ico) {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    vertical-align: -0.14em;
    margin-right: 4px;
    opacity: 0.8;
  }

  .slash-name {
    font-size: 12.5px;
    font-weight: 650;
    color: #ffffff;
    flex-shrink: 0;
  }

  :global(.light-theme) .slash-name {
    color: #111111;
  }

  .slash-desc {
    font-size: 11.5px;
    color: rgba(255, 255, 255, 0.48);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    min-width: 0;
    flex: 1;
  }

  :global(.light-theme) .slash-desc {
    color: rgba(0, 0, 0, 0.5);
  }

  .subagent-detail-card {
    margin: 4px 0 6px 20px;
    padding: 10px 14px;
    border-radius: 16px;
    background: rgba(18, 18, 20, 0.72);
    font-size: 12.5px;
    line-height: 1.5;
  }

  :global(.light-theme) .subagent-detail-card {
    background: rgba(0, 0, 0, 0.045);
  }

  :global(.light-theme) .step-answer-chip {
    background: rgba(0, 0, 0, 0.08);
    color: #111111;
  }

  .question-detail-card {
    margin: 4px 0 6px 20px;
    padding: 9px 12px;
    border-radius: 12px;
    background: rgba(18, 18, 20, 0.72);
    display: flex;
    flex-direction: column;
    gap: 5px;
  }

  :global(.light-theme) .question-detail-card {
    background: rgba(0, 0, 0, 0.045);
  }

  .q-detail-row {
    display: flex;
    align-items: baseline;
    gap: 8px;
    font-size: 12px;
    line-height: 1.4;
  }

  .q-detail-k {
    font-size: 11px;
    font-weight: 600;
    color: rgba(255, 255, 255, 0.44);
    min-width: 58px;
    flex-shrink: 0;
  }

  .q-detail-v {
    color: rgba(255, 255, 255, 0.88);
    word-break: break-word;
  }

  .q-detail-v.muted {
    color: rgba(255, 255, 255, 0.45);
    font-style: italic;
  }

  :global(.light-theme) .q-detail-k { color: rgba(0, 0, 0, 0.46); }
  :global(.light-theme) .q-detail-v { color: #111111; }
  :global(.light-theme) .q-detail-v.muted { color: rgba(0, 0, 0, 0.45); }

  .input-bottom {
    position: relative;
    z-index: 30;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    margin-top: 6px;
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
    z-index: 300;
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
    display: flex !important;
    flex-direction: row !important;
    align-items: center !important;
    justify-content: flex-start !important;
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
    white-space: nowrap;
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

  .icon-btn {
    background: none;
    border: none;
    color: rgba(255, 255, 255, 0.85);
    filter: drop-shadow(0 1px 2px rgba(0, 0, 0, 0.4));
    cursor: pointer;
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 6px;
    border-radius: 8px;
    transition: color 0.15s ease, background 0.15s ease, transform 0.2s cubic-bezier(0.16, 1, 0.3, 1);
  }

  .icon-btn :global(svg) {
    transition: transform 240ms cubic-bezier(0.16, 1, 0.3, 1);
  }

  .icon-btn:hover { color: #ffffff; background: rgba(255, 255, 255, 0.12); }
  .icon-btn:not(.send):hover :global(svg) { transform: rotate(90deg) scale(1.08); }
  .icon-btn:active { transform: scale(0.92); }

  :global(.light-theme) .icon-btn { color: rgba(0, 0, 0, 0.75); filter: none; }
  :global(.light-theme) .icon-btn:hover { color: #000000; background: rgba(0, 0, 0, 0.08); }

  .icon-btn.send {
    width: 34px;
    height: 34px;
    min-width: 34px;
    padding: 0;
    border-radius: 50%;
    border: none;
    background: rgba(255, 255, 255, 0.14);
    color: rgba(255, 255, 255, 0.42);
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
    background: #000000;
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

  .selection-ask-pill {
    position: absolute;
    z-index: 3200;
    display: inline-flex;
    align-items: center;
    padding: 2px;
    border: none !important;
    outline: none !important;
    border-radius: 999px;
    background: rgba(14, 14, 16, 0.94);
    backdrop-filter: blur(22px);
    -webkit-backdrop-filter: blur(22px);
    box-shadow: 0 10px 28px rgba(0, 0, 0, 0.56);
    transform: translate(-50%, 6px);
    animation: ask-pill-in 190ms cubic-bezier(0.16, 1, 0.3, 1) both;
  }

  .selection-ask-btn {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    padding: 3px 9px;
    border: none !important;
    outline: none !important;
    border-radius: 999px;
    background: transparent;
    color: #f3f4f6;
    font-size: 11.5px;
    font-weight: 500;
    cursor: pointer;
    white-space: nowrap;
    transition: background 130ms ease, color 130ms ease;
  }

  .selection-ask-btn:hover {
    background: rgba(255, 255, 255, 0.09);
    color: #ffffff;
  }

  .selection-ask-sep {
    width: 1px;
    height: 12px;
    background: rgba(255, 255, 255, 0.12);
    flex-shrink: 0;
  }

  .selection-ask-pill .ask-icon {
    font-size: 10.5px;
    color: #7bb2ff;
  }

  :global(.light-theme) .selection-ask-pill {
    background: rgba(255, 255, 255, 0.94);
    border-color: rgba(15, 23, 42, 0.1);
    box-shadow: 0 10px 28px rgba(15, 23, 42, 0.16);
  }

  :global(.light-theme) .selection-ask-btn {
    color: #0f172a;
  }

  :global(.light-theme) .selection-ask-btn:hover {
    background: rgba(15, 23, 42, 0.07);
    color: #020617;
  }

  :global(.light-theme) .selection-ask-sep {
    background: rgba(15, 23, 42, 0.12);
  }

  @keyframes ask-pill-in {
    from { opacity: 0; transform: translate(-50%, 10px) scale(0.95); }
    to   { opacity: 1; transform: translate(-50%, 6px) scale(1); }
  }

  .quote-beam-highlight {
    position: absolute;
    pointer-events: none;
    z-index: 60;
    border-radius: 6px;
    background: rgba(255, 255, 255, 0.11);
    animation: quoteHighlightFade 1.05s cubic-bezier(0.16, 1, 0.3, 1) forwards;
  }

  @keyframes quoteHighlightFade {
    0%   { opacity: 0; }
    18%  { opacity: 1; }
    75%  { opacity: 0.75; }
    100% { opacity: 0; }
  }

  .quote-beam-track {
    position: absolute;
    left: -6px;
    right: -6px;
    bottom: -3px;
    height: 3px;
    pointer-events: none;
    overflow: hidden;
    -webkit-mask-image: linear-gradient(to right, transparent 0%, #000 18%, #000 82%, transparent 100%);
    mask-image: linear-gradient(to right, transparent 0%, #000 18%, #000 82%, transparent 100%);
  }

  .quote-beam-ray {
    width: 36%;
    height: 2.5px;
    border-radius: 999px;
    background: linear-gradient(90deg, transparent, rgba(255, 255, 255, 0.95), #ffffff, rgba(255, 255, 255, 0.95), transparent);
    box-shadow: 0 0 12px rgba(255, 255, 255, 0.95), 0 0 4px #ffffff;
    animation: quoteBeamSweep 1000ms cubic-bezier(0.22, 1, 0.36, 1) forwards;
  }

  :global(.light-theme) .quote-beam-ray {
    background: linear-gradient(90deg, transparent, #111111, #000000, #111111, transparent);
    box-shadow: 0 0 8px rgba(0, 0, 0, 0.45);
  }

  @keyframes quoteBeamSweep {
    0%   { transform: translateX(-110%) scaleX(0.7); opacity: 0; }
    20%  { opacity: 1; }
    50%  { transform: translateX(95%) scaleX(1.35); opacity: 1; }
    100% { transform: translateX(310%) scaleX(0.75); opacity: 0; }
  }

  .composer-editor :global(.inline-mention),
  .composer-editor :global(.inline-mention.inline-quote),
  .code-user-pill :global(.user-inline-mention),
  .code-user-pill :global(.user-inline-mention.inline-quote) {
    background: transparent !important;
    border: none !important;
    box-shadow: none !important;
    color: #7bb2ff;
    transition: background 220ms cubic-bezier(0.16, 1, 0.3, 1), color 180ms ease;
  }

  .composer-editor :global(.inline-mention:hover),
  .composer-editor :global(.inline-mention.is-selected),
  .composer-editor :global(.inline-mention.inline-quote:hover),
  .composer-editor :global(.inline-mention.inline-quote.is-selected),
  .code-user-pill :global(.user-inline-mention:hover),
  .code-user-pill :global(.user-inline-mention.inline-quote:hover) {
    background: rgba(123, 178, 255, 0.15) !important;
    color: #a8cdff;
  }

  .composer-editor :global(.inline-quote-icon),
  .code-user-pill :global(.inline-quote-icon) {
    font-size: 11px;
    opacity: 0.85;
    margin-right: 2px;
  }

  .code-conversation {
    position: relative;
    flex: 1;
    overflow-y: auto;
    overflow-x: hidden;
    padding: 52px 20px 136px;
    display: flex;
    flex-direction: column;
    align-items: center;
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

  .code-conversation.fade-top {
    --scroll-fade-top: 38px;
  }

  .code-conversation.fade-bot {
    --scroll-fade-bot: 96px;
  }

  .code-conversation.ask-open {
    padding-bottom: 320px;
  }

  .working-glyph-slot {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 18px;
    margin-right: 7px;
    overflow: hidden;
    flex-shrink: 0;
    opacity: 1;
    filter: blur(0px);
    transform: scale(1);
    transition:
      width 420ms cubic-bezier(0.16, 1, 0.3, 1),
      margin-right 420ms cubic-bezier(0.16, 1, 0.3, 1),
      opacity 320ms cubic-bezier(0.16, 1, 0.3, 1),
      filter 320ms cubic-bezier(0.16, 1, 0.3, 1),
      transform 360ms cubic-bezier(0.16, 1, 0.3, 1);
    animation: glyph-blur-in 320ms cubic-bezier(0.16, 1, 0.3, 1) both;
  }

  .working-glyph-slot.exiting {
    width: 0;
    margin-right: 0;
    opacity: 0;
    filter: blur(6px);
    transform: scale(0.45);
    pointer-events: none;
  }

  @keyframes glyph-blur-in {
    from { opacity: 0; filter: blur(6px); transform: scale(0.5); }
    to   { opacity: 1; filter: blur(0px); transform: scale(1); }
  }

  .working-toggle-btn {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 0;
    border: none;
    background: transparent;
    cursor: pointer;
    flex-shrink: 0;
  }

  .steps-fade-scroll[data-fade-top="true"][data-fade-bottom="true"] {
    -webkit-mask-image: linear-gradient(to bottom, transparent 0px, #000 22px, #000 calc(100% - 22px), transparent 100%);
    mask-image: linear-gradient(to bottom, transparent 0px, #000 22px, #000 calc(100% - 22px), transparent 100%);
  }
  .steps-fade-scroll[data-fade-top="true"][data-fade-bottom="false"] {
    -webkit-mask-image: linear-gradient(to bottom, transparent 0px, #000 22px, #000 100%);
    mask-image: linear-gradient(to bottom, transparent 0px, #000 22px, #000 100%);
  }
  .steps-fade-scroll[data-fade-top="false"][data-fade-bottom="true"] {
    -webkit-mask-image: linear-gradient(to bottom, #000 0px, #000 calc(100% - 22px), transparent 100%);
    mask-image: linear-gradient(to bottom, #000 0px, #000 calc(100% - 22px), transparent 100%);
  }

  .conversation-inner {
    position: relative; width: 100%; max-width: 800px; display: flex; flex-direction: column; gap: 16px; }
  .code-user-row { display: flex; flex-direction: column; align-items: flex-end; gap: 6px; }
  .code-user-images { display: flex; gap: 6px; flex-wrap: wrap; justify-content: flex-end; }
  .code-user-thumb { width: 72px; height: 72px; object-fit: cover; border-radius: 12px; cursor: pointer; border: 1px solid rgba(255,255,255,0.14); }

  .code-user-pill {
    max-width: 82%;
    padding: 8px 14px;
    border-radius: 20px;
    border-bottom-right-radius: 6px;
    background: rgba(36, 36, 36, 0.52);
    backdrop-filter: blur(24px);
    -webkit-backdrop-filter: blur(24px);
    color: #ffffff;
    text-shadow: 0 1px 2px rgba(0, 0, 0, 0.45);
    font-size: 13px;
    line-height: 1.45;
    white-space: pre-wrap;
    word-break: break-word;
    user-select: text;
    -webkit-user-select: text;
    cursor: text;
    box-shadow: 0 4px 20px rgba(0, 0, 0, 0.22);
  }

  :global(.light-theme) .code-user-pill { background: rgba(238, 238, 238, 0.72); color: #121212; text-shadow: none; }
  .code-assistant-row { display: flex; flex-direction: column; width: 100%; gap: 2px; }

  .working-header { display: flex; align-items: center; gap: 6px; padding: 0; margin-bottom: 2px; min-width: 0; }
  .working-pill { display: inline-flex; align-items: center; gap: 7px; font-size: 11.5px; font-weight: 500; color: #ffffff; flex-shrink: 0; }
  .working-sep { color: rgba(255, 255, 255, 0.28); font-size: 11.5px; flex-shrink: 0; }
  .working-live-action {
    font-size: 11.5px;
    font-weight: 500;
    color: rgba(255, 255, 255, 0.56);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    min-width: 0;
    animation: tool-state-morph 240ms cubic-bezier(0.16, 1, 0.3, 1) both;
  }
  :global(.light-theme) .working-sep { color: rgba(0, 0, 0, 0.28); }
  :global(.light-theme) .working-live-action { color: rgba(0, 0, 0, 0.54); }

  .working-pill.wave span,
  .step-plain-title.wave,
  .step-working-wave {
    background: linear-gradient(
      100deg,
      rgba(255, 255, 255, 0.68) 0%,
      rgba(255, 255, 255, 0.68) 38%,
      #ffffff 50%,
      rgba(255, 255, 255, 0.68) 62%,
      rgba(255, 255, 255, 0.68) 100%
    );
    background-size: 280% 100%;
    -webkit-background-clip: text;
    background-clip: text;
    color: transparent;
    filter: drop-shadow(0 1px 2px rgba(0, 0, 0, 0.78));
    animation: work-shimmer 2.2s linear infinite;
  }

  :global(.light-theme) .working-pill.wave span,
  :global(.light-theme) .step-plain-title.wave,
  :global(.light-theme) .step-working-wave {
    background: linear-gradient(
      100deg,
      rgba(18, 18, 18, 0.58) 0%,
      rgba(18, 18, 18, 0.58) 38%,
      #000000 50%,
      rgba(18, 18, 18, 0.58) 62%,
      rgba(18, 18, 18, 0.58) 100%
    );
    background-size: 280% 100%;
    -webkit-background-clip: text;
    background-clip: text;
    color: transparent;
    filter: none;
  }

  @keyframes work-shimmer {
    from { background-position: 150% 0; }
    to { background-position: -150% 0; }
  }

  @keyframes tool-blur-in {
    0% {
      opacity: 0;
      filter: blur(6px);
      transform: translateY(5px);
    }
    100% {
      opacity: 1;
      filter: blur(0px);
      transform: translateY(0);
    }
  }

  @keyframes tool-state-morph {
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

  .step-wrapper,
  .step-group,
  .step-inter-text {
    animation: tool-blur-in 280ms cubic-bezier(0.16, 1, 0.3, 1) both;
  }

  .step-state-morph {
    display: flex;
    align-items: center;
    gap: 7px;
    flex: 1;
    min-width: 0;
    animation: tool-state-morph 240ms cubic-bezier(0.22, 1, 0.36, 1) both;
  }

  .step-working-wave {
    font-family: var(--font-mono, monospace);
    font-size: 12px;
    font-weight: 500;
  }

  .step-group { display: flex; flex-direction: column; }

  .step-group-drawer {
    margin-left: 6px;
    padding-left: 14px;
    border-left: 1px solid rgba(255, 255, 255, 0.14);
    margin-top: 2px;
    margin-bottom: 4px;
    transition: border-color 0.3s cubic-bezier(0.16, 1, 0.3, 1);
  }

  .step-group:hover .step-group-drawer {
    border-left-color: rgba(255, 255, 255, 0.24);
  }

  :global(.light-theme) .step-group-drawer {
    border-left-color: rgba(0, 0, 0, 0.14);
  }

  .step-group-items {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .step-group-item {
    display: flex;
    flex-direction: column;
    animation: tool-blur-in 240ms cubic-bezier(0.16, 1, 0.3, 1) both;
    animation-delay: calc(var(--item-idx, 0) * 28ms);
  }

  .worked-summary-btn {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    border: none;
    background: none;
    color: rgba(255, 255, 255, 0.85);
    text-shadow: 0 1px 2px rgba(0, 0, 0, 0.75);
    font-size: 12px;
    font-weight: 500;
    cursor: pointer;
    padding: 1px 0;
  }

  .worked-summary-btn:hover { color: #ffffff; }
  :global(.light-theme) .worked-summary-btn { color: rgba(0, 0, 0, 0.75); text-shadow: none; }
  .worked-chevron { display: flex; transition: transform 0.25s ease; }
  .worked-chevron.open { transform: rotate(180deg); }

  .steps-container { display: flex; flex-direction: column; gap: 3px; margin-bottom: 6px; }
  .step-wrapper { display: flex; flex-direction: column; }

  .step-row {
    display: flex;
    align-items: center;
    gap: 8px;
    width: 100%;
    padding: 2.5px 0;
    border: none;
    background: transparent;
    border-radius: 8px;
    cursor: pointer;
    text-align: left;
    transition: background 0.15s ease;
  }

  .step-row:hover { background: rgba(255, 255, 255, 0.04); }

  .step-icon {
    display: flex;
    align-items: center;
    justify-content: center;
    color: rgba(255, 255, 255, 0.85);
    filter: drop-shadow(0 1px 2px rgba(0, 0, 0, 0.6));
    flex-shrink: 0;
    width: 14px;
    height: 14px;
  }

  .step-icon.active-tool { color: rgba(255, 255, 255, 0.92); }
  :global(.light-theme) .step-icon { color: rgba(0, 0, 0, 0.75); filter: none; }
  :global(.light-theme) .step-icon.active-tool { color: #111111; }
  .step-row.non-expandable { cursor: default; }

  .bulb-svg-anim { display: inline-flex; overflow: visible; }
  .bulb-liquid { fill: #ffffff; opacity: 0.88; transform-origin: bottom center; animation: codeBulbLiquidCycle 2.4s cubic-bezier(0.4, 0, 0.2, 1) infinite; }

  @keyframes codeBulbLiquidCycle {
    0% { transform: translateY(18px) scaleY(0); opacity: 0.3; }
    45% { transform: translateY(0px) scaleY(1); opacity: 0.95; }
    70% { transform: translateY(0px) scaleY(1); opacity: 0.92; }
    100% { transform: translateY(18px) scaleY(0); opacity: 0.3; }
  }

  .pencil-icon-wrap.is-active { display: inline-flex; animation: pencilWriting 1.1s cubic-bezier(0.45, 0.05, 0.55, 0.95) infinite alternate; transform-origin: bottom left; }
  @keyframes pencilWriting {
    0% { transform: rotate(0deg) translate(0, 0); }
    50% { transform: rotate(-14deg) translate(-1px, -1px); }
    100% { transform: rotate(8deg) translate(1px, 1px); }
  }

  .file-icon-wrap.is-active,
  .terminal-icon-wrap.is-active,
  .folder-icon-wrap.is-active,
  .search-icon-wrap.is-active,
  .activity-icon-wrap.is-active {
    display: inline-flex;
    animation: toolPulse 1.2s ease-in-out infinite alternate;
  }

  @keyframes toolPulse {
    0% { opacity: 0.6; transform: scale(0.95); }
    100% { opacity: 1; transform: scale(1.07); }
  }

  .step-content-row {
    display: flex;
    align-items: center;
    gap: 7px;
    flex: 1;
    min-width: 0;
    font-size: 12px;
    line-height: 1.4;
  }

  .step-action-tag { color: #a0a0a0; font-weight: 500; flex-shrink: 0; }
  .step-action-tag.edited { color: #94a3b8; }
  .file-type-icon-holder { display: inline-flex; align-items: center; flex-shrink: 0; }

  .step-file-name {
    color: #ffffff;
    text-shadow: 0 1px 2px rgba(0, 0, 0, 0.85);
    font-family: var(--font-mono, monospace);
    font-size: 12px;
    flex-shrink: 0;
  }

  .step-file-name.clickable {
    cursor: pointer;
    border-radius: 4px;
    padding: 1px 4px;
    margin: -1px -4px;
    transition: background 0.15s ease, color 0.15s ease;
  }

  .step-file-name.clickable:hover {
    color: #60a5fa;
    text-decoration: underline;
    background: rgba(255, 255, 255, 0.08);
  }

  .step-file-dir {
    color: rgba(255, 255, 255, 0.68);
    text-shadow: 0 1px 2px rgba(0, 0, 0, 0.7);
    font-family: var(--font-mono, monospace);
    font-size: 11px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  :global(.light-theme) .step-file-name { color: #111111; text-shadow: none; }
  :global(.light-theme) .step-file-dir { color: #666666; text-shadow: none; }

  .line-delta-group {
    display: inline-flex;
    align-items: baseline;
    gap: 2px;
    flex-shrink: 0;
    font-variant-numeric: tabular-nums;
    transition: opacity 0.2s ease;
  }

  .line-delta-group.streaming { opacity: 0.92; }

  .line-delta {
    display: inline-flex;
    align-items: baseline;
    font-family: var(--font-mono, monospace);
    font-size: 11px;
    font-weight: 600;
    margin-left: 3px;
  }

  .line-delta.added { color: #34d399; text-shadow: 0 0 8px rgba(52, 211, 153, 0.4); }
  .line-delta.removed { color: #ef4444; text-shadow: 0 0 8px rgba(239, 68, 68, 0.4); margin-left: 6px; }

  .step-plain-title {
    color: #f2f2f2;
    text-shadow: 0 1px 2px rgba(0, 0, 0, 0.85);
    font-family: var(--font-mono, monospace);
    font-size: 12px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  :global(.light-theme) .step-plain-title { color: #222222; text-shadow: none; }

  .step-error-badge {
    font-size: 10px;
    font-weight: 600;
    padding: 1px 6px;
    border-radius: 6px;
    background: rgba(239, 68, 68, 0.16);
    color: #fca5a5;
    flex-shrink: 0;
  }

  .step-exit-badge {
    font-family: var(--font-mono, monospace);
    font-size: 10.5px;
    font-weight: 500;
    padding: 1px 7px;
    border-radius: 6px;
    background: rgba(255, 255, 255, 0.08);
    color: rgba(255, 255, 255, 0.68);
    flex-shrink: 0;
    margin-left: auto;
  }

  :global(.light-theme) .step-exit-badge {
    background: rgba(0, 0, 0, 0.07);
    color: rgba(0, 0, 0, 0.62);
  }

  .step-error-pre {
    margin: 4px 0 6px;
    white-space: pre-wrap;
    word-break: break-word;
    padding: 10px 14px;
    border-radius: 14px;
    background: rgba(239, 68, 68, 0.08);
    color: #fca5a5;
    font-family: var(--font-mono, monospace);
    font-size: 12px;
    line-height: 1.45;
    user-select: text;
  }

  :global(.light-theme) .step-error-pre {
    background: rgba(239, 68, 68, 0.1);
    color: #b91c1c;
  }

  .step-chevron {
    display: flex;
    align-items: center;
    color: rgba(255, 255, 255, 0.85);
    filter: drop-shadow(0 1px 2px rgba(0, 0, 0, 0.6));
    transition: transform 0.25s ease;
    flex-shrink: 0;
  }

  :global(.light-theme) .step-chevron { color: rgba(0, 0, 0, 0.75); filter: none; }
  .step-chevron.open { transform: rotate(180deg); }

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
    margin-bottom: 6px;
  }
  .think-clip { overflow: hidden; min-height: 0; }
  .think-scroll {
    max-height: 300px;
    overflow-y: auto;
    padding: 6px 10px 10px 2px;
    font-size: 13px;
    font-weight: 400;
    line-height: 1.62;
    color: rgba(255, 255, 255, 0.78);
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
    margin: 0.32em 0;
    font-size: 13px;
    font-weight: 400;
    line-height: 1.58;
  }
  .think-scroll :global(ol),
  .think-scroll :global(ul) {
    margin: 0.28em 0;
    padding-left: 1.25em;
    display: flex;
    flex-direction: column;
    gap: 0.22em;
  }
  .think-scroll :global(li) {
    margin: 0;
    font-size: 13px;
    font-weight: 400;
    line-height: 1.55;
  }
  .think-scroll :global(li > p) {
    margin: 0;
  }
  .think-scroll :global(h1),
  .think-scroll :global(h2),
  .think-scroll :global(h3),
  .think-scroll :global(h4),
  .think-scroll :global(strong) {
    font-size: 13px;
    font-weight: 600;
    margin: 0.5em 0 0.22em;
    color: rgba(255, 255, 255, 0.92);
  }
  .think-scroll :global(code) {
    font-size: 11.5px;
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

  .diff-smart-wrap { margin: 6px 0 10px; width: 100%; border-radius: 12px; overflow: hidden; }
  .code-panel { margin: 4px 0 8px 0; border-radius: 16px; background: #151515; overflow: hidden; }
  .code-scroll { max-height: 320px; overflow-y: auto; overflow-x: auto; padding: 10px 14px; font-family: var(--font-mono, monospace); font-size: 12px; line-height: 1.6; }
  .code-line-row { display: flex; gap: 14px; }
  .code-num { color: #666666; min-width: 28px; text-align: right; user-select: none; opacity: 0.8; }
  .code-text { color: #e4e4e7; white-space: pre; user-select: text; }

  .cmd-panel {
    display: flex;
    flex-direction: column;
    gap: 5px;
    margin: 4px 0 8px 0;
    padding: 10px 14px;
    background: #151515;
    border-radius: 16px;
    user-select: text;
  }

  .sub-cmd-row + .sub-cmd-row {
    margin-top: 8px;
    padding-top: 8px;
    border-top: 1px solid rgba(255, 255, 255, 0.08);
  }

  .cmd-run-text { font-family: var(--font-mono, monospace); font-size: 12.5px; color: #ffffff; user-select: text; }
  .cmd-output-label { font-size: 10px; letter-spacing: 0.8px; text-transform: uppercase; color: var(--text-faint, #666666); margin-top: 4px; user-select: none; }
  .cmd-output-pre, .step-generic-pre, .search-output-pre {
    margin: 0;
    font-family: var(--font-mono, monospace);
    font-size: 12px;
    line-height: 1.5;
    color: #cccccc;
    white-space: pre-wrap;
    max-height: 240px;
    overflow-y: auto;
    user-select: text;
    cursor: text;
  }

  .search-panel, .step-generic-pre { margin: 4px 0 8px 0; padding: 10px 14px; background: #151515; border-radius: 16px; }

  .step-inter-text {
    font-size: 13.5px;
    line-height: 1.55;
    color: #f0f0f0;
    text-shadow: 0 1px 2px rgba(0, 0, 0, 0.85);
    word-break: break-word;
    margin: 4px 0 8px 0;
    user-select: text;
  }

  :global(.light-theme) .step-inter-text, :global(.light-theme) .code-assistant-text { color: #111111; text-shadow: none; }
  .step-inter-text :global(.md), .code-assistant-text :global(.md) { font-size: 13.5px; line-height: 1.55; }
  .step-inter-text :global(p) { margin: 3px 0; }

  .code-assistant-text {
    font-size: 13.5px;
    line-height: 1.55;
    color: #f0f0f0;
    text-shadow: 0 1px 3px rgba(0, 0, 0, 0.85), 0 0 12px rgba(0, 0, 0, 0.5);
    word-break: break-word;
    margin-top: 2px;
    user-select: text;
  }

  .code-typing-dots { display: flex; align-items: center; padding: 8px 0; }

  .code-docked-input {
    position: absolute;
    left: 0;
    right: 0;
    bottom: 0;
    z-index: 80;
    overflow: visible !important;
    padding: 10px 24px 16px;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: flex-end;
    gap: 8px;
    pointer-events: none;
  }

  .code-input-area.docked {
    width: 100%;
    max-width: 800px;
    position: relative;
    z-index: 80 !important;
    overflow: visible !important;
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

  .code-docked-input .input-pill.zcode {
    pointer-events: auto;
    background: rgba(24, 24, 24, 0.36);
    backdrop-filter: blur(12px);
    -webkit-backdrop-filter: blur(12px);
    box-shadow: 0 12px 36px rgba(0, 0, 0, 0.32);
  }

  :global(.light-theme) .code-docked-input .input-pill.zcode { background: rgba(240, 240, 240, 0.54); }

  :global(.project-picker) {
    position: fixed;
    width: 196px;
    z-index: 2000;
  }

  .picker-section { display: flex; flex-direction: column; gap: 1px; }
  .picker-row { position: relative; display: flex; align-items: center; border-radius: 15px; }
  .picker-row.active { background: rgba(255, 255, 255, 0.045); }

  .picker-item {
    width: 100%;
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 6px 9px;
    border-radius: 15px;
    background: none;
    border: none;
    color: #f4f4f5;
    font-family: var(--font-sans);
    font-size: 12px;
    font-weight: 450;
    cursor: pointer;
    text-align: left;
  }

  .picker-item:hover { color: #ffffff; }
  .picker-folder-icon { display: flex; align-items: center; justify-content: center; color: rgba(255, 255, 255, 0.7); flex-shrink: 0; }
  .picker-name { flex: 1; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .picker-check { display: flex; align-items: center; color: #ffffff; margin-left: auto; flex-shrink: 0; }
  .picker-del-btn { opacity: 0; pointer-events: none; border: none; background: none; color: rgba(255, 255, 255, 0.4); cursor: pointer; padding: 3px; margin-right: 4px; border-radius: 4px; display: flex; }
  .picker-row:hover .picker-del-btn { opacity: 1; pointer-events: auto; }
  .picker-del-btn:hover { color: #ff5566; background: rgba(255, 85, 102, 0.15); }
  .picker-error { font-size: 10.5px; color: #ff5566; padding: 3px 6px; }

  .scroll-anchor { height: 1px; }

  .attach-tray { display: flex; flex-direction: row; flex-wrap: wrap; gap: 6px; padding: 3px 0 8px 0; align-items: center; }
  .attach-chip { display: inline-flex; align-items: center; gap: 6px; height: 28px; padding: 3px 8px 3px 5px; border-radius: 9999px; background: rgba(255, 255, 255, 0.07); border: none; max-width: 220px; }
  .attach-chip.is-img { cursor: pointer; }
  .attach-chip-thumb { width: 20px; height: 20px; border-radius: 5px; object-fit: cover; }
  .attach-chip-icon { display: inline-flex; align-items: center; justify-content: center; width: 18px; height: 18px; color: #9e9e9e; padding-left: 2px; }
  .attach-chip-name { font-size: 12.5px; font-weight: 500; color: #f0f0f0; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .attach-chip-remove { display: inline-flex; align-items: center; justify-content: center; width: 16px; height: 16px; border-radius: 50%; background: transparent; border: none; color: #888888; cursor: pointer; transition: background 150ms ease, color 150ms ease, transform 200ms ease; }
  .attach-chip-remove:hover { background: rgba(255, 255, 255, 0.18); color: #ffffff; transform: rotate(90deg); }

  .image-preview-overlay { position: fixed; inset: 0; z-index: 99999; background: rgba(0, 0, 0, 0.88); backdrop-filter: blur(16px); border-radius: var(--win-radius, 14px); display: flex; align-items: center; justify-content: center; padding: 24px; user-select: none; }
  .image-preview-stage { display: flex; flex-direction: column; align-items: center; justify-content: center; }
  .image-preview-viewport { display: flex; align-items: center; justify-content: center; max-width: 88vw; max-height: 76vh; overflow: hidden; }
  .image-preview-img { max-width: 86vw; max-height: 76vh; object-fit: contain; border-radius: 14px; transition: transform 0.28s cubic-bezier(0.2, 0.8, 0.25, 1); }
  .image-preview-bar { margin-top: 18px; display: inline-flex; align-items: center; gap: 6px; padding: 5px 12px; border-radius: 9999px; background: rgba(38, 38, 38, 0.94); border: none; }
  .preview-action-btn { display: inline-flex; align-items: center; justify-content: center; width: 32px; height: 32px; border-radius: 50%; background: transparent; border: none; color: #cfcfcf; cursor: pointer; }
  .preview-action-btn:hover:not(:disabled) { background: rgba(255, 255, 255, 0.12); color: #ffffff; }
  .preview-action-btn:disabled { opacity: 0.35; cursor: not-allowed; }
  .preview-btn-icon { display: inline-flex; align-items: center; justify-content: center; }
  .preview-bar-div { width: 1px; height: 16px; background: rgba(255, 255, 255, 0.12); }

  .todo-list-view { display: flex; flex-direction: column; gap: 5px; }
  .todo-row { display: flex; align-items: flex-start; gap: 8px; font-size: 12px; color: #a1a1aa; line-height: 1.45; }
  .todo-row.done { color: #71717a; text-decoration: line-through; }
  .todo-row.done .todo-mark { color: rgba(255, 255, 255, 0.85); font-weight: 700; text-decoration: none; }
  .todo-row.active { color: #ffffff; font-weight: 500; }
  .todo-row.active .todo-mark { color: #ffffff; animation: toolPulse 1.1s ease-in-out infinite alternate; }
  .todo-mark { width: 14px; text-align: center; flex-shrink: 0; font-family: var(--font-mono); }

  .review-bar {
    margin-top: 10px;
    border-radius: 18px;
    background: rgba(28, 28, 28, 0.58);
    backdrop-filter: blur(20px);
    -webkit-backdrop-filter: blur(20px);
    border: none;
    padding: 6px 8px 6px 14px;
    box-shadow: 0 8px 26px rgba(0, 0, 0, 0.28);
    animation: tool-blur-in 280ms cubic-bezier(0.16, 1, 0.3, 1) both;
  }
  :global(.light-theme) .review-bar {
    background: rgba(242, 242, 246, 0.88);
    box-shadow: 0 6px 20px rgba(0, 0, 0, 0.08);
  }
  .review-bar-head { display: flex; align-items: center; justify-content: space-between; gap: 10px; }
  .review-summary-btn {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    border: none;
    background: transparent;
    color: rgba(255, 255, 255, 0.88);
    font-size: 12px;
    font-weight: 500;
    cursor: pointer;
    padding: 2px 0;
  }
  :global(.light-theme) .review-summary-btn { color: #18181b; }
  .rv-add { color: #4ade80; font-family: var(--font-mono); font-size: 11.5px; font-weight: 600; }
  .rv-rem { color: #f87171; font-family: var(--font-mono); font-size: 11.5px; font-weight: 600; }
  .review-chev { display: inline-flex; color: rgba(255, 255, 255, 0.5); transition: transform 220ms cubic-bezier(0.16, 1, 0.3, 1); }
  .review-chev.open { transform: rotate(180deg); }
  .review-action-btn {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 5px 12px;
    border-radius: 999px;
    border: none;
    background: rgba(255, 255, 255, 0.09);
    color: #ffffff;
    font-size: 11.5px;
    font-weight: 600;
    cursor: pointer;
    transition: background 180ms cubic-bezier(0.16, 1, 0.3, 1), color 180ms ease, transform 180ms ease;
  }
  .review-action-btn :global(svg) { transition: transform 220ms cubic-bezier(0.16, 1, 0.3, 1); }
  .review-action-btn:hover { background: #ffffff; color: #000000; transform: translateY(-0.5px); }
  .review-action-btn:hover :global(svg) { transform: scale(1.1); }
  :global(.light-theme) .review-action-btn { background: rgba(0, 0, 0, 0.07); color: #111111; }
  :global(.light-theme) .review-action-btn:hover { background: #111111; color: #ffffff; }
  .review-file-list { display: flex; flex-direction: column; gap: 2px; margin-top: 6px; padding-top: 6px; border-top: 1px solid rgba(255, 255, 255, 0.06); }
  .review-file-row {
    display: flex;
    align-items: center;
    gap: 7px;
    width: 100%;
    padding: 5px 7px;
    border: none;
    border-radius: 10px;
    background: transparent;
    text-align: left;
    cursor: pointer;
    font-size: 11.5px;
    color: #e4e4e7;
    transition: background 140ms ease;
  }
  .review-file-row:hover { background: rgba(255, 255, 255, 0.07); }
  :global(.light-theme) .review-file-row { color: #18181b; }
  :global(.light-theme) .review-file-row:hover { background: rgba(0, 0, 0, 0.05); }
  .rf-name { font-family: var(--font-mono); font-weight: 600; flex-shrink: 0; }
  .rf-path { font-family: var(--font-mono); font-size: 10.5px; color: rgba(255, 255, 255, 0.45); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; flex: 1; }
  :global(.light-theme) .rf-path { color: rgba(0, 0, 0, 0.45); }
  .rf-stats { display: inline-flex; gap: 5px; flex-shrink: 0; }

  .code-input-area { position: relative; z-index: 80 !important; overflow: visible !important; }

  @keyframes mention-blur-in {
    0% { opacity: 0; filter: blur(8px); transform: translateY(6px) scale(0.985); }
    100% { opacity: 1; filter: blur(0px); transform: translateY(0) scale(1); }
  }

  .mention-popover {
    position: absolute;
    left: 0;
    right: 0;
    bottom: calc(100% + 8px);
    width: 100%;
    max-height: 240px;
    overflow-y: auto;
    padding: 6px;
    border-radius: 22px;
    border: none;
    background: rgba(18, 18, 18, 0.94);
    backdrop-filter: blur(26px);
    -webkit-backdrop-filter: blur(26px);
    box-shadow: 0 18px 50px rgba(0, 0, 0, 0.62);
    display: flex;
    flex-direction: column;
    gap: 1px;
    z-index: 1700;
    pointer-events: auto;
    box-sizing: border-box;
    animation: mention-blur-in 220ms cubic-bezier(0.16, 1, 0.3, 1) both;
  }

  .mention-popover::-webkit-scrollbar { width: 5px; }
  .mention-popover::-webkit-scrollbar-thumb { background: rgba(255, 255, 255, 0.12); border-radius: 999px; }

  :global(.light-theme) .mention-popover {
    background: rgba(252, 252, 253, 0.96);
    box-shadow: 0 16px 40px rgba(0, 0, 0, 0.14);
  }

  .mention-group-label {
    padding: 4px 10px 3px;
    font-size: 10.5px;
    font-weight: 700;
    letter-spacing: 0.4px;
    color: rgba(255, 255, 255, 0.36);
    user-select: none;
  }

  :global(.light-theme) .mention-group-label {
    color: rgba(0, 0, 0, 0.45);
  }

  .mention-row {
    width: 100%;
    height: 32px;
    padding: 0 10px;
    border: none;
    border-radius: 12px;
    background: transparent;
    display: flex;
    align-items: center;
    gap: 8px;
    cursor: pointer;
    text-align: left;
    font-size: 12.5px;
    transition: background 150ms cubic-bezier(0.16, 1, 0.3, 1), transform 150ms ease;
  }

  .mention-row:hover,
  .mention-row.active {
    background: rgba(255, 255, 255, 0.08);
  }

  :global(.light-theme) .mention-row:hover,
  :global(.light-theme) .mention-row.active {
    background: rgba(0, 0, 0, 0.06);
  }

  .mention-icon {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    flex-shrink: 0;
  }

  .mention-name {
    font-family: var(--font-sans);
    font-weight: 500;
    color: rgba(255, 255, 255, 0.72);
    flex-shrink: 0;
  }

  .mention-name .hit {
    color: #ffffff;
    font-weight: 700;
  }

  :global(.light-theme) .mention-name {
    color: rgba(0, 0, 0, 0.68);
  }

  :global(.light-theme) .mention-name .hit {
    color: #000000;
    font-weight: 700;
  }

  .mention-dir {
    margin-left: 8px;
    font-family: var(--font-sans);
    font-size: 12px;
    color: rgba(255, 255, 255, 0.36);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  :global(.light-theme) .mention-dir {
    color: rgba(0, 0, 0, 0.4);
  }

  .single-working-row {
    display: flex;
    align-items: center;
    padding: 3px 0;
    user-select: none;
    cursor: default;
    pointer-events: none;
  }

  .header-plan-chip {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    height: 24px;
    margin-left: 6px;
    padding: 0 10px;
    border: none;
    border-radius: 999px;
    background: rgba(255, 255, 255, 0.08);
    backdrop-filter: blur(12px);
    -webkit-backdrop-filter: blur(12px);
    color: rgba(255, 255, 255, 0.86);
    font-family: var(--font-sans);
    font-size: 11.5px;
    font-weight: 600;
    cursor: pointer;
    transition: background 180ms ease, color 180ms ease, transform 180ms ease;
    animation: tool-state-morph 240ms cubic-bezier(0.16, 1, 0.3, 1) both;
    flex-shrink: 0;
  }

  .header-plan-chip:hover {
    background: rgba(255, 255, 255, 0.14);
    color: #ffffff;
  }

  .header-plan-chip:active {
    transform: scale(0.97);
  }

  :global(.light-theme) .header-plan-chip {
    background: rgba(0, 0, 0, 0.07);
    color: #181818;
  }

  :global(.light-theme) .header-plan-chip:hover {
    background: rgba(0, 0, 0, 0.12);
    color: #000000;
  }

  .plan-mini-ring {
    flex-shrink: 0;
  }

  .chat-plan-card {
    width: 100%;
    margin: 4px 0 8px;
    padding: 12px 14px;
    border-radius: 18px;
    border: none;
    background: rgba(28, 28, 28, 0.58);
    backdrop-filter: blur(22px);
    -webkit-backdrop-filter: blur(22px);
    box-shadow: 0 10px 30px rgba(0, 0, 0, 0.28);
    display: flex;
    flex-direction: column;
    gap: 8px;
    overflow: hidden;
    transform-origin: top center;
    box-sizing: border-box;
    animation: chat-plan-open 280ms cubic-bezier(0.16, 1, 0.3, 1) both;
  }

  .chat-plan-card.closing {
    animation: chat-plan-close 250ms cubic-bezier(0.55, 0, 0.85, 0.45) both;
  }

  :global(.light-theme) .chat-plan-card {
    background: rgba(235, 235, 235, 0.72);
    box-shadow: 0 6px 22px rgba(0, 0, 0, 0.08);
  }

  .chat-plan-card-head {
    width: 100%;
    padding: 0 0 2px;
    border: none;
    background: transparent;
    display: flex;
    align-items: center;
    gap: 8px;
    cursor: pointer;
    color: rgba(255, 255, 255, 0.88);
    font-family: var(--font-sans);
    text-align: left;
  }

  :global(.light-theme) .chat-plan-card-head {
    color: #111111;
  }

  .chat-plan-card-title {
    font-size: 12px;
    font-weight: 600;
    letter-spacing: 0.1px;
  }

  .plan-ring-wrap {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    flex-shrink: 0;
  }

  .plan-ring-fg {
    transition: stroke-dashoffset 450ms cubic-bezier(0.16, 1, 0.3, 1);
  }

  :global(.light-theme) .plan-ring-fg {
    stroke: #111111;
  }

  .plan-pill-count {
    font-family: var(--font-mono, monospace);
    font-size: 11px;
    font-weight: 600;
    color: rgba(255, 255, 255, 0.56);
    flex-shrink: 0;
  }

  :global(.light-theme) .plan-pill-count {
    color: rgba(0, 0, 0, 0.54);
  }

  .plan-pill-chev {
    margin-left: auto;
    display: inline-flex;
    color: rgba(255, 255, 255, 0.48);
    transition: transform 240ms cubic-bezier(0.16, 1, 0.3, 1), color 180ms ease;
    flex-shrink: 0;
  }

  .plan-pill-chev.open {
    transform: rotate(180deg);
    color: #ffffff;
  }

  :global(.light-theme) .plan-pill-chev {
    color: rgba(0, 0, 0, 0.48);
  }

  :global(.light-theme) .plan-pill-chev.open {
    color: #000000;
  }

  @keyframes chat-plan-open {
    0% { opacity: 0; filter: blur(8px); transform: translateY(-6px) scaleY(0.95); }
    100% { opacity: 1; filter: blur(0px); transform: translateY(0) scaleY(1); }
  }

  @keyframes chat-plan-close {
    0% { opacity: 1; filter: blur(0px); transform: translateY(0) scaleY(1); }
    100% { opacity: 0; filter: blur(8px); transform: translateY(-6px) scaleY(0.94); }
  }

  .chat-plan-rows {
    display: flex;
    flex-direction: column;
    gap: 7px;
  }

  .plan-row {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 2px 0;
    font-size: 12.5px;
    line-height: 1.4;
    animation: plan-row-in 300ms cubic-bezier(0.16, 1, 0.3, 1) both;
    animation-delay: calc(40ms + var(--row-i, 0) * 55ms);
  }

  .plan-row.closing {
    animation: plan-row-out 180ms cubic-bezier(0.6, 0, 0.85, 0.5) both;
    animation-delay: calc(var(--rev-i, 0) * 24ms);
  }

  @keyframes plan-row-in {
    0% { opacity: 0; filter: blur(6px); transform: translateX(-6px); }
    100% { opacity: 1; filter: blur(0px); transform: translateX(0); }
  }

  @keyframes plan-row-out {
    0% { opacity: 1; filter: blur(0px); transform: translateY(0); }
    100% { opacity: 0; filter: blur(6px); transform: translateY(4px); }
  }

  .pm-pending-ring {
    stroke-dasharray: 100;
    stroke-dashoffset: 100;
    transition: stroke-dashoffset 380ms cubic-bezier(0.16, 1, 0.3, 1);
  }

  .pm-pending-svg.visible .pm-pending-ring {
    stroke-dashoffset: 0;
  }

  .pm-skip-ring {
    opacity: 0.65;
  }

  .plan-row-ico {
    position: relative;
    width: 16px;
    height: 16px;
    flex-shrink: 0;
  }

  .pm-state {
    position: absolute;
    inset: 0;
    margin: auto;
    opacity: 0;
    filter: blur(3px);
    transform: scale(0.65);
    transition:
      opacity 300ms cubic-bezier(0.16, 1, 0.3, 1),
      filter 300ms cubic-bezier(0.16, 1, 0.3, 1),
      transform 340ms cubic-bezier(0.34, 1.4, 0.64, 1);
    pointer-events: none;
  }

  .pm-state.visible {
    opacity: 1;
    filter: blur(0px);
    transform: scale(1);
  }

  .pm-check-ring {
    opacity: 0.42;
    stroke-dasharray: 100;
    stroke-dashoffset: 100;
    transition: stroke-dashoffset 420ms cubic-bezier(0.16, 1, 0.3, 1);
  }

  .pm-check-tick {
    stroke-dasharray: 30;
    stroke-dashoffset: 30;
    transition: stroke-dashoffset 380ms cubic-bezier(0.16, 1, 0.3, 1) 120ms;
  }

  .pm-check-svg.visible .pm-check-ring { stroke-dashoffset: 0; }
  .pm-check-svg.visible .pm-check-tick { stroke-dashoffset: 0; }

  .plan-row-text-wrap {
    flex: 1;
    min-width: 0;
  }

  .plan-row-text {
    display: inline;
    color: rgba(255, 255, 255, 0.48);
    background-image: linear-gradient(rgba(255, 255, 255, 0.32), rgba(255, 255, 255, 0.32));
    background-position: 0% 55%;
    background-repeat: no-repeat;
    background-size: 0% 1px;
    transition:
      color 520ms cubic-bezier(0.16, 1, 0.3, 1),
      background-size 560ms cubic-bezier(0.16, 1, 0.3, 1) 100ms;
  }

  .plan-row.in_progress .plan-row-text {
    color: #ffffff;
    font-weight: 600;
  }

  .plan-row.paused .plan-row-text {
    color: rgba(255, 255, 255, 0.62);
  }

  .plan-row.completed .plan-row-text,
  .plan-row.skipped .plan-row-text {
    color: rgba(255, 255, 255, 0.34);
    background-size: 100% 1px;
  }

  :global(.light-theme) .plan-row-text {
    color: rgba(0, 0, 0, 0.48);
    background-image: linear-gradient(rgba(0, 0, 0, 0.28), rgba(0, 0, 0, 0.28));
  }
  :global(.light-theme) .plan-row.in_progress .plan-row-text { color: #111111; }
  :global(.light-theme) .plan-row.paused .plan-row-text { color: rgba(0, 0, 0, 0.62); }
  :global(.light-theme) .plan-row.completed .plan-row-text,
  :global(.light-theme) .plan-row.skipped .plan-row-text { color: rgba(0, 0, 0, 0.36); }

  .plan-morph-svg {
    overflow: visible;
    color: #ffffff;
  }

  :global(.light-theme) .plan-morph-svg {
    color: #111111;
  }

  .pm-dots-group {
    transform-origin: 9px 9px;
    animation: pm-dots-spin 3.6s cubic-bezier(0.45, 0, 0.55, 1) infinite;
  }

  .pm-dot {
    transform-origin: 9px 9px;
  }
  .pm-dot.d1 { animation: pm-d1 3.6s cubic-bezier(0.45, 0, 0.55, 1) infinite; }
  .pm-dot.d2 { animation: pm-d2 3.6s cubic-bezier(0.45, 0, 0.55, 1) infinite; }
  .pm-dot.d3 { animation: pm-d3 3.6s cubic-bezier(0.45, 0, 0.55, 1) infinite; }

  .pm-arc-group {
    transform-origin: 9px 9px;
    animation: pm-arc-rot 3.6s cubic-bezier(0.4, 0, 0.2, 1) infinite;
  }

  .pm-arc {
    animation: pm-arc-dash 3.6s cubic-bezier(0.45, 0, 0.55, 1) infinite;
  }

  @keyframes pm-dots-spin {
    0%, 14%   { transform: rotate(0deg); opacity: 1; }
    36%       { transform: rotate(210deg); opacity: 1; }
    43%, 84%  { transform: rotate(260deg); opacity: 0; }
    88%       { transform: rotate(360deg); opacity: 1; }
    100%      { transform: rotate(360deg); opacity: 1; }
  }

  @keyframes pm-d1 {
    0%, 14%   { transform: translate(0, 0) scale(1); }
    34%, 44%  { transform: translate(-1.1px, -2.8px) scale(0.95); }
    86%       { transform: translate(4.5px, 0) scale(0.75); }
    100%      { transform: translate(0, 0) scale(1); }
  }

  @keyframes pm-d2 {
    0%, 14%   { transform: translate(0, 0) scale(1); }
    34%, 44%  { transform: translate(5.6px, 0) scale(0.95); }
    86%       { transform: translate(0, 0) scale(0.75); }
    100%      { transform: translate(0, 0) scale(1); }
  }

  @keyframes pm-d3 {
    0%, 14%   { transform: translate(0, 0) scale(1); }
    34%, 44%  { transform: translate(-6.8px, 4.6px) scale(0.95); }
    86%       { transform: translate(-4.5px, 0) scale(0.75); }
    100%      { transform: translate(0, 0) scale(1); }
  }

  @keyframes pm-arc-rot {
    0%, 34%   { opacity: 0; transform: rotate(0deg); }
    40%       { opacity: 1; transform: rotate(60deg); }
    70%       { opacity: 1; transform: rotate(390deg); }
    85%       { opacity: 1; transform: rotate(455deg); }
    89%, 100% { opacity: 0; transform: rotate(455deg); }
  }

  @keyframes pm-arc-dash {
    0%, 36%   { stroke-dasharray: 10 100; stroke-dashoffset: 0; }
    52%       { stroke-dasharray: 64 100; stroke-dashoffset: -12; }
    70%       { stroke-dasharray: 34 100; stroke-dashoffset: -45; }
    86%       { stroke-dasharray: 3 100;  stroke-dashoffset: -92; }
    100%      { stroke-dasharray: 3 100;  stroke-dashoffset: -95; }
  }

  .stopped-info {
    display: inline-flex;
    align-items: center;
    gap: 7px;
    margin-top: 8px;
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