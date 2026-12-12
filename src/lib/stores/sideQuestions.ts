import { writable, get } from 'svelte/store';
import { cloudModel } from './config';
import { engine } from './engine';
import { getThinkingRequestParams } from './thinking';
import { modelSettings, buildSamplingPayload, getSamplingSupportMap } from './modelSettings';
import { openrouterStore } from './openrouterStore.svelte';
import { showNotchNotice, showNotchFromError } from './statusNotch';
import { mapAttachmentsForApi } from './chatStream';
import { splitThink } from '../markdown';
import type { ChatAttachment } from '../types';

export interface SideQuestionMessage {
  id: string;
  role: 'user' | 'assistant';
  content: string;
  quotedText?: string;
  reasoning?: string;
  attachments?: ChatAttachment[];
  timestamp: number;
  durationSecs?: number;
  error?: string;
  wasStopped?: boolean;
}

export interface SideQuestionSession {
  id: string;
  title: string;
  quotedText: string;
  sourceContext?: string;
  messages: SideQuestionMessage[];
  status: 'idle' | 'running' | 'completed' | 'error';
  isGenerating: boolean;
  activeTurnId: string | null;
  timerSecs: number;
}

export const sideQuestionsStore = writable<Record<string, SideQuestionSession>>({});

interface ActiveStreamMeta {
  sessionId: string;
  assistantMsgId: string;
  startedAt: number;
  rawContent: string;
  gotReasoningDelta: boolean;
  timerInterval: ReturnType<typeof setInterval>;
}

const activeStreams = new Map<string, ActiveStreamMeta>();
let listenersPromise: Promise<void> | null = null;

export function initSideQuestionListeners(): Promise<void> {
  if (listenersPromise) return listenersPromise;
  listenersPromise = (async () => {
    const { listen } = await import('@tauri-apps/api/event');

    await listen<{ delta?: string; kind?: string; client_stream_id?: string }>('stream-token', e => {
      const p = e.payload;
      const sid = p?.client_stream_id;
      if (!sid) return;
      const meta = activeStreams.get(sid);
      if (!meta) return;

      const delta = p.delta ?? '';
      if (!delta) return;

      if (p.kind === 'reasoning') {
        meta.gotReasoningDelta = true;
        sideQuestionsStore.update(all => {
          const sess = all[meta.sessionId];
          if (!sess) return all;
          const nextMsgs = sess.messages.map(m =>
            m.id === meta.assistantMsgId
              ? { ...m, reasoning: (m.reasoning || '') + delta }
              : m,
          );
          return { ...all, [meta.sessionId]: { ...sess, messages: nextMsgs } };
        });
        return;
      }

      meta.rawContent += delta;
      const parsed = splitThink(meta.rawContent);

      sideQuestionsStore.update(all => {
        const sess = all[meta.sessionId];
        if (!sess) return all;
        const nextMsgs = sess.messages.map(m => {
          if (m.id !== meta.assistantMsgId) return m;
          const nextReasoning = meta.gotReasoningDelta ? m.reasoning : (parsed.reasoning || m.reasoning || '');
          return {
            ...m,
            content: parsed.answer,
            reasoning: nextReasoning,
          };
        });
        return { ...all, [meta.sessionId]: { ...sess, messages: nextMsgs } };
      });
    });

    await listen<{ client_stream_id?: string }>('stream-done', e => {
      const sid = e.payload?.client_stream_id;
      if (!sid) return;
      const meta = activeStreams.get(sid);
      if (!meta) return;
      finishStream(sid, 'completed');
    });

    await listen<{ message?: string; client_stream_id?: string }>('stream-error', e => {
      const sid = e.payload?.client_stream_id;
      if (!sid) return;
      const meta = activeStreams.get(sid);
      if (!meta) return;
      const errMsg = e.payload?.message || 'Generation failed';
      finishStream(sid, 'error', errMsg);
    });
  })();
  return listenersPromise;
}

function finishStream(clientStreamId: string, finalStatus: 'completed' | 'error', errorMessage?: string, wasStopped?: boolean) {
  const meta = activeStreams.get(clientStreamId);
  if (!meta) return;
  clearInterval(meta.timerInterval);
  activeStreams.delete(clientStreamId);

  const isCancelled = Boolean(wasStopped || (errorMessage && errorMessage.toLowerCase().includes('cancelled')));
  const elapsed = Math.max(1, Math.round((Date.now() - meta.startedAt) / 1000));
  sideQuestionsStore.update(all => {
    const sess = all[meta.sessionId];
    if (!sess) return all;
    const nextMsgs = sess.messages.map(m =>
      m.id === meta.assistantMsgId
        ? {
            ...m,
            durationSecs: elapsed,
            ...(isCancelled ? { wasStopped: true } : errorMessage ? { error: errorMessage } : {}),
          }
        : m,
    );
    return {
      ...all,
      [meta.sessionId]: {
        ...sess,
        messages: nextMsgs,
        isGenerating: false,
        activeTurnId: null,
        status: isCancelled ? 'completed' : finalStatus,
      },
    };
  });
}

export function createSideQuestion(quotedText: string, sourceContext?: string): string {
  const cleanQuote = quotedText.trim();
  const oneLine = cleanQuote.replace(/\s+/g, ' ').trim();
  const title = oneLine ? (oneLine.length > 26 ? oneLine.slice(0, 26) + '…' : oneLine) : 'Side Question';
  const id = `sq_${Date.now()}_${Math.random().toString(36).slice(2, 6)}`;

  const session: SideQuestionSession = {
    id,
    title,
    quotedText: cleanQuote,
    sourceContext: sourceContext?.trim() || undefined,
    messages: [],
    status: 'idle',
    isGenerating: false,
    activeTurnId: null,
    timerSecs: 0,
  };

  sideQuestionsStore.update(all => ({ ...all, [id]: session }));
  void initSideQuestionListeners();
  return id;
}

export async function sendSideQuestionMessage(
  sessionId: string,
  text: string,
  attachments: ChatAttachment[] = [],
  quotedText?: string,
): Promise<boolean> {
  const sess = get(sideQuestionsStore)[sessionId];
  if (!sess || sess.isGenerating) return false;

  const trimmed = text.trim();
  const cleanQuote = quotedText?.trim() || '';
  if (!trimmed && attachments.length === 0 && !cleanQuote) return false;

  const cloud = (get(cloudModel) || '').trim();
  const eng = get(engine);
  if (!cloud && (!eng.running || !eng.running_model)) {
    showNotchNotice('No model active', 'Load a local model or select a cloud model first.', {
      kind: 'info',
      tag: 'side-question-notice',
    });
    return false;
  }

  await initSideQuestionListeners();

  const userMsgId = `squ_${Date.now()}_${Math.random().toString(36).slice(2, 5)}`;
  const assistantMsgId = `sqa_${Date.now()}_${Math.random().toString(36).slice(2, 5)}`;

  const userMsg: SideQuestionMessage = {
    id: userMsgId,
    role: 'user',
    content: trimmed,
    ...(cleanQuote ? { quotedText: cleanQuote } : {}),
    ...(attachments.length > 0 ? { attachments } : {}),
    timestamp: Date.now(),
  };

  const assistantMsg: SideQuestionMessage = {
    id: assistantMsgId,
    role: 'assistant',
    content: '',
    reasoning: '',
    timestamp: Date.now(),
  };

  const prevMessages = sess.messages;
  const startedAt = Date.now();

  const timerInterval = setInterval(() => {
    sideQuestionsStore.update(all => {
      const cur = all[sessionId];
      if (!cur || !cur.isGenerating) return all;
      return { ...all, [sessionId]: { ...cur, timerSecs: cur.timerSecs + 1 } };
    });
  }, 1000);

  activeStreams.set(assistantMsgId, {
    sessionId,
    assistantMsgId,
    startedAt,
    rawContent: '',
    gotReasoningDelta: false,
    timerInterval,
  });

  sideQuestionsStore.update(all => {
    const cur = all[sessionId];
    if (!cur) return all;
    return {
      ...all,
      [sessionId]: {
        ...cur,
        messages: [...cur.messages, userMsg, assistantMsg],
        isGenerating: true,
        activeTurnId: assistantMsgId,
        status: 'running',
        timerSecs: 1,
      },
    };
  });

  const payload: { role: string; content: string; attachments?: unknown[]; created_at?: number }[] = [];
  const sysParts = [
    'You are answering a focused side question from the user in Smills Code.',
    'Be concise, accurate, and directly address the quoted excerpt and user question.',
  ];
  if (sess.sourceContext) {
    sysParts.push(`<surrounding_context>\n${sess.sourceContext.slice(0, 4000)}\n</surrounding_context>`);
  }
  payload.push({ role: 'system', content: sysParts.join('\n\n') });

  const allUserAndAsst = [...prevMessages, userMsg];
  allUserAndAsst.forEach((m) => {
    if (m.role === 'assistant' && !m.content.trim()) return;
    let content = m.content;
    if (m.role === 'user' && m.quotedText) {
      content = `<quoted_excerpt>\n${m.quotedText}\n</quoted_excerpt>\n\n${content || 'Explain this excerpt.'}`;
    }
    const mappedAtts = mapAttachmentsForApi(m.attachments);
    const createdAt =
      m.role === 'user' && typeof m.timestamp === 'number' && Number.isFinite(m.timestamp) && m.timestamp > 0
        ? Math.trunc(m.timestamp)
        : undefined;
    payload.push({
      role: m.role,
      content,
      ...(mappedAtts ? { attachments: mappedAtts } : {}),
      ...(createdAt !== undefined ? { created_at: createdAt } : {}),
    });
  });

  try {
    const { invoke } = await import('@tauri-apps/api/core');
    const thinkingParams = getThinkingRequestParams(
      cloud || null,
      eng.running ? eng.running_model : null,
    );
    const ms = get(modelSettings);
    const openrouterId = cloud.startsWith('openrouter:') ? cloud.slice(11).trim() : '';
    const openrouterSupportedParams = openrouterId
      ? openrouterStore.models.find(m => m.id === openrouterId)?.supported_parameters ?? null
      : null;
    const sampling = buildSamplingPayload(
      ms.sampling,
      getSamplingSupportMap(cloud || null, openrouterSupportedParams),
    );

    await invoke('stream_generate', {
      messages: payload,
      projectRoot: null,
      project_root: null,
      ...(cloud ? { cloudModel: cloud, cloud_model: cloud } : {}),
      mode: 'chat',
      clientStreamId: assistantMsgId,
      client_stream_id: assistantMsgId,
      resetSlot: prevMessages.length === 0,
      reset_slot: prevMessages.length === 0,
      thinkingEnabled: thinkingParams.thinkingEnabled,
      thinking_enabled: thinkingParams.thinkingEnabled,
      thinkingEffort: thinkingParams.thinkingEffort,
      thinking_effort: thinkingParams.thinkingEffort,
      thinkingBudget: thinkingParams.thinkingBudget,
      thinking_budget: thinkingParams.thinkingBudget,
      sampling,
    });
    return true;
  } catch (err) {
    const errText = String(err || 'Failed to send side question');
    finishStream(assistantMsgId, 'error', errText);
    showNotchFromError(errText, 'chat', { tag: 'side-question-notice' });
    return false;
  }
}

export async function stopSideQuestion(sessionId: string): Promise<void> {
  const sess = get(sideQuestionsStore)[sessionId];
  if (!sess || !sess.isGenerating || !sess.activeTurnId) return;
  const turnId = sess.activeTurnId;
  try {
    const { invoke } = await import('@tauri-apps/api/core');
    await invoke('cancel_generate', {});
  } catch {}
  finishStream(turnId, 'completed', undefined, true);
}

export function removeSideQuestion(sessionId: string): void {
  for (const [streamId, meta] of activeStreams.entries()) {
    if (meta.sessionId === sessionId) {
      clearInterval(meta.timerInterval);
      activeStreams.delete(streamId);
    }
  }
  sideQuestionsStore.update(all => {
    if (!(sessionId in all)) return all;
    const next = { ...all };
    delete next[sessionId];
    return next;
  });
}
