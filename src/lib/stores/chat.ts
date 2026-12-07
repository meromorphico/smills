
import { writable, derived, get } from 'svelte/store';
import { invoke } from '@tauri-apps/api/core';
import { notifyGridPromptSent, notifyGridToken } from './gridFx';
import { deleteChatModelSettings } from './modelSettings';
import type {
  ChatMessage,
  Conversation,
  WebSource,
  WebSearchRun,
  WebFetchRun,
  FileWriteRun,
  CalculatorRun,
  ThinkingBlock,
  RealStats,
} from '../types';

const CHATS_KEY = 'smills_chats';


export const chatResetNonce = writable(0);
export const activeChatProjectId = writable<string | null>(null);

interface ChatState {
  conversations: Conversation[];
  activeConversationId: string | null;
  isGenerating: boolean;
}

function freezeActiveThinkingBlocks(blocks?: ThinkingBlock[]) {
  if (!blocks || !blocks.some(b => b.isStreaming)) return blocks;
  return blocks.map(b =>
    b.isStreaming
      ? { ...b, isStreaming: false, durationMs: b.durationMs ?? (Date.now() - b.startedAt) }
      : b,
  );
}

function loadInitial(coldBoot = false): ChatState {
  try {
    const raw = localStorage.getItem(CHATS_KEY);
    if (raw) {
      const parsed = JSON.parse(raw) as Partial<ChatState>;
      if (Array.isArray(parsed.conversations)) {
        const sanitizedConversations: Conversation[] = parsed.conversations.map(c => ({
          ...c,
          messages: Array.isArray(c.messages)
            ? c.messages.map(m => {
                const cleanMsg: ChatMessage = {
                  ...m,
                  isStreaming: coldBoot ? false : Boolean(m.isStreaming),
                };
                if (Array.isArray(cleanMsg.webSearches)) {
                  const seen = new Set<string>();
                  cleanMsg.webSearches = cleanMsg.webSearches
                    .filter(ws => {
                      if (!ws || !ws.id || seen.has(ws.id)) return false;
                      seen.add(ws.id);
                      return true;
                    })
                    .map(ws => ({
                      ...ws,
                      status: ws.status === 'searching' ? 'done' : ws.status,
                      results: Array.isArray(ws.results) ? ws.results : [],
                    }));
                }
                if (Array.isArray(cleanMsg.webFetches)) {
                  const seen = new Set<string>();
                  cleanMsg.webFetches = cleanMsg.webFetches
                    .filter(wf => {
                      if (!wf || !wf.id || seen.has(wf.id)) return false;
                      seen.add(wf.id);
                      return true;
                    })
                    .map(wf => ({
                      ...wf,
                      status: wf.status === 'fetching' ? 'done' : wf.status,
                    }));
                }
                if (Array.isArray(cleanMsg.fileWrites)) {
                  const seen = new Set<string>();
                  cleanMsg.fileWrites = cleanMsg.fileWrites
                    .filter(fw => {
                      if (!fw || !fw.id || seen.has(fw.id)) return false;
                      seen.add(fw.id);
                      return true;
                    })
                    .map(fw => ({
                      ...fw,
                      status: fw.status === 'writing' ? 'done' : fw.status,
                      content: fw.content || '',
                    }));
                }
                if (Array.isArray(cleanMsg.calculators)) {
                  const seen = new Set<string>();
                  cleanMsg.calculators = cleanMsg.calculators
                    .filter(calc => {
                      if (!calc || !calc.id || seen.has(calc.id)) return false;
                      seen.add(calc.id);
                      return true;
                    })
                    .map(calc => ({
                      ...calc,
                      status: calc.status === 'calculating' ? 'done' : calc.status,
                    }));
                }
                if (Array.isArray(cleanMsg.attempts)) {
                  cleanMsg.attempts = cleanMsg.attempts.map(att => {
                    if (!att) return att;
                    const cleanAtt = { ...att };
                    if (Array.isArray(cleanAtt.calculators)) {
                      const seen = new Set<string>();
                      cleanAtt.calculators = cleanAtt.calculators.filter(c => {
                        if (!c || !c.id || seen.has(c.id)) return false;
                        seen.add(c.id);
                        return true;
                      });
                    }
                    return cleanAtt;
                  });
                }
                return cleanMsg;
              })
            : [],
        }));

        let keptOneEmpty = false;
        const cleanedConversations = sanitizedConversations.filter(c => {
          const hasMsgs = Boolean(c.messages && c.messages.length > 0);
          if (hasMsgs) return true;
          if (!keptOneEmpty && (c.id === parsed.activeConversationId || sanitizedConversations[0]?.id === c.id)) {
            keptOneEmpty = true;
            return true;
          }
          return false;
        });

        return {
          conversations: cleanedConversations,
          activeConversationId: parsed.activeConversationId ?? cleanedConversations[0]?.id ?? null,
          isGenerating: false,
        };
      }
    }
  } catch {  }
  return { conversations: [], activeConversationId: null, isGenerating: false };
}

function sanitizeConversationsForStorage(conversations: Conversation[]): Conversation[] {
  return conversations.map(conv => ({
    ...conv,
    messages: conv.messages.map(msg => {
      if (!msg.attachments || msg.attachments.length === 0) return msg;
      return {
        ...msg,
        attachments: msg.attachments.map(att => {
          const compact = { ...att };
          if (compact.storagePath) {
            if (compact.previewUrl && compact.previewUrl.length > 32768) {
              delete compact.previewUrl;
            }
            if (compact.textContent && compact.textContent.length > 65536) {
              delete compact.textContent;
            }
            delete compact.chunks;
          }
          return compact;
        }),
      };
    }),
  }));
}

function parseChatStateFromRaw(raw: string, normalizeActive: boolean): { state: ChatState; savedAt: number } | null {
  try {
    const parsed = JSON.parse(raw);
    const savedAt = typeof parsed?.savedAt === 'number' && Number.isFinite(parsed.savedAt) ? parsed.savedAt : 0;
    const convs: Conversation[] = Array.isArray(parsed.conversations) ? parsed.conversations : [];
    const normalized: Conversation[] = convs.map((c: any) => ({
      ...c,
      messages: (c.messages ?? []).map((m: any) => ({
        ...m,
        isStreaming: false,
        thinkingBlocks: freezeActiveThinkingBlocks(m.thinkingBlocks),
        attempts: m.attempts
          ? m.attempts.map((a: any) => ({
              ...a,
              thinkingBlocks: freezeActiveThinkingBlocks(a.thinkingBlocks),
            }))
          : m.attempts,
      })),
    }));
    const validIds = new Set(normalized.map(c => c.id));
    let activeId = parsed.activeConversationId && validIds.has(parsed.activeConversationId)
      ? parsed.activeConversationId
      : (normalized[0]?.id ?? null);
    if (normalizeActive) {
      activeId = null;
    }
    return {
      state: {
        conversations: normalized,
        activeConversationId: activeId,
        isGenerating: false,
      },
      savedAt,
    };
  } catch {
    return null;
  }
}

function createChatStore() {
  const initialRaw = typeof localStorage !== 'undefined' ? localStorage.getItem(CHATS_KEY) : null;
  const initialParsed = initialRaw ? parseChatStateFromRaw(initialRaw, true) : null;
  const initialState: ChatState = initialParsed?.state ?? loadInitial(true);
  const store = writable<ChatState>(initialState);
  const { subscribe, update, set } = store;

  let saveTimer: ReturnType<typeof setTimeout> | null = null;
  let currentState: ChatState = initialState;
  let lastSavedAt = initialParsed?.savedAt ?? 0;
  let lastDiskWriteAt = 0;
  let inMemoryUpdatedAt = initialParsed?.savedAt ?? 0;
  let isHydratingFromDisk = false;
  let hasUserMutated = false;
  let initialSubFired = false;
  const deletedChatIds = new Set<string>();

  function buildSerializedPayload(s: ChatState, savedAt: number): string {
    return JSON.stringify({
      savedAt,
      conversations: sanitizeConversationsForStorage(s.conversations),
      activeConversationId: s.activeConversationId,
    });
  }

  function writeLocalStorageSafe(json: string) {
    if (typeof localStorage === 'undefined') return;
    try {
      localStorage.setItem(CHATS_KEY, json);
    } catch {  }
  }

  function writeDiskSafe(json: string) {
    if (typeof window === 'undefined') return;
    invoke('save_app_store', { key: 'chats', json }).catch(() => {});
  }

  function flushSave() {
    if (saveTimer) {
      clearTimeout(saveTimer);
      saveTimer = null;
    }
    const now = Math.max(Date.now(), lastSavedAt + 1);
    lastSavedAt = now;
    lastDiskWriteAt = now;
    inMemoryUpdatedAt = now;
    const json = buildSerializedPayload(currentState, now);
    writeLocalStorageSafe(json);
    writeDiskSafe(json);
  }

  function schedulePersist() {
    if (saveTimer) clearTimeout(saveTimer);
    saveTimer = setTimeout(() => {
      saveTimer = null;
      const now = Math.max(Date.now(), lastSavedAt + 1);
      lastSavedAt = now;
      const json = buildSerializedPayload(currentState, now);
      writeLocalStorageSafe(json);
      if (now - lastDiskWriteAt >= 600) {
        lastDiskWriteAt = now;
        writeDiskSafe(json);
      }
    }, 350);
  }

  store.subscribe(s => {
    currentState = s;
    if (!initialSubFired) {
      initialSubFired = true;
      return;
    }
    if (!isHydratingFromDisk) {
      hasUserMutated = true;
      inMemoryUpdatedAt = Math.max(Date.now(), inMemoryUpdatedAt);
      schedulePersist();
    }
  });

  if (typeof window !== 'undefined') {
    window.addEventListener('storage', e => {
      if (e.key === CHATS_KEY) {
        if (currentState.isGenerating) return;
        const fresh = loadInitial(false);
        set(fresh);
      }
    });
    window.addEventListener('beforeunload', () => flushSave());
    window.addEventListener('pagehide', () => flushSave());
    document.addEventListener('visibilitychange', () => {
      if (document.hidden) flushSave();
    });

    invoke<string | null>('load_app_store', { key: 'chats' })
      .then(diskRaw => {
        if (!diskRaw) return;
        const diskParsed = parseChatStateFromRaw(diskRaw, true);
        if (!diskParsed) return;
        if (currentState.isGenerating || hasUserMutated) return;
        if (inMemoryUpdatedAt > diskParsed.savedAt) return;
        if (diskParsed.savedAt > lastSavedAt || currentState.conversations.length === 0) {
          isHydratingFromDisk = true;
          lastSavedAt = diskParsed.savedAt;
          inMemoryUpdatedAt = diskParsed.savedAt;
          set(diskParsed.state);
          isHydratingFromDisk = false;
          writeLocalStorageSafe(buildSerializedPayload(diskParsed.state, diskParsed.savedAt));
        }
      })
      .catch(() => {});
  }

  return {
    subscribe,
    flushSave,
    reloadFromStorage() {
      if (currentState.isGenerating) return;
      const fresh = loadInitial(false);
      set(fresh);
    },

    selectChat(id: string) {
      chatResetNonce.update(n => n + 1);
      update(state => {
        const found = state.conversations.find(c => c.id === id);
        activeChatProjectId.set(found?.projectId ?? null);
        return { ...state, activeConversationId: id };
      });
    },

    newConversation(projectId?: string | null, options?: { forceNew?: boolean }) {
      chatResetNonce.update(n => n + 1);
      const targetProjectId = projectId !== undefined ? projectId : get(activeChatProjectId);
      if (projectId !== undefined) {
        activeChatProjectId.set(projectId);
      }
      let reusedId: string | null = null;
      update(state => {
        if (!options?.forceNew) {
          const active = state.conversations.find(c => c.id === state.activeConversationId);
          if (active && (!active.messages || active.messages.length === 0)) {
            reusedId = active.id;
            if ((active.projectId ?? null) === (targetProjectId ?? null)) {
              return state;
            }
            return {
              ...state,
              conversations: state.conversations.map(c =>
                c.id === active.id ? { ...c, projectId: targetProjectId ?? null } : c,
              ),
            };
          }

          const existingEmpty = state.conversations.find(
            c => (!c.messages || c.messages.length === 0) && (c.projectId ?? null) === (targetProjectId ?? null),
          );
          if (existingEmpty) {
            reusedId = existingEmpty.id;
            return {
              ...state,
              activeConversationId: existingEmpty.id,
            };
          }
        }

        const id = crypto.randomUUID();
        reusedId = id;
        const convo: Conversation = {
          id,
          title: 'New Chat',
          messages: [],
          created_at: Date.now(),
          updated_at: Date.now(),
          projectId: targetProjectId ?? null,
        };
        return {
          ...state,
          conversations: options?.forceNew
            ? [convo, ...state.conversations]
            : [convo, ...state.conversations.filter(c => c.messages && c.messages.length > 0)],
          activeConversationId: id,
        };
      });
      return reusedId!;
    },

    ensureConversation(id: string, title?: string) {
      const targetProjectId = get(activeChatProjectId);
      update(state => {
        if (state.conversations.some(c => c.id === id)) {
          return { ...state, activeConversationId: id };
        }
        const newConv: Conversation = {
          id,
          title: title || 'New Chat',
          messages: [],
          created_at: Date.now(),
          updated_at: Date.now(),
          projectId: targetProjectId ?? null,
        };
        return {
          ...state,
          conversations: [newConv, ...state.conversations],
          activeConversationId: id,
        };
      });
    },

    updateConversationTitle(id: string, title: string) {
      if (deletedChatIds.has(id)) return;
      const clean = title.replace(/\s+/g, ' ').trim().slice(0, 28);
      update(state => ({
        ...state,
        conversations: state.conversations.map(c =>
          c.id === id ? { ...c, title: clean || c.title || 'Untitled chat', updated_at: Date.now() } : c,
        ),
      }));
      flushSave();
    },

    renameChat(id: string, title: string) {
      if (deletedChatIds.has(id)) return;
      const clean = title.replace(/\s+/g, ' ').trim().slice(0, 28);
      update(state => ({
        ...state,
        conversations: state.conversations.map(c =>
          c.id === id ? { ...c, title: clean || 'Untitled chat' } : c,
        ),
      }));
      flushSave();
    },

    togglePin(id: string) {
      update(state => ({
        ...state,
        conversations: state.conversations.map(c =>
          c.id === id ? { ...c, pinned: !c.pinned } : c,
        ),
      }));
    },

    deleteChat(id: string) {
      deletedChatIds.add(id);
      deleteChatModelSettings(id);
      chatTitling.update(s => {
        if (!s[id]) return s;
        const next = { ...s };
        delete next[id];
        return next;
      });
      update(state => {
        const conversations = state.conversations.filter(c => c.id !== id);
        let activeConversationId = state.activeConversationId;
        if (activeConversationId === id) {
          activeConversationId = conversations[0]?.id ?? null;
          const nextConv = conversations.find(c => c.id === activeConversationId);
          activeChatProjectId.set(nextConv?.projectId ?? null);
        }
        return { ...state, conversations, activeConversationId };
      });
      flushSave();
    },

    moveChatToProject(chatId: string, projectId: string | null) {
      update(state => {
        if (state.activeConversationId === chatId) {
          activeChatProjectId.set(projectId ?? null);
        }
        return {
          ...state,
          conversations: state.conversations.map(c =>
            c.id === chatId ? { ...c, projectId: projectId ?? null, updated_at: Date.now() } : c,
          ),
        };
      });
    },

    detachAllChatsFromProject(projectId: string) {
      update(state => ({
        ...state,
        conversations: state.conversations.map(c =>
          c.projectId === projectId ? { ...c, projectId: null } : c,
        ),
      }));
      if (get(activeChatProjectId) === projectId) {
        activeChatProjectId.set(null);
      }
      flushSave();
    },

    deleteAllChatsInProject(projectId: string) {
      let removedIds: string[] = [];
      update(state => {
        removedIds = state.conversations.filter(c => c.projectId === projectId).map(c => c.id);
        if (removedIds.length === 0) return state;
        const removedSet = new Set(removedIds);
        const conversations = state.conversations.filter(c => !removedSet.has(c.id));
        let activeConversationId = state.activeConversationId;
        if (activeConversationId && removedSet.has(activeConversationId)) {
          activeConversationId = conversations[0]?.id ?? null;
          const nextConv = conversations.find(c => c.id === activeConversationId);
          activeChatProjectId.set(nextConv?.projectId ?? null);
        }
        return { ...state, conversations, activeConversationId };
      });
      if (removedIds.length > 0) {
        for (const id of removedIds) {
          deletedChatIds.add(id);
          deleteChatModelSettings(id);
        }
        chatTitling.update(s => {
          let changed = false;
          const next = { ...s };
          for (const id of removedIds) {
            if (next[id]) {
              delete next[id];
              changed = true;
            }
          }
          return changed ? next : s;
        });
        flushSave();
      }
    },

    addMessage(conversationId: string, message: ChatMessage) {
      if (message.role === 'user') {
        notifyGridPromptSent();
      }
      update(state => ({
        ...state,
        conversations: state.conversations.map(c => {
          if (c.id !== conversationId) return c;
          const title = c.title || 'New Chat';
          return { ...c, title, messages: [...c.messages, message], updated_at: Date.now() };
        }),
      }));
    },

    updateLastAssistantMessage(
      conversationId: string,
      content: string,
      stats?: ChatMessage['stats'],
      streaming = false,
    ) {
      update(state => ({
        ...state,
        conversations: state.conversations.map(c =>
          c.id === conversationId
            ? {
                ...c,
                messages: c.messages.map((m, i) =>
                  i === c.messages.length - 1 && m.role === 'assistant'
                    ? { ...m, content, stats, isStreaming: streaming }
                    : m,
                ),
              }
            : c,
        ),
      }));
    },


    appendToLastAssistant(conversationId: string, delta: string, kind: 'content' | 'reasoning') {
      update(state => ({
        ...state,
        conversations: state.conversations.map(c => {
          if (c.id !== conversationId) return c;
          const msgs = [...c.messages];
          const last = msgs[msgs.length - 1];
          if (!last || last.role !== 'assistant') return c;
          if (kind === 'reasoning') {
            const rawReasoning = (last.reasoning ?? '') + delta;
            let blocks = last.thinkingBlocks ? [...last.thinkingBlocks] : [];
            const activeIdx = blocks.findIndex(b => b.isStreaming);
            if (activeIdx >= 0) {
              blocks[activeIdx] = {
                ...blocks[activeIdx],
                content: blocks[activeIdx].content + delta,
              };
            } else {
              const newBlock: ThinkingBlock = {
                id: `${last.id}-tb-${blocks.length}`,
                content: delta,
                startedAt: Date.now(),
                isStreaming: true,
              };
              blocks.push(newBlock);
            }
            msgs[msgs.length - 1] = {
              ...last,
              reasoning: rawReasoning,
              thinkingBlocks: blocks,
            };
          } else {
            if (delta) notifyGridToken();
            const blocks = freezeActiveThinkingBlocks(last.thinkingBlocks);
            msgs[msgs.length - 1] = {
              ...last,
              content: last.content + delta,
              thinkingBlocks: blocks,
            };
          }
          return { ...c, messages: msgs };
        }),
      }));
    },


    finalizeAssistant(
      conversationId: string,
      patch: {
        content?: string;
        reasoning?: string;
        thinkingBlocks?: ThinkingBlock[];
        stats?: ChatMessage['stats'];
        wasStopped?: boolean;
      },
    ) {
      update(state => ({
        ...state,
        conversations: state.conversations.map(c => {
          if (c.id !== conversationId) return c;
          const msgs = [...c.messages];
          const last = msgs[msgs.length - 1];
          if (!last || last.role !== 'assistant') return c;
          const next: ChatMessage = { ...last, isStreaming: false };
          if (patch.content !== undefined) next.content = patch.content;
          if (patch.reasoning !== undefined) next.reasoning = patch.reasoning;
          if (patch.thinkingBlocks !== undefined) next.thinkingBlocks = patch.thinkingBlocks;
          next.thinkingBlocks = freezeActiveThinkingBlocks(next.thinkingBlocks);
          if (patch.stats) next.stats = patch.stats;
          if (patch.wasStopped !== undefined) next.wasStopped = patch.wasStopped;
          msgs[msgs.length - 1] = next;
          return { ...c, messages: msgs };
        }),
      }));
    },


    freezeActiveThinking(conversationId: string, messageId: string) {
      update(state => ({
        ...state,
        conversations: state.conversations.map(c =>
          c.id === conversationId
            ? {
                ...c,
                messages: c.messages.map(m =>
                  m.id === messageId && m.role === 'assistant'
                    ? { ...m, thinkingBlocks: freezeActiveThinkingBlocks(m.thinkingBlocks) }
                    : m,
                ),
              }
            : c,
        ),
      }));
    },


    setLastAssistantContent(conversationId: string, content: string) {
      update(state => ({
        ...state,
        conversations: state.conversations.map(c => {
          if (c.id !== conversationId) return c;
          const msgs = [...c.messages];
          const last = msgs[msgs.length - 1];
          if (!last || last.role !== 'assistant') return c;
          msgs[msgs.length - 1] = { ...last, content };
          return { ...c, messages: msgs };
        }),
      }));
    },


    beginWebSearch(
      conversationId: string,
      messageId: string,
      id: string,
      query: string,
      queries?: string[],
      subResults?: any[],
    ) {
      update(state => ({
        ...state,
        conversations: state.conversations.map(c =>
          c.id === conversationId
            ? {
                ...c,
                messages: c.messages.map(m => {
                  if (m.id !== messageId || m.role !== 'assistant') return m;
                  const thinkingBlocks = freezeActiveThinkingBlocks(m.thinkingBlocks);
                  const existing = m.webSearches ?? [];


                  const normQueries: string[] | undefined = Array.isArray(queries) && queries.length > 0
                    ? [...queries]
                    : undefined;
                  let normQuery = typeof query === 'string' ? query.trim() : '';

                  if (normQueries && normQueries.length > 0 && !normQuery) {
                    normQuery = normQueries[0];
                  }

                  const idx = existing.findIndex(
                    r => r.id === id || r.id === 'call_stream_live' || id === 'call_stream_live'
                  );

                  if (idx >= 0) {
                    const copy = [...existing];
                    const prev = copy[idx];
                    const mergedQueries = normQueries && normQueries.length > 0
                      ? normQueries
                      : prev.queries;
                    const mergedQuery = normQuery || (mergedQueries?.[0] ?? prev.query);

                    copy[idx] = {
                      ...prev,
                      id,
                      query: mergedQuery,
                      queries: mergedQueries,
                      subResults: subResults || prev.subResults,
                      textBefore: prev.textBefore ?? (m.content || ''),
                    };
                    return { ...m, thinkingBlocks, webSearches: copy };
                  }

                  return {
                    ...m,
                    thinkingBlocks,
                    webSearches: [
                      ...existing,
                      {
                        id,
                        query: normQuery,
                        queries: normQueries,
                        subResults,
                        results: [],
                        status: 'searching' as const,
                        startedAt: Date.now(),
                        textBefore: m.content || '',
                      },
                    ],
                  };
                }),
              }
            : c,
        ),
      }));
    },


    completeWebSearch(
      conversationId: string,
      messageId: string,
      toolId: string,
      results: WebSource[],
      error?: string,
      subResults?: any[],
      queries?: string[],
    ) {
      update(state => ({
        ...state,
        conversations: state.conversations.map(c =>
          c.id === conversationId
            ? {
                ...c,
                messages: c.messages.map(m =>
                  m.id === messageId && m.role === 'assistant'
                    ? {
                        ...m,
                        webSearches: (m.webSearches ?? []).map(r =>
                          r.id === toolId ||
                          toolId === 'call_stream_live' ||
                          r.id === 'call_stream_live' ||
                          (m.webSearches?.length === 1 && r.status === 'searching')
                            ? {
                                ...r,
                                id: toolId,
                                results,
                                subResults: subResults || r.subResults,
                                queries: queries && queries.length > 0 ? queries : r.queries,
                                query: (queries && queries.length > 0 ? queries[0] : r.query) || r.query,
                                error: error ?? undefined,
                                status: (error && results.length === 0 && (!subResults || subResults.length === 0)
                                  ? 'error'
                                  : 'done') as WebSearchRun['status'],
                                finishedAt: Date.now(),
                              }
                            : r,
                        ),
                      }
                    : m,
                ),
              }
            : c,
        ),
      }));
    },


    finishWebSearches(conversationId: string, messageId: string) {
      update(state => ({
        ...state,
        conversations: state.conversations.map(c =>
          c.id === conversationId
            ? {
                ...c,
                messages: c.messages.map(m =>
                  m.id === messageId &&
                  m.role === 'assistant' &&
                  m.webSearches?.some(r => r.status === 'searching')
                    ? {
                        ...m,
                        webSearches: m.webSearches!.map(r =>
                          r.status === 'searching'
                            ? {
                                ...r,
                                status: 'error' as const,
                                error: 'search did not complete',
                                finishedAt: Date.now(),
                              }
                            : r,
                        ),
                      }
                    : m,
                ),
              }
            : c,
        ),
      }));
    },


    beginWebFetch(
      conversationId: string,
      messageId: string,
      id: string,
      url: string,
      displayUrl?: string,
    ) {
      update(state => ({
        ...state,
        conversations: state.conversations.map(c =>
          c.id === conversationId
            ? {
                ...c,
                messages: c.messages.map(m => {
                  if (m.id !== messageId || m.role !== 'assistant') return m;
                  const thinkingBlocks = freezeActiveThinkingBlocks(m.thinkingBlocks);
                  const existing = m.webFetches ?? [];
                  const cleanDisplay =
                    displayUrl || url.trim().replace(/^https?:\/\//, '').replace(/^www\./, '');
                  const idx = existing.findIndex(r => r.id === id);
                  if (idx >= 0) {
                    const copy = [...existing];
                    copy[idx] = {
                      ...copy[idx],
                      url: url || copy[idx].url,
                      displayUrl: cleanDisplay || copy[idx].displayUrl,
                      textBefore: copy[idx].textBefore ?? (m.content || ''),
                    };
                    return { ...m, thinkingBlocks, webFetches: copy };
                  }
                  return {
                    ...m,
                    thinkingBlocks,
                    webFetches: [
                      ...existing,
                      {
                        id,
                        url,
                        displayUrl: cleanDisplay,
                        status: 'fetching' as const,
                        startedAt: Date.now(),
                        textBefore: m.content || '',
                      },
                    ],
                  };
                }),
              }
            : c,
        ),
      }));
    },


    completeWebFetch(
      conversationId: string,
      messageId: string,
      toolId: string,
      url: string,
      displayUrl: string,
      content?: string,
      error?: string,
    ) {
      update(state => ({
        ...state,
        conversations: state.conversations.map(c =>
          c.id === conversationId
            ? {
                ...c,
                messages: c.messages.map(m =>
                  m.id === messageId && m.role === 'assistant'
                    ? {
                        ...m,
                        webFetches: (m.webFetches ?? []).map(r =>
                          r.id === toolId ||
                          toolId === 'call_stream_live' ||
                          r.id === 'call_stream_live' ||
                          (m.webFetches?.length === 1 && r.status === 'fetching')
                            ? {
                                ...r,
                                id: toolId,
                                url: url || r.url,
                                displayUrl: displayUrl || r.displayUrl,
                                content,
                                error: error ?? undefined,
                                status: (error ? 'error' : 'done') as WebFetchRun['status'],
                                finishedAt: Date.now(),
                              }
                            : r,
                        ),
                      }
                    : m,
                ),
              }
            : c,
        ),
      }));
    },


    finishWebFetches(conversationId: string, messageId: string) {
      update(state => ({
        ...state,
        conversations: state.conversations.map(c =>
          c.id === conversationId
            ? {
                ...c,
                messages: c.messages.map(m =>
                  m.id === messageId &&
                  m.role === 'assistant' &&
                  m.webFetches?.some(wf => wf.status === 'fetching')
                    ? {
                        ...m,
                        webFetches: m.webFetches!.map(wf =>
                          wf.status === 'fetching'
                            ? {
                                ...wf,
                                status: 'error' as const,
                                error: 'fetch did not complete',
                                finishedAt: Date.now(),
                              }
                            : wf,
                        ),
                      }
                    : m,
                ),
              }
            : c,
        ),
      }));
    },


    beginFileWrite(
      conversationId: string,
      messageId: string,
      id: string,
      path: string,
      lines?: number,
      partialContent?: string,
    ) {
      const fileName = path ? path.replace(/\\/g, '/').split('/').pop() || path : '';
      update(state => ({
        ...state,
        conversations: state.conversations.map(c =>
          c.id === conversationId
            ? {
                ...c,
                messages: c.messages.map(m =>
                  m.id === messageId && m.role === 'assistant'
                    ? {
                        ...m,
                        fileWrites: [
                          ...(m.fileWrites ?? []).filter(fw => fw.id !== id),
                          {
                            id,
                            path,
                            fileName,
                            status: 'writing' as const,
                            content: partialContent || '',
                            linesAdded: lines || 1,
                            startedAt: Date.now(),
                            textBefore: m.content || '',
                          },
                        ],
                      }
                    : m,
                ),
              }
            : c,
        ),
      }));
    },


    deltaFileWrite(
      conversationId: string,
      messageId: string,
      id: string,
      path?: string,
      lines?: number,
      linesAdded?: number,
      partialContent?: string,
    ) {
      update(state => ({
        ...state,
        conversations: state.conversations.map(c =>
          c.id === conversationId
            ? {
                ...c,
                messages: c.messages.map(m =>
                  m.id === messageId && m.role === 'assistant'
                    ? {
                        ...m,
                        fileWrites: (m.fileWrites ?? []).map(fw =>
                          fw.id === id || (id.startsWith('call_stream') && fw.id.startsWith('call_stream'))
                            ? {
                                ...fw,
                                path: path || fw.path,
                                fileName: path ? path.replace(/\\/g, '/').split('/').pop() || path : fw.fileName,
                                linesAdded: linesAdded ?? lines ?? fw.linesAdded,
                                content: partialContent !== undefined ? partialContent : fw.content,
                              }
                            : fw,
                        ),
                      }
                    : m,
                ),
              }
            : c,
        ),
      }));
    },


    completeFileWrite(
      conversationId: string,
      messageId: string,
      id: string,
      path: string,
      content?: string,
      linesAdded?: number,
      error?: string,
    ) {
      const fileName = path ? path.replace(/\\/g, '/').split('/').pop() || path : '';
      const finalLines = linesAdded ?? (content ? content.split('\n').length : 1);
      update(state => ({
        ...state,
        conversations: state.conversations.map(c =>
          c.id === conversationId
            ? {
                ...c,
                messages: c.messages.map(m =>
                  m.id === messageId && m.role === 'assistant'
                    ? {
                        ...m,
                        fileWrites: (m.fileWrites ?? []).map(fw =>
                          fw.id === id || (id.startsWith('call_stream') && fw.id.startsWith('call_stream'))
                            ? {
                                ...fw,
                                path: path || fw.path,
                                fileName: fileName || fw.fileName,
                                status: error ? ('error' as const) : ('done' as const),
                                content: content ?? fw.content,
                                linesAdded: finalLines,
                                error: error ?? undefined,
                                finishedAt: Date.now(),
                              }
                            : fw,
                        ),
                      }
                    : m,
                ),
              }
            : c,
        ),
      }));
    },


    finishFileWrites(conversationId: string, messageId: string) {
      update(state => ({
        ...state,
        conversations: state.conversations.map(c =>
          c.id === conversationId
            ? {
                ...c,
                messages: c.messages.map(m =>
                  m.id === messageId &&
                  m.role === 'assistant' &&
                  m.fileWrites?.some(fw => fw.status === 'writing')
                    ? {
                        ...m,
                        fileWrites: m.fileWrites!.map(fw =>
                          fw.status === 'writing'
                            ? {
                                ...fw,
                                status: 'done' as const,
                                linesAdded: fw.linesAdded ?? (fw.content ? fw.content.split('\n').length : 1),
                                finishedAt: Date.now(),
                              }
                            : fw,
                        ),
                      }
                    : m,
                ),
              }
            : c,
        ),
      }));
    },


    beginCalculator(conversationId: string, messageId: string, id: string, expression: string) {
      update(state => ({
        ...state,
        conversations: state.conversations.map(c =>
          c.id === conversationId
            ? {
                ...c,
                messages: c.messages.map(m => {
                  if (m.id !== messageId || m.role !== 'assistant') return m;
                  const existing = m.calculators ?? [];
                  const idx = existing.findIndex(
                    calc =>
                      calc.id === id ||
                      (id.startsWith('call_stream') && calc.id.startsWith('call_stream')) ||
                      (existing.length === 1 && calc.status === 'calculating'),
                  );
                  if (idx >= 0) {
                    const copy = [...existing];
                    copy[idx] = {
                      ...copy[idx],
                      id: id || copy[idx].id,
                      expression: expression || copy[idx].expression,
                    };
                    return { ...m, calculators: copy };
                  }
                  return {
                    ...m,
                    calculators: [
                      ...existing,
                      {
                        id,
                        expression: expression || '',
                        status: 'calculating' as const,
                        startedAt: Date.now(),
                        textBefore: m.content || '',
                      },
                    ],
                  };
                }),
              }
            : c,
        ),
      }));
    },


    completeCalculator(
      conversationId: string,
      messageId: string,
      id: string,
      expression: string,
      result?: string,
      error?: string,
    ) {
      update(state => ({
        ...state,
        conversations: state.conversations.map(c =>
          c.id === conversationId
            ? {
                ...c,
                messages: c.messages.map(m =>
                  m.id === messageId && m.role === 'assistant'
                    ? {
                        ...m,
                        calculators: (m.calculators ?? []).map(calc =>
                          calc.id === id ||
                          (id.startsWith('call_stream') && calc.id.startsWith('call_stream')) ||
                          (m.calculators?.length === 1 && calc.status === 'calculating')
                            ? {
                                ...calc,
                                id,
                                expression: expression || calc.expression,
                                result: result !== undefined && result !== null ? result : calc.result,
                                error: error ?? undefined,
                                status: error ? ('error' as const) : ('done' as const),
                                finishedAt: Date.now(),
                              }
                            : calc,
                        ),
                      }
                    : m,
                ),
              }
            : c,
        ),
      }));
    },


    finishCalculators(conversationId: string, messageId: string) {
      update(state => ({
        ...state,
        conversations: state.conversations.map(c =>
          c.id === conversationId
            ? {
                ...c,
                messages: c.messages.map(m =>
                  m.id === messageId &&
                  m.role === 'assistant' &&
                  m.calculators?.some(calc => calc.status === 'calculating')
                    ? {
                        ...m,
                        calculators: m.calculators!.map(calc =>
                          calc.status === 'calculating'
                            ? { ...calc, status: 'done' as const, finishedAt: Date.now() }
                            : calc,
                        ),
                      }
                    : m,
                ),
              }
            : c,
        ),
      }));
    },

    setGenerating(value: boolean) {
      update(state => ({ ...state, isGenerating: value }));
    },


    ensureAttempts(conversationId: string, messageId: string) {
      update(state => ({
        ...state,
        conversations: state.conversations.map(c => {
          if (c.id !== conversationId) return c;
          return {
            ...c,
            messages: c.messages.map(m => {
              if (m.id !== messageId || m.role !== 'assistant') return m;
              if (m.attempts) return m;
              const snap = {
                content: m.content,
                reasoning: m.reasoning,
                thinkingBlocks: m.thinkingBlocks,
                webSearches: m.webSearches,
                webFetches: m.webFetches,
                fileWrites: m.fileWrites,
                calculators: m.calculators,
                stats: m.stats,
                timestamp: m.timestamp,
                wasStopped: m.wasStopped,
              };
              return { ...m, attempts: [snap], attemptIndex: 0 };
            }),
          };
        }),
      }));
    },


    pushAttempt(
      conversationId: string,
      messageId: string,
      snap: {
        content: string;
        reasoning?: string;
        thinkingBlocks?: ThinkingBlock[];
        webSearches?: WebSearchRun[];
        webFetches?: WebFetchRun[];
        fileWrites?: FileWriteRun[];
        calculators?: CalculatorRun[];
        stats?: RealStats;
        timestamp: number;
        wasStopped?: boolean;
      },
    ) {
      update(state => ({
        ...state,
        conversations: state.conversations.map(c => {
          if (c.id !== conversationId) return c;
          return {
            ...c,
            messages: c.messages.map(m => {
              if (m.id !== messageId || m.role !== 'assistant') return m;
              const dedupeRuns = <T extends { id?: string }>(arr?: T[]): T[] | undefined => {
                if (!arr) return undefined;
                const seen = new Set<string>();
                return arr.filter(item => {
                  if (!item || !item.id || seen.has(item.id)) return false;
                  seen.add(item.id);
                  return true;
                });
              };
              const existingCalculators = dedupeRuns(snap.calculators ?? m.calculators);
              const existingSearches = dedupeRuns(snap.webSearches ?? m.webSearches);
              const existingFetches = dedupeRuns(snap.webFetches ?? m.webFetches);
              const existingFiles = dedupeRuns(snap.fileWrites ?? m.fileWrites);
              const normalizedSnap = {
                ...snap,
                calculators: existingCalculators,
                webSearches: existingSearches,
                webFetches: existingFetches,
                fileWrites: existingFiles,
              };

              const attempts = [
                ...(m.attempts ?? [
                  {
                    content: m.content,
                    reasoning: m.reasoning,
                    thinkingBlocks: m.thinkingBlocks,
                    webSearches: m.webSearches,
                    webFetches: m.webFetches,
                    fileWrites: m.fileWrites,
                    calculators: m.calculators,
                    stats: m.stats,
                    timestamp: m.timestamp,
                    wasStopped: m.wasStopped,
                  },
                ]),
              ];

              const lastIdx = attempts.length - 1;
              const last = attempts[lastIdx];
              if (last && last.content === normalizedSnap.content && last.reasoning === normalizedSnap.reasoning) {
                attempts[lastIdx] = {
                  ...last,
                  ...normalizedSnap,
                  calculators: normalizedSnap.calculators ?? last.calculators,
                  webSearches: normalizedSnap.webSearches ?? last.webSearches,
                  webFetches: normalizedSnap.webFetches ?? last.webFetches,
                  fileWrites: normalizedSnap.fileWrites ?? last.fileWrites,
                };
                return {
                  ...m,
                  attempts,
                  calculators: attempts[lastIdx].calculators,
                  webSearches: attempts[lastIdx].webSearches,
                  webFetches: attempts[lastIdx].webFetches,
                  fileWrites: attempts[lastIdx].fileWrites,
                };
              }
              attempts.push(normalizedSnap);
              return {
                ...m,
                attempts,
                attemptIndex: attempts.length - 1,
                content: normalizedSnap.content,
                reasoning: normalizedSnap.reasoning,
                thinkingBlocks: normalizedSnap.thinkingBlocks,
                webSearches: normalizedSnap.webSearches,
                webFetches: normalizedSnap.webFetches,
                fileWrites: normalizedSnap.fileWrites,
                calculators: normalizedSnap.calculators,
                stats: normalizedSnap.stats,
                timestamp: normalizedSnap.timestamp,
                wasStopped: normalizedSnap.wasStopped,
              };
            }),
          };
        }),
      }));
    },


    switchAttempt(conversationId: string, messageId: string, index: number) {
      update(state => ({
        ...state,
        conversations: state.conversations.map(c => {
          if (c.id !== conversationId) return c;
          return {
            ...c,
            messages: c.messages.map(m => {
              if (m.id !== messageId || m.role !== 'assistant' || !m.attempts) return m;
              const attempts = [...m.attempts];

              const curIdx = m.attemptIndex ?? (attempts.length - 1);
              if (attempts[curIdx]) {
                attempts[curIdx] = {
                  content: m.content,
                  reasoning: m.reasoning,
                  thinkingBlocks: m.thinkingBlocks,
                  webSearches: m.webSearches,
                  webFetches: m.webFetches,
                  fileWrites: m.fileWrites,
                  calculators: m.calculators,
                  stats: m.stats,
                  timestamp: m.timestamp,
                  wasStopped: m.wasStopped,
                };
              }
              const snap = attempts[index];
              if (!snap) return m;
              return {
                ...m,
                attempts,
                attemptIndex: index,
                content: snap.content,
                reasoning: snap.reasoning,
                thinkingBlocks: snap.thinkingBlocks,
                webSearches: snap.webSearches,
                webFetches: snap.webFetches,
                fileWrites: snap.fileWrites,
                calculators: snap.calculators,
                stats: snap.stats,
                wasStopped: snap.wasStopped,
              };
            }),
          };
        }),
      }));
    },


    editUserMessage(
      conversationId: string,
      messageId: string,
      newContent: string,
      opts: { prevAttempt: number; nextAttempt: number },
    ) {
      update(state => ({
        ...state,
        conversations: state.conversations.map(c => {
          if (c.id !== conversationId) return c;
          return {
            ...c,
            messages: c.messages.map(m => {
              if (m.id !== messageId || m.role !== 'user') return m;
              const now = Date.now();
              if (!m.userVersions) {
                return {
                  ...m,
                  content: newContent,
                  timestamp: now,
                  userVersions: [
                    { content: m.content, timestamp: m.timestamp, attempt: opts.prevAttempt },
                    { content: newContent, timestamp: now, attempt: opts.nextAttempt },
                  ],
                  userVersionIndex: 1,
                };
              }
              const versions = [...m.userVersions];
              const cur = m.userVersionIndex ?? 0;
              versions[cur] = { ...versions[cur], attempt: opts.prevAttempt };
              versions.push({
                content: newContent,
                timestamp: now,
                attempt: opts.nextAttempt,
              });
              return {
                ...m,
                content: newContent,
                timestamp: now,
                userVersions: versions,
                userVersionIndex: versions.length - 1,
              };
            }),
          };
        }),
      }));
    },


    switchUserVersion(conversationId: string, messageId: string, index: number) {
      update(state => ({
        ...state,
        conversations: state.conversations.map(c => {
          if (c.id !== conversationId) return c;
          return {
            ...c,
            messages: c.messages.map(m => {
              if (m.id !== messageId || m.role !== 'user' || !m.userVersions) return m;
              const v = m.userVersions[index];
              if (!v) return m;
              return { ...m, content: v.content, timestamp: v.timestamp, userVersionIndex: index };
            }),
          };
        }),
      }));
    },


    prepareRegenerate(conversationId: string, messageId: string) {
      update(state => ({
        ...state,
        conversations: state.conversations.map(c => {
          if (c.id !== conversationId) return c;
          return {
            ...c,
            messages: c.messages.map(m => {
              if (m.id !== messageId || m.role !== 'assistant') return m;
              const snap = {
                content: m.content,
                reasoning: m.reasoning,
                thinkingBlocks: m.thinkingBlocks,
                webSearches: m.webSearches,
                webFetches: m.webFetches,
                fileWrites: m.fileWrites,
                calculators: m.calculators,
                stats: m.stats,
                timestamp: m.timestamp,
                wasStopped: m.wasStopped,
              };
              const attempts = m.attempts ? [...m.attempts] : [snap];

              const last = attempts[attempts.length - 1];
              if (!last || last.content !== snap.content || last.reasoning !== snap.reasoning) {
                attempts.push(snap);
              }
              return {
                ...m,
                attempts,
                attemptIndex: attempts.length,
                content: '',
                reasoning: undefined,
                thinkingBlocks: undefined,
                webSearches: undefined,
                webFetches: undefined,
                fileWrites: undefined,
                calculators: undefined,
                stats: undefined,
                isStreaming: true,
                wasStopped: false,
                timestamp: Date.now(),
              };
            }),
          };
        }),
      }));
    },


    setMessageSources(conversationId: string, messageId: string, sources: string[]) {
      update(state => ({
        ...state,
        conversations: state.conversations.map(c => {
          if (c.id !== conversationId) return c;
          return {
            ...c,
            messages: c.messages.map(m =>
              m.id === messageId && m.role === 'assistant'
                ? { ...m, sources: sources.length > 0 ? sources : undefined }
                : m,
            ),
          };
        }),
      }));
    },


    resetLastMessage(conversationId: string) {
      update(state => ({
        ...state,
        conversations: state.conversations.map(c => {
          if (c.id !== conversationId || c.messages.length === 0) return c;
          const last = c.messages[c.messages.length - 1];
          if (last.role !== 'assistant') return c;
          return { ...c, messages: c.messages.slice(0, -1) };
        }),
      }));
    },

    reset() {
      set({ conversations: [], activeConversationId: null, isGenerating: false });
    },
  };
}

export const chatStore = createChatStore();

export const activeConversation = derived(chatStore, $store => {
  if (!$store.activeConversationId) return null;
  return $store.conversations.find(c => c.id === $store.activeConversationId) ?? null;
});

export const isGenerating = derived(chatStore, $store => $store.isGenerating);


export function deriveTitle(text: string): string {
  const line = text.replace(/\s+/g, ' ').trim();
  return line.length > 28 ? line.slice(0, 27) + '…' : line || 'New Chat';
}

export interface ChatTitlingState {
  stage: 'generating' | 'revealing';
  title?: string;
}

export const chatTitling = writable<Record<string, ChatTitlingState>>({});
