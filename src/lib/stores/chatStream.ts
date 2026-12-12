import { writable, get } from 'svelte/store';
import { chatStore, activeConversation, activeChatProjectId, chatTitling, deriveTitle } from './chat';
import { findUserProject } from './projects';
import { appConfig, cloudModel } from './config';
import { engine } from './engine';
import { showNotchFromError } from './statusNotch';
import { getThinkingRequestParams } from './thinking';
import { splitThink } from '../markdown';
import { evaluateMath } from '../math';
import type { ChatAttachment, ChatMessage, RealStats, StreamTokenEvent } from '../types';

export interface ChatStreamSession {
  msgId: string;
  conversationId: string;
  mode: 'send' | 'regenerate' | 'external';
  rawContent: string;
  accumulatedAnswer: string;
  routedReasoningLen: number;
  routedAnswerLen: number;
  gotAnyToken: boolean;
  gotReasoning: boolean;
  sawInlineThink: boolean;
  resolveDone?: (stats: RealStats) => void;
  rejectDone?: (err: Error) => void;
}

export interface ChatUiCallbacks {
  scrollToBottom?: (force?: boolean) => void;
  scrollReasoning?: (msgId: string) => void;
  markBulbStopping?: (id: string) => void;
}

export const thinkingStartStore = writable<Record<string, number>>({});
export const thinkingDurStore = writable<Record<string, number>>({});
export const liveTokensStore = writable<Record<string, number>>({});
export const firstTokenTsStore = writable<Record<string, number>>({});
export const reasoningOpenStore = writable<Record<string, boolean>>({});
export const stoppedTypedStore = writable<Record<string, string>>({});
export const batchBuffersStore = writable<Record<string, string>>({});

const sessions = new Map<string, ChatStreamSession>();
const batchBuffers: Record<string, string> = {};
const batchTimers = new Map<string, ReturnType<typeof setTimeout>>();
const stoppedTimers = new Map<string, ReturnType<typeof setInterval>>();

let uiCallbacks: ChatUiCallbacks = {};
let listenersInitPromise: Promise<void> | null = null;
let fallbackActiveMsgId: string | null = null;
let activeStreamSource: 'chat' | 'spotlight' = 'chat';

export function registerChatUiCallbacks(cbs: ChatUiCallbacks) {
  uiCallbacks = cbs;
}

export function unregisterChatUiCallbacks() {
  uiCallbacks = {};
}

function shortenModelName(fileName: string | null): string {
  if (!fileName) return 'No Model';
  const name = fileName.replace(/\.gguf$/i, '');
  if (name.length > 20) {
    return name.slice(0, 18) + '...';
  }
  return name;
}

function isInCodeBlock(raw: string): boolean {
  const c = (raw.match(/```/g) || []).length;
  return c % 2 === 1;
}

export function flushBatch(assistantId: string, activeId: string) {
  const buf = batchBuffers[assistantId];
  if (!buf) return;
  chatStore.appendToLastAssistant(activeId, buf, 'content');
  batchBuffers[assistantId] = '';
  batchBuffersStore.update(b => {
    if (!b[assistantId]) return b;
    const next = { ...b };
    delete next[assistantId];
    return next;
  });
  const t = batchTimers.get(assistantId);
  if (t) {
    clearTimeout(t);
    batchTimers.delete(assistantId);
  }
  uiCallbacks.scrollToBottom?.();
}

function queueContentBatch(assistantId: string, activeId: string, text: string, rawForCodeCheck: string) {
  if (text.includes('```')) {
    if (batchBuffers[assistantId]) flushBatch(assistantId, activeId);
    chatStore.appendToLastAssistant(activeId, text, 'content');
    uiCallbacks.scrollToBottom?.();
    return;
  }
  if (isInCodeBlock(rawForCodeCheck)) {
    if (batchBuffers[assistantId]) flushBatch(assistantId, activeId);
    chatStore.appendToLastAssistant(activeId, text, 'content');
    uiCallbacks.scrollToBottom?.();
    return;
  }
  batchBuffers[assistantId] = (batchBuffers[assistantId] ?? '') + text;
  const buf = batchBuffers[assistantId];
  batchBuffersStore.update(b => ({ ...b, [assistantId]: buf }));
  const shouldFlush =
    buf.length >= 16 ||
    (buf.length >= 8 && /\s$/.test(buf)) ||
    /[.!?]\s$/.test(buf) ||
    buf.includes('\n');
  if (shouldFlush) {
    flushBatch(assistantId, activeId);
  } else if (!batchTimers.has(assistantId)) {
    const t = setTimeout(() => flushBatch(assistantId, activeId), 32);
    batchTimers.set(assistantId, t);
  }
}

export function freezeThinking(msgId: string, convId?: string) {
  const targetConvId =
    convId ??
    sessions.get(msgId)?.conversationId ??
    get(activeConversation)?.id;
  if (targetConvId) {
    chatStore.freezeActiveThinking(targetConvId, msgId);
    const conv = get(chatStore).conversations.find(c => c.id === targetConvId);
    const curMsg = conv?.messages.find(m => m.id === msgId);
    if (curMsg?.thinkingBlocks) {
      for (const tb of curMsg.thinkingBlocks) {
        uiCallbacks.markBulbStopping?.(tb.id);
      }
    }
    uiCallbacks.markBulbStopping?.(`${msgId}-tb-legacy`);
  }
  uiCallbacks.markBulbStopping?.(`${msgId}-tb-legacy`);
  thinkingDurStore.update(dur => {
    if (dur[msgId] !== undefined) return dur;
    const start = get(thinkingStartStore)[msgId];
    const nextDur = start !== undefined ? Math.max(1000, Date.now() - start) : 1000;
    return { ...dur, [msgId]: nextDur };
  });
}

export function typeStoppedText(msgId: string) {
  const full = 'The generation was stopped by you!';
  if (stoppedTimers.has(msgId)) clearInterval(stoppedTimers.get(msgId)!);
  let i = 0;
  stoppedTypedStore.update(s => ({ ...s, [msgId]: '' }));
  const iv = setInterval(() => {
    i++;
    stoppedTypedStore.update(s => ({ ...s, [msgId]: full.slice(0, i) }));
    if (i >= full.length) {
      clearInterval(iv);
      stoppedTimers.delete(msgId);
    }
  }, 22);
  stoppedTimers.set(msgId, iv);
}

function getSessionForEvent(payload: any): ChatStreamSession | null {
  const sid = payload?.client_stream_id as string | undefined;
  if (sid && sessions.has(sid)) {
    return sessions.get(sid)!;
  }
  if (!sid && fallbackActiveMsgId && sessions.has(fallbackActiveMsgId)) {
    return sessions.get(fallbackActiveMsgId)!;
  }
  return null;
}

function handleTokenEvent(payload: StreamTokenEvent & { mode?: string; client_stream_id?: string }) {
  if (payload?.mode && payload.mode !== 'chat') return;
  const session = getSessionForEvent(payload);
  if (!session) return;

  const { msgId, conversationId } = session;
  const { delta, kind } = payload;

  const countToken = () => {
    liveTokensStore.update(t => ({ ...t, [msgId]: (t[msgId] ?? 0) + 1 }));
    firstTokenTsStore.update(f => (f[msgId] ? f : { ...f, [msgId]: Date.now() }));
  };

  if (kind === 'reasoning') {
    if (!session.gotReasoning) {
      session.gotReasoning = true;
      thinkingStartStore.update(s => (s[msgId] === undefined ? { ...s, [msgId]: Date.now() } : s));
    }
    countToken();
    chatStore.appendToLastAssistant(conversationId, delta, 'reasoning');
    uiCallbacks.scrollReasoning?.(msgId);
    return;
  }

  countToken();
  session.rawContent += delta;

  const trimmed = session.rawContent.trimStart();
  if (
    !session.sawInlineThink &&
    trimmed.length > 0 &&
    trimmed.length < 7 &&
    '<think>'.startsWith(trimmed)
  ) {
    return;
  }

  const onFirstContent = () => {
    if (!session.gotAnyToken) {
      session.gotAnyToken = true;
      freezeThinking(msgId, conversationId);
      reasoningOpenStore.update(r => (r[msgId] ? { ...r, [msgId]: false } : r));
    }
    uiCallbacks.scrollToBottom?.();
  };

  const { reasoning, answer, sawThink } = splitThink(session.rawContent);
  if (sawThink) {
    if (!session.sawInlineThink) {
      session.sawInlineThink = true;
      session.gotReasoning = true;
      batchBuffers[msgId] = '';
      thinkingStartStore.update(s => (s[msgId] === undefined ? { ...s, [msgId]: Date.now() } : s));
      chatStore.appendToLastAssistant(conversationId, '', 'reasoning');
    }

    const closed = answer.length > 0 || session.rawContent.includes('</think>');
    const safeLen = closed
      ? reasoning.length
      : Math.max(session.routedReasoningLen, reasoning.length - '</think>'.length);
    if (safeLen > session.routedReasoningLen) {
      session.gotReasoning = true;
      chatStore.appendToLastAssistant(
        conversationId,
        reasoning.slice(session.routedReasoningLen, safeLen),
        'reasoning',
      );
      session.routedReasoningLen = safeLen;
      uiCallbacks.scrollReasoning?.(msgId);
    }
    if (answer.length > session.routedAnswerLen) {
      const slice = answer.slice(session.routedAnswerLen);
      queueContentBatch(msgId, conversationId, slice, session.rawContent);
      session.routedAnswerLen = answer.length;
      onFirstContent();
    }
  } else {
    const cleanRaw = session.rawContent.replace(/^\s*<\/(?:think|thought)>\s*/i, '');
    if (cleanRaw.length > session.routedAnswerLen) {
      const slice = cleanRaw.slice(session.routedAnswerLen);
      queueContentBatch(msgId, conversationId, slice, cleanRaw);
      session.routedAnswerLen = cleanRaw.length;
      onFirstContent();
    }
  }
  uiCallbacks.scrollToBottom?.();
}

function handleToolCallEvent(payload: any) {
  if (payload?.mode && payload.mode !== 'chat') return;
  const session = getSessionForEvent(payload);
  if (!session) return;

  const { msgId, conversationId } = session;
  if (batchBuffers[msgId]) flushBatch(msgId, conversationId);
  freezeThinking(msgId, conversationId);
  reasoningOpenStore.update(r => (r[msgId] ? { ...r, [msgId]: false } : r));

  if (session.sawInlineThink && !session.rawContent.includes('</think>')) {
    session.rawContent += '</think>\n';
    const { reasoning } = splitThink(session.rawContent);
    if (reasoning.length > session.routedReasoningLen) {
      chatStore.appendToLastAssistant(
        conversationId,
        reasoning.slice(session.routedReasoningLen),
        'reasoning',
      );
      session.routedReasoningLen = reasoning.length;
    }
  }

  const roundAns = session.sawInlineThink
    ? splitThink(session.rawContent).answer
    : session.rawContent;
  session.accumulatedAnswer += roundAns;

  session.rawContent = '';
  session.routedReasoningLen = 0;
  session.routedAnswerLen = 0;
  session.sawInlineThink = false;
  session.gotReasoning = false;

  if (payload.name === 'web_fetch' && (payload.url || payload.partial_content)) {
    chatStore.beginWebFetch(
      conversationId,
      msgId,
      payload.id,
      payload.url || payload.partial_content || '',
      payload.display_url,
    );
  } else if (payload.name === 'web_search') {
    const q = payload.query || payload.partial_content || '';
    chatStore.beginWebSearch(conversationId, msgId, payload.id, q);
  } else if (payload.name === 'web_search_multi') {
    chatStore.beginWebSearch(
      conversationId,
      msgId,
      payload.id,
      payload.query || '',
      payload.queries || (payload.partial_content ? [payload.partial_content] : []),
      payload.sub_results,
    );
  } else if (payload.name === 'calculator') {
    chatStore.beginCalculator(
      conversationId,
      msgId,
      payload.id,
      payload.expression || payload.partial_content || '',
    );
  }
  uiCallbacks.scrollToBottom?.();
}

function handleToolDeltaEvent(p: any) {
  if (p?.mode && p.mode !== 'chat') return;
  const session = getSessionForEvent(p);
  if (!session) return;

  const { msgId, conversationId } = session;
  if (p.name === 'web_fetch' && (p.url || p.partial_content)) {
    chatStore.beginWebFetch(
      conversationId,
      msgId,
      p.id,
      p.url || p.partial_content || '',
      p.display_url,
    );
  } else if (p.name === 'web_search') {
    chatStore.beginWebSearch(conversationId, msgId, p.id, p.query || p.partial_content || '');
  } else if (p.name === 'web_search_multi') {
    chatStore.beginWebSearch(
      conversationId,
      msgId,
      p.id,
      p.query || '',
      p.queries || [],
      p.sub_results,
    );
  } else if (p.name === 'calculator' && p.expression) {
    chatStore.beginCalculator(conversationId, msgId, p.id, p.expression);
  } else {
    return;
  }
  uiCallbacks.scrollToBottom?.();
}

function handleToolResultEvent(p: any) {
  if (p?.mode && p.mode !== 'chat') return;
  const session = getSessionForEvent(p);
  if (!session) return;

  const { msgId, conversationId } = session;
  if (p.name === 'web_fetch') {
    chatStore.completeWebFetch(
      conversationId,
      msgId,
      p.id,
      p.url || '',
      p.display_url || '',
      p.content,
      p.error ?? undefined,
    );
  } else if (p.name === 'web_search') {
    chatStore.completeWebSearch(conversationId, msgId, p.id, p.results || [], p.error ?? undefined);
  } else if (p.name === 'web_search_multi') {
    const allResults = (p.sub_results || []).flatMap((s: any) => s.results || []);
    chatStore.completeWebSearch(
      conversationId,
      msgId,
      p.id,
      allResults,
      p.error ?? undefined,
      p.sub_results,
      p.queries,
    );
  } else if (p.name === 'calculator') {
    const expr = (p.expression || '').trim();
    let res = p.result;
    if (expr) {
      try {
        const accurate = evaluateMath(expr);
        if (accurate && !accurate.startsWith('Error:')) res = accurate;
      } catch {}
    }
    chatStore.completeCalculator(conversationId, msgId, p.id, expr, res, p.error ?? undefined);
  }
  uiCallbacks.scrollToBottom?.();
}

function handleContentReplaceEvent(p: any) {
  if (p?.mode && p.mode !== 'chat') return;
  const session = getSessionForEvent(p);
  if (!session) return;

  session.rawContent = p.content ?? '';
  session.routedAnswerLen = Math.min(session.routedAnswerLen, session.rawContent.length);
  batchBuffers[session.msgId] = '';
  chatStore.setLastAssistantContent(session.conversationId, session.rawContent);
}

function handleDoneEvent(p: any) {
  if (p?.mode && p.mode !== 'chat') return;
  const session = getSessionForEvent(p);
  if (!session) return;

  const stats: RealStats = {
    model_name: p.model_name,
    total_time_ms: p.total_time_ms,
    prompt_tokens: p.prompt_tokens,
    completion_tokens: p.completion_tokens,
    tokens_per_sec: p.tokens_per_sec,
    ttft_ms: p.ttft_ms,
    cached_tokens: p.cached_tokens,
    cache_write_tokens: p.cache_write_tokens,
    cost_usd: p.cost_usd,
    last_round_prompt_tokens: p.last_round_prompt_tokens,
    last_round_cached_tokens: p.last_round_cached_tokens,
    last_round_tool_output_tokens: p.last_round_tool_output_tokens,
  };

  if (session.mode === 'external') {
    const { msgId, conversationId, rawContent, sawInlineThink } = session;
    if (batchBuffers[msgId]) flushBatch(msgId, conversationId);
    freezeThinking(msgId, conversationId);
    const parsed = splitThink(rawContent);
    const tailAns = sawInlineThink ? parsed.answer : parsed.answer || rawContent;
    const finalAnswer = session.accumulatedAnswer + tailAns;
    chatStore.finalizeAssistant(conversationId, {
      content: finalAnswer,
      reasoning: sawInlineThink ? parsed.reasoning : undefined,
      stats,
    });
    chatStore.setGenerating(false);
chatStore.flushSave();
    chatStore.flushSave();
    sessions.delete(msgId);
    if (fallbackActiveMsgId === msgId) fallbackActiveMsgId = null;
    uiCallbacks.scrollToBottom?.();
    checkAndTriggerAutoTitle(conversationId, finalAnswer);
    return;
  }

  session.resolveDone?.(stats);
}

function handleErrorEvent(p: any) {
  if (p?.mode && p.mode !== 'chat') return;
  const session = getSessionForEvent(p);
  if (!session) return;

  const err = new Error(p?.message || 'Generation failed.');
  if (session.mode === 'external') {
    const { msgId, conversationId, rawContent, sawInlineThink } = session;
    showNotchFromError(err.message, 'chat', { tag: 'chat-notice' });
    if (batchBuffers[msgId]) flushBatch(msgId, conversationId);
    freezeThinking(msgId, conversationId);
    const parsed = splitThink(rawContent);
    const tailAns = sawInlineThink ? parsed.answer : parsed.answer || '';
    chatStore.finalizeAssistant(conversationId, {
      content: session.accumulatedAnswer + tailAns,
      reasoning: sawInlineThink ? parsed.reasoning : undefined,
    });
    chatStore.setGenerating(false);
chatStore.flushSave();
    chatStore.flushSave();
    sessions.delete(msgId);
    if (fallbackActiveMsgId === msgId) fallbackActiveMsgId = null;
    return;
  }

  session.rejectDone?.(err);
}

export function initChatStreamListeners(selfSource: 'chat' | 'spotlight' = 'chat'): Promise<void> {
  activeStreamSource = selfSource;
  if (listenersInitPromise) return listenersInitPromise;
  listenersInitPromise = (async () => {
    const { listen } = await import('@tauri-apps/api/event');
    await listen<StreamTokenEvent>('stream-token', e => handleTokenEvent(e.payload as any));
    await listen<any>('stream-tool-call', e => handleToolCallEvent(e.payload));
    await listen<any>('stream-tool-delta', e => handleToolDeltaEvent(e.payload));
    await listen<any>('stream-tool-result', e => handleToolResultEvent(e.payload));
    await listen<{ content: string }>('stream-content-replace', e => handleContentReplaceEvent(e.payload));
    await listen<any>('stream-done', e => handleDoneEvent(e.payload));
    await listen<any>('stream-error', e => handleErrorEvent(e.payload));
    await listen<{
      source?: string;
      conversationId: string;
      userMsg: ChatMessage;
      assistantMsg: ChatMessage;
      assistantMsgId: string;
      assistantStartTs: number;
      title?: string;
    }>('smills-stream-start', event => {
      if (event.payload.source === activeStreamSource) return;
      const { conversationId, userMsg, assistantMsg, assistantMsgId, assistantStartTs, title } =
        event.payload;
      if (sessions.size > 0) return;
      chatStore.ensureConversation(conversationId, title || 'New Chat');
      chatStore.selectChat(conversationId);
      const conv = get(chatStore).conversations.find(c => c.id === conversationId);
      if (!conv?.messages?.some(m => m.id === userMsg.id)) {
        chatStore.addMessage(conversationId, userMsg);
      }
      if (!conv?.messages?.some(m => m.id === assistantMsg.id)) {
        chatStore.addMessage(conversationId, assistantMsg);
      }
      chatStore.setGenerating(true);
      thinkingStartStore.update(s => ({ ...s, [assistantMsgId]: assistantStartTs }));
      reasoningOpenStore.update(r => ({ ...r, [assistantMsgId]: false }));
      batchBuffers[assistantMsgId] = '';
      sessions.set(assistantMsgId, {
        msgId: assistantMsgId,
        conversationId,
        mode: 'external',
        rawContent: '',
        accumulatedAnswer: '',
        routedReasoningLen: 0,
        routedAnswerLen: 0,
        gotAnyToken: false,
        gotReasoning: false,
        sawInlineThink: false,
      });
      fallbackActiveMsgId = assistantMsgId;
      uiCallbacks.scrollToBottom?.(true);
    });
  })();
  return listenersInitPromise;
}

export function mapAttachmentsForApi(atts?: ChatAttachment[]) {
  if (!atts || atts.length === 0) return undefined;
  return atts.map(a => ({
    name: a.name,
    ext: a.ext,
    mime: a.mime,
    kind: a.kind,
    storagePath: a.storagePath,
    dataUrl: a.storagePath ? undefined : a.previewUrl,
    textContent: a.textContent,
    lineCount: a.lineCount,
  }));
}

export function buildCleanChatHistory(
  messages: ChatMessage[],
): { role: string; content: unknown; attachments?: unknown[]; created_at?: number }[] {
  const out: { role: string; content: unknown; attachments?: unknown[]; created_at?: number }[] = [];
  for (const m of messages) {
    if (!m || m.isStreaming || m.role === 'system') continue;
    const text = (m.content || '').trim();
    const hasTools =
      (m.webSearches && m.webSearches.length > 0) ||
      (m.webFetches && m.webFetches.length > 0) ||
      (m.calculators && m.calculators.length > 0);
    const hasAtts = Boolean(m.attachments && m.attachments.length > 0);
    if (!text && !hasTools && !hasAtts) continue;
    if (m.role === 'assistant' && !text) continue;
    const createdAt =
      m.role === 'user' && typeof m.timestamp === 'number' && Number.isFinite(m.timestamp) && m.timestamp > 0
        ? Math.trunc(m.timestamp)
        : undefined;
    if (
      m.role === 'user' &&
      out.length > 0 &&
      out[out.length - 1].role === 'user' &&
      typeof out[out.length - 1].content === 'string' &&
      typeof m.content === 'string' &&
      !out[out.length - 1].attachments?.length &&
      !hasAtts
    ) {
      out[out.length - 1].content = `${out[out.length - 1].content}\n\n${m.content}`;
      if (createdAt !== undefined) {
        out[out.length - 1].created_at = createdAt;
      }
      continue;
    }
    const mappedAtts = mapAttachmentsForApi(m.attachments);
    out.push({
      role: m.role,
      content: m.content,
      ...(mappedAtts ? { attachments: mappedAtts } : {}),
      ...(createdAt !== undefined ? { created_at: createdAt } : {}),
    });
  }
  return out;
}

export async function startChatGeneration(params: {
  convId: string;
  assistantMsgId: string;
  assistantStartTs: number;
  payload: { role: string; content: unknown; attachments?: unknown[]; created_at?: number }[];
  cloud: string;
  enabledTools?: string[];
  sampling?: Record<string, number | null>;
}): Promise<void> {
  await initChatStreamListeners();
  const { convId, assistantMsgId, assistantStartTs, payload, cloud, enabledTools, sampling } = params;

  thinkingStartStore.update(s => ({ ...s, [assistantMsgId]: assistantStartTs }));
  reasoningOpenStore.update(r => ({ ...r, [assistantMsgId]: false }));
  batchBuffers[assistantMsgId] = '';

  const session: ChatStreamSession = {
    msgId: assistantMsgId,
    conversationId: convId,
    mode: 'send',
    rawContent: '',
    accumulatedAnswer: '',
    routedReasoningLen: 0,
    routedAnswerLen: 0,
    gotAnyToken: false,
    gotReasoning: false,
    sawInlineThink: false,
  };
  sessions.set(assistantMsgId, session);
  fallbackActiveMsgId = assistantMsgId;

  const donePromise = new Promise<RealStats>((resolve, reject) => {
    session.resolveDone = resolve;
    session.rejectDone = reject;
  });

  let streamedSuccessfully = false;
  let streamErr: unknown = null;

  try {
    const { invoke } = await import('@tauri-apps/api/core');
    const convMeta = get(chatStore).conversations.find(c => c.id === convId);
    const userTurnsCount = (convMeta?.messages ?? []).filter(m => m.role === 'user').length;
    const chatProj = findUserProject(convMeta?.projectId ?? get(activeChatProjectId));
    const chatTitleVal = convMeta?.title && convMeta.title !== 'New Chat' ? convMeta.title : null;
    const eng = get(engine);
    const thinkingParams = getThinkingRequestParams(
      cloud || null,
      eng.running ? eng.running_model : null,
    );

    await invoke('stream_generate', {
      messages: payload,
      projectRoot: null,
      project_root: null,
      ...(cloud ? { cloudModel: cloud, cloud_model: cloud } : {}),
      mode: 'chat',
      clientStreamId: assistantMsgId,
      client_stream_id: assistantMsgId,
      resetSlot: userTurnsCount <= 1,
      reset_slot: userTurnsCount <= 1,
      projectName: chatProj?.name ?? null,
      project_name: chatProj?.name ?? null,
      projectInstructions: chatProj?.instructions || null,
      project_instructions: chatProj?.instructions || null,
      chatTitle: chatTitleVal,
      chat_title: chatTitleVal,
      thinkingEnabled: thinkingParams.thinkingEnabled,
      thinking_enabled: thinkingParams.thinkingEnabled,
      thinkingEffort: thinkingParams.thinkingEffort,
      thinking_effort: thinkingParams.thinkingEffort,
      thinkingBudget: thinkingParams.thinkingBudget,
      thinking_budget: thinkingParams.thinkingBudget,
      enabledTools: enabledTools ?? null,
      enabled_tools: enabledTools ?? null,
      sampling: sampling ?? null,
    });

    const finalStats = await donePromise;
    if (batchBuffers[assistantMsgId]) flushBatch(assistantMsgId, convId);
    freezeThinking(assistantMsgId, convId);
    const convAfter = get(chatStore).conversations.find(c => c.id === convId);
    const curMsg = convAfter?.messages.find(m => m.id === assistantMsgId);
    const parsed = splitThink(session.rawContent);
    const tailAns =
      (session.sawInlineThink ? parsed.answer : parsed.answer || session.rawContent) ||
      session.rawContent;
    const finalAnswer = session.accumulatedAnswer + tailAns;
    chatStore.finalizeAssistant(convId, {
      content: finalAnswer,
      reasoning: curMsg?.reasoning || (session.sawInlineThink ? parsed.reasoning : undefined),
      thinkingBlocks: curMsg?.thinkingBlocks,
      stats: finalStats,
    });
    chatStore.ensureAttempts(convId, assistantMsgId);
    streamedSuccessfully = true;
    checkAndTriggerAutoTitle(convId, finalAnswer);
  } catch (err) {
    streamErr = err;
    const isCancelled = String(streamErr).toLowerCase().includes('cancelled');
    if (isCancelled) {
      freezeThinking(assistantMsgId, convId);
      chatStore.ensureAttempts(convId, assistantMsgId);
      streamedSuccessfully = true;
    } else if (session.gotAnyToken || session.gotReasoning) {
      if (batchBuffers[assistantMsgId]) flushBatch(assistantMsgId, convId);
      freezeThinking(assistantMsgId, convId);
      const convPart = get(chatStore).conversations.find(c => c.id === convId);
      const curMsgPart = convPart?.messages.find(m => m.id === assistantMsgId);
      const parsed = splitThink(session.rawContent);
      const tailAns =
        (session.sawInlineThink ? parsed.answer : parsed.answer || session.rawContent) ||
        session.rawContent;
      chatStore.finalizeAssistant(convId, {
        content: session.accumulatedAnswer + tailAns,
        reasoning:
          curMsgPart?.reasoning || (session.sawInlineThink ? parsed.reasoning : undefined),
        thinkingBlocks: curMsgPart?.thinkingBlocks,
      });
      chatStore.ensureAttempts(convId, assistantMsgId);
      showNotchFromError(String(streamErr || 'Generation failed.'), 'chat', {
        suffixHint: 'Partial answer kept above.',
        tag: 'chat-notice',
      });
      streamedSuccessfully = true;
    } else {
      freezeThinking(assistantMsgId, convId);
      chatStore.resetLastMessage(convId);
      showNotchFromError(String(streamErr || (cloud ? 'Cloud request failed.' : 'Generation failed.')), 'chat', {
        tag: 'chat-notice',
      });
      streamedSuccessfully = true;
    }
  } finally {
    sessions.delete(assistantMsgId);
    if (fallbackActiveMsgId === assistantMsgId) fallbackActiveMsgId = null;
    if (streamedSuccessfully) {
      chatStore.finishWebSearches(convId, assistantMsgId);
      chatStore.finishWebFetches(convId, assistantMsgId);
      chatStore.finishCalculators(convId, assistantMsgId);
    }
    chatStore.setGenerating(false);
chatStore.flushSave();
    chatStore.flushSave();
    uiCallbacks.scrollToBottom?.();
  }
}

export async function regenerateChatMessage(params: {
  convId: string;
  assistantId: string;
  history: { role: string; content: unknown; attachments?: unknown[]; created_at?: number }[];
  cloud: string;
  enabledTools?: string[];
  sampling?: Record<string, number | null>;
}): Promise<void> {
  await initChatStreamListeners();
  const { convId, assistantId, history, cloud, enabledTools, sampling } = params;

  liveTokensStore.update(t => ({ ...t, [assistantId]: 0 }));
  firstTokenTsStore.update(f => ({ ...f, [assistantId]: 0 as unknown as number }));
  thinkingStartStore.update(s => ({ ...s, [assistantId]: Date.now() }));
  thinkingDurStore.update(d => {
    const next = { ...d };
    delete next[assistantId];
    return next;
  });
  batchBuffers[assistantId] = '';
  const bt = batchTimers.get(assistantId);
  if (bt) {
    clearTimeout(bt);
    batchTimers.delete(assistantId);
  }

  const session: ChatStreamSession = {
    msgId: assistantId,
    conversationId: convId,
    mode: 'regenerate',
    rawContent: '',
    accumulatedAnswer: '',
    routedReasoningLen: 0,
    routedAnswerLen: 0,
    gotAnyToken: false,
    gotReasoning: false,
    sawInlineThink: false,
  };
  sessions.set(assistantId, session);
  fallbackActiveMsgId = assistantId;

  const donePromise = new Promise<RealStats>((resolve, reject) => {
    session.resolveDone = resolve;
    session.rejectDone = reject;
  });

  chatStore.setGenerating(true);

  try {
    const { invoke } = await import('@tauri-apps/api/core');
    const convMeta = get(chatStore).conversations.find(c => c.id === convId);
    const userTurnsCount = history.filter(m => m.role === 'user').length;
    const chatProj = findUserProject(convMeta?.projectId ?? get(activeChatProjectId));
    const chatTitleVal = convMeta?.title && convMeta.title !== 'New Chat' ? convMeta.title : null;
    const eng = get(engine);
    const thinkingParams = getThinkingRequestParams(
      cloud || null,
      eng.running ? eng.running_model : null,
    );

    await invoke('stream_generate', {
      messages: history,
      projectRoot: null,
      project_root: null,
      ...(cloud ? { cloudModel: cloud, cloud_model: cloud } : {}),
      mode: 'chat',
      clientStreamId: assistantId,
      client_stream_id: assistantId,
      resetSlot: userTurnsCount <= 1,
      reset_slot: userTurnsCount <= 1,
      projectName: chatProj?.name ?? null,
      project_name: chatProj?.name ?? null,
      projectInstructions: chatProj?.instructions || null,
      project_instructions: chatProj?.instructions || null,
      chatTitle: chatTitleVal,
      chat_title: chatTitleVal,
      thinkingEnabled: thinkingParams.thinkingEnabled,
      thinking_enabled: thinkingParams.thinkingEnabled,
      thinkingEffort: thinkingParams.thinkingEffort,
      thinking_effort: thinkingParams.thinkingEffort,
      thinkingBudget: thinkingParams.thinkingBudget,
      thinking_budget: thinkingParams.thinkingBudget,
      enabledTools: enabledTools ?? null,
      enabled_tools: enabledTools ?? null,
      sampling: sampling ?? null,
    });

    const finalStats = await donePromise;
    if (batchBuffers[assistantId]) flushBatch(assistantId, convId);
    freezeThinking(assistantId, convId);
    const parsed = splitThink(session.rawContent);
    const tailAns = session.sawInlineThink ? parsed.answer : parsed.answer || session.rawContent;
    const finalAnswer = session.accumulatedAnswer + tailAns;
    chatStore.finalizeAssistant(convId, {
      content: finalAnswer,
      reasoning: session.sawInlineThink ? parsed.reasoning : undefined,
      stats: finalStats,
    });
    const convAfter = get(chatStore).conversations.find(c => c.id === convId);
    const curMsg = convAfter?.messages.find(m => m.id === assistantId);
    if (curMsg) {
      chatStore.ensureAttempts(convId, assistantId);
      chatStore.pushAttempt(convId, assistantId, {
        content: curMsg.content,
        reasoning: curMsg.reasoning,
        thinkingBlocks: curMsg.thinkingBlocks,
        webSearches: curMsg.webSearches,
        webFetches: curMsg.webFetches,
        calculators: curMsg.calculators,
        stats: curMsg.stats,
        timestamp: curMsg.timestamp,
      });
    }
  } catch (err) {
    const isCancelled = String(err).toLowerCase().includes('cancelled');
    if (isCancelled) {
      freezeThinking(assistantId, convId);
      chatStore.ensureAttempts(convId, assistantId);
    } else if (session.gotAnyToken || session.gotReasoning) {
      if (batchBuffers[assistantId]) flushBatch(assistantId, convId);
      freezeThinking(assistantId, convId);
      const parsed = splitThink(session.rawContent);
      const tailAns = session.sawInlineThink ? parsed.answer : parsed.answer || session.rawContent;
      chatStore.finalizeAssistant(convId, {
        content: session.accumulatedAnswer + tailAns,
        reasoning: session.sawInlineThink ? parsed.reasoning : undefined,
      });
      const convPart = get(chatStore).conversations.find(c => c.id === convId);
      const curMsg2 = convPart?.messages.find(m => m.id === assistantId);
      if (curMsg2) {
        chatStore.ensureAttempts(convId, assistantId);
        chatStore.pushAttempt(convId, assistantId, {
          content: curMsg2.content,
          reasoning: curMsg2.reasoning,
          thinkingBlocks: curMsg2.thinkingBlocks,
          webSearches: curMsg2.webSearches,
          webFetches: curMsg2.webFetches,
          calculators: curMsg2.calculators,
          stats: undefined,
          timestamp: curMsg2.timestamp,
        });
      }
      showNotchFromError(String(err || 'Generation failed.'), 'chat', {
        suffixHint: 'Partial answer kept above.',
        tag: 'chat-notice',
      });
    } else {
      freezeThinking(assistantId, convId);
      showNotchFromError(String(err || 'Regeneration failed.'), 'chat', {
        tag: 'chat-notice',
      });
    }
  } finally {
    sessions.delete(assistantId);
    if (fallbackActiveMsgId === assistantId) fallbackActiveMsgId = null;
    chatStore.finishWebSearches(convId, assistantId);
    chatStore.finishWebFetches(convId, assistantId);
    chatStore.finishCalculators(convId, assistantId);
    chatStore.setGenerating(false);
chatStore.flushSave();
    chatStore.flushSave();
    uiCallbacks.scrollToBottom?.();
  }
}

export async function stopChatGeneration() {
  try {
    const { invoke } = await import('@tauri-apps/api/core');
    await invoke('cancel_generate', {});
  } catch {}
  const conv = get(activeConversation);
  if (!conv) return;
  const streaming = [...conv.messages].reverse().find(m => m.isStreaming);
  if (!streaming) return;

  if (batchBuffers[streaming.id]) flushBatch(streaming.id, conv.id);
  freezeThinking(streaming.id, conv.id);
  chatStore.finishWebSearches(conv.id, streaming.id);
  chatStore.finishWebFetches(conv.id, streaming.id);
  chatStore.finishCalculators(conv.id, streaming.id);
  chatStore.setGenerating(false);
chatStore.flushSave();

  const elapsed = Date.now() - streaming.timestamp;
  const toks = get(liveTokensStore)[streaming.id] ?? 0;
  const firstTs = get(firstTokenTsStore)[streaming.id] ?? null;
  const rate = toks > 0 && firstTs ? toks / Math.max(0.3, (Date.now() - firstTs) / 1000) : 0;
  const cm = get(cloudModel);
  const eng = get(engine);
  const partialStats: RealStats = {
    model_name: cm
      ? cm.replace(/^(groq|gemini):/, '')
      : eng.running_model
        ? shortenModelName(eng.running_model)
        : 'local',
    total_time_ms: elapsed,
    prompt_tokens: streaming.stats?.prompt_tokens ?? 0,
    completion_tokens: toks,
    tokens_per_sec: rate,
    ttft_ms: firstTs ? firstTs - streaming.timestamp : undefined,
  };

  chatStore.finalizeAssistant(conv.id, {
    content: streaming.content,
    reasoning: streaming.reasoning,
    thinkingBlocks: streaming.thinkingBlocks,
    stats: partialStats,
    wasStopped: true,
  });

  chatStore.ensureAttempts(conv.id, streaming.id);
  const updatedConv = get(activeConversation);
  const updated = updatedConv?.messages.find(m => m.id === streaming.id);
  if (updated) {
    const idx = updated.attemptIndex ?? 0;
    if (updated.attempts && updated.attempts[idx]) {
      updated.attempts[idx].wasStopped = true;
    }
  }

  stoppedTypedStore.update(s => ({ ...s, [streaming.id]: '' }));
  setTimeout(() => typeStoppedText(streaming.id), 360);
}

export function checkAndTriggerAutoTitle(convId: string, answerText: string) {
  const conv = get(chatStore).conversations.find(c => c.id === convId);
  if (!conv) return;
  const userMsgs = conv.messages.filter(m => m.role === 'user');
  if (userMsgs.length !== 1) return;
  if (conv.title && conv.title !== 'New Chat' && conv.title !== 'Untitled chat') return;
  if (get(chatTitling)[convId]) return;

  const firstUserMsg = userMsgs[0];
  const userText =
    typeof firstUserMsg.content === 'string'
      ? firstUserMsg.content
      : Array.isArray(firstUserMsg.content)
        ? (firstUserMsg.content as any[]).find((p: any) => p.type === 'text')?.text || ''
        : '';
  if (!userText.trim()) return;

  void runTitleGeneration(convId, userText, answerText);
}

async function runTitleGeneration(convId: string, userText: string, assistantText: string) {
  if (get(appConfig).auto_generate_titles === false) {
    chatStore.updateConversationTitle(convId, deriveTitle(userText));
    return;
  }

  chatTitling.update(s => ({ ...s, [convId]: { stage: 'generating' } }));

  const sysMsg: ChatMessage = {
    id: 'title-gen-sys',
    role: 'system',
    content:
      'You are a chat title generator. Generate an extremely concise, descriptive, and punchy title (2 to 5 words, max 34 characters) summarizing the conversation.\n' +
      'Rules:\n' +
      '- Output ONLY the plain text title in a single line.\n' +
      '- Do NOT use thinking tags, explanations, markdown, or quotes.\n' +
      '- Do NOT use prefixes like "Title:" or "Topic:".\n' +
      '- Do NOT use punctuation at the end.\n' +
      '- Match the language of the conversation (Russian if Russian, English if English).\n\n' +
      'Examples:\n' +
      'User: Hi, can you suggest an apple charlotte recipe?\n' +
      'Assistant: For a classic charlotte you will need apples, eggs...\n' +
      'Title: Apple Charlotte Recipe\n\n' +
      'User: How to configure tailwind in Vite with Svelte 5?\n' +
      'Assistant: To install Tailwind CSS with Vite and Svelte 5...\n' +
      'Title: Tailwind in Vite Svelte\n\n' +
      'User: Write python code for web scraping using selenium\n' +
      'Assistant: Here is a ready script using webdriver...\n' +
      'Title: Python Web Scraping\n\n' +
      'User: What is quantum entanglement in simple terms?\n' +
      'Assistant: Quantum entanglement is a phenomenon...\n' +
      'Title: Quantum Entanglement\n\n' +
      'User: Hi\n' +
      'Assistant: Hi! How can I help you?\n' +
      'Title: Greeting\n\n' +
      'User: 2 + 2\n' +
      'Assistant: 2 + 2 = 4\n' +
      'Title: Math 2 + 2',
    timestamp: Date.now(),
  };

  const userTurn: ChatMessage = {
    id: 'title-gen-u',
    role: 'user',
    content: userText.slice(0, 400),
    timestamp: Date.now(),
  };

  const asstTurn: ChatMessage = {
    id: 'title-gen-a',
    role: 'assistant',
    content: (assistantText || '').slice(0, 400),
    timestamp: Date.now(),
  };

  const finalPrompt: ChatMessage = {
    id: 'title-gen-ask',
    role: 'user',
    content: 'Generate a short title (2-5 words) for this chat. Output title only:',
    timestamp: Date.now(),
  };

  let title = '';
  try {
    const { invoke } = await import('@tauri-apps/api/core');
    const cm = (get(cloudModel) || '').trim();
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
      title = res
        .trim()
        .replace(/^["'«»“]+|["'«»”]+$/g, '')
        .replace(/^[Tt]opic:\s*|^[Tt]itle:\s*/i, '')
        .trim();
    }
  } catch (err) {
    console.warn('Title auto-generation error:', err);
  }

  if (!title || title.length < 2) {
    title = deriveTitle(userText);
  }

  if (title.length > 34) {
    title = title.slice(0, 32).trim() + '...';
  }

  if (!get(chatStore).conversations.some(c => c.id === convId)) {
    chatTitling.update(s => {
      if (!s[convId]) return s;
      const next = { ...s };
      delete next[convId];
      return next;
    });
    return;
  }

  chatTitling.update(s => ({ ...s, [convId]: { stage: 'revealing', title } }));

  setTimeout(() => {
    if (get(chatStore).conversations.some(c => c.id === convId)) {
      chatStore.updateConversationTitle(convId, title);
    }
    chatTitling.update(s => {
      const next = { ...s };
      delete next[convId];
      return next;
    });
  }, 1400);
}
