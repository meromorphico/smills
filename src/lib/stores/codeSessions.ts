import { writable, derived, get } from 'svelte/store';
import { invoke } from '@tauri-apps/api/core';
import type { CodeMessage } from '../types';

export interface CodeSession {
  id: string;
  title: string;
  projectId: string | null;
  workspacePath: string | null;
  messages: CodeMessage[];
  pinned?: boolean;
  createdAt: number;
  updatedAt: number;
}

const STORAGE_KEY = 'smills_code_sessions';

function parseCodeSessionsRaw(raw: string): { sessions: CodeSession[]; savedAt: number } | null {
  try {
    const parsed = JSON.parse(raw);
    if (Array.isArray(parsed)) {
      return {
        sessions: parsed.filter((s): s is CodeSession => Boolean(s && typeof s.id === 'string')),
        savedAt: 0,
      };
    }
    if (parsed && Array.isArray(parsed.sessions)) {
      const savedAt = typeof parsed.savedAt === 'number' && Number.isFinite(parsed.savedAt) ? parsed.savedAt : 0;
      return {
        sessions: parsed.sessions.filter((s: unknown): s is CodeSession => Boolean(s && typeof (s as CodeSession).id === 'string')),
        savedAt,
      };
    }
    return null;
  } catch {
    return null;
  }
}

function loadInitial(): { sessions: CodeSession[]; savedAt: number } {
  if (typeof localStorage === 'undefined') return { sessions: [], savedAt: 0 };
  const raw = localStorage.getItem(STORAGE_KEY);
  if (!raw) return { sessions: [], savedAt: 0 };
  return parseCodeSessionsRaw(raw) ?? { sessions: [], savedAt: 0 };
}

function compactMessagesForStorage(messages: CodeMessage[]): CodeMessage[] {
  return messages.map(m => ({
    ...m,
    attachments: m.attachments?.map(a => {
      if (!a.previewUrl) return a;
      const { previewUrl: _omit, ...rest } = a;
      return rest;
    }),
    steps: m.steps?.map(st => ({
      ...st,
      fileContent: st.fileContent && st.fileContent.length > 24000 ? st.fileContent.slice(0, 24000) : st.fileContent,
      content: st.content && st.content.length > 24000 ? st.content.slice(0, 24000) : st.content,
    })),
  }));
}

function buildSerializedSessions(list: CodeSession[], savedAt: number, limit = 80): string {
  const trimmed = list.slice(0, limit).map(s => ({
    ...s,
    messages: compactMessagesForStorage(s.messages),
  }));
  return JSON.stringify({ savedAt, sessions: trimmed });
}

function writeLocalSessionsSafe(list: CodeSession[], savedAt: number): string {
  const json = buildSerializedSessions(list, savedAt, 80);
  if (typeof localStorage === 'undefined') return json;
  try {
    localStorage.setItem(STORAGE_KEY, json);
    return json;
  } catch {
    try {
      const minimal = buildSerializedSessions(list, savedAt, 30);
      localStorage.setItem(STORAGE_KEY, minimal);
      return minimal;
    } catch {
      return json;
    }
  }
}

function writeDiskSessionsSafe(json: string) {
  if (typeof window === 'undefined') return;
  invoke('save_app_store', { key: 'code_sessions', json }).catch(() => {});
}

const initialCodeState = loadInitial();
export const codeSessions = writable<CodeSession[]>(initialCodeState.sessions);
export const activeCodeSessionId = writable<string | null>(null);
export const activeCodeProjectId = writable<string | null>(null);
export const codeSessionResetNonce = writable<number>(0);

let saveTimer: ReturnType<typeof setTimeout> | null = null;
let lastSavedAt = initialCodeState.savedAt;
let lastDiskWriteAt = 0;
let inMemoryUpdatedAt = initialCodeState.savedAt;
let isHydratingFromDisk = false;
let hasUserMutatedThisBoot = false;
let inMemoryMutationCount = 0;
let codeGeneratingActive = false;
let currentSessions: CodeSession[] = initialCodeState.sessions;

export function setCodeGenerating(active: boolean) {
  codeGeneratingActive = active;
  if (active) {
    hasUserMutatedThisBoot = true;
    inMemoryMutationCount += 1;
  }
}

export function flushCodeSessions() {
  if (saveTimer) {
    clearTimeout(saveTimer);
    saveTimer = null;
  }
  const now = Math.max(Date.now(), lastSavedAt + 1);
  lastSavedAt = now;
  lastDiskWriteAt = now;
  inMemoryUpdatedAt = now;
  const json = writeLocalSessionsSafe(currentSessions, now);
  writeDiskSessionsSafe(json);
}

codeSessions.subscribe(list => {
  currentSessions = list;
  if (isHydratingFromDisk) return;
  hasUserMutatedThisBoot = true;
  inMemoryMutationCount += 1;
  inMemoryUpdatedAt = Math.max(Date.now(), inMemoryUpdatedAt);
  if (saveTimer) clearTimeout(saveTimer);
  saveTimer = setTimeout(() => {
    saveTimer = null;
    const now = Math.max(Date.now(), lastSavedAt + 1);
    lastSavedAt = now;
    const json = writeLocalSessionsSafe(currentSessions, now);
    if (now - lastDiskWriteAt >= 600) {
      lastDiskWriteAt = now;
      writeDiskSessionsSafe(json);
    }
  }, 350);
});

if (typeof window !== 'undefined') {
  window.addEventListener('beforeunload', () => flushCodeSessions());
  window.addEventListener('pagehide', () => flushCodeSessions());
  document.addEventListener('visibilitychange', () => {
    if (document.hidden) flushCodeSessions();
  });

  invoke<string | null>('load_app_store', { key: 'code_sessions' })
    .then(diskRaw => {
      if (!diskRaw) return;
      const diskParsed = parseCodeSessionsRaw(diskRaw);
      if (!diskParsed) return;
      if (hasUserMutatedThisBoot || inMemoryMutationCount > 0 || codeGeneratingActive) return;
      if (inMemoryUpdatedAt > diskParsed.savedAt) return;
      if (diskParsed.savedAt > lastSavedAt || currentSessions.length === 0) {
        isHydratingFromDisk = true;
        lastSavedAt = diskParsed.savedAt;
        inMemoryUpdatedAt = diskParsed.savedAt;
        codeSessions.set(diskParsed.sessions);
        isHydratingFromDisk = false;
        writeLocalSessionsSafe(diskParsed.sessions, diskParsed.savedAt);
      }
    })
    .catch(() => {});
}

export const activeCodeSession = derived(
  [codeSessions, activeCodeSessionId],
  ([$sessions, $id]) => ($id ? $sessions.find(s => s.id === $id) ?? null : null),
);

export function startNewCodeSession(projectId: string | null = null, workspacePath: string | null = null): string {
  const existingEmpty = get(codeSessions).find(
    s => s.messages.length === 0 && (s.projectId ?? null) === (projectId ?? null),
  );
  if (existingEmpty) {
    if (workspacePath !== undefined && existingEmpty.workspacePath !== workspacePath) {
      codeSessions.update(list =>
        list.map(s => (s.id === existingEmpty.id ? { ...s, workspacePath: workspacePath ?? null } : s)),
      );
    }
    activeCodeProjectId.set(projectId ?? null);
    activeCodeSessionId.set(existingEmpty.id);
    codeSessionResetNonce.update(n => n + 1);
    return existingEmpty.id;
  }

  const now = Date.now();
  const id = `code_${now}_${Math.random().toString(36).slice(2, 7)}`;
  const session: CodeSession = {
    id,
    title: 'New Chat',
    projectId: projectId ?? null,
    workspacePath: workspacePath ?? null,
    messages: [],
    createdAt: now,
    updatedAt: now,
  };
  codeSessions.update(list => [session, ...list.filter(s => s.messages.length > 0)]);
  activeCodeProjectId.set(projectId ?? null);
  activeCodeSessionId.set(id);
  codeSessionResetNonce.update(n => n + 1);
  return id;
}

export function selectCodeSession(id: string) {
  if (get(activeCodeSessionId) === id) return;
  const found = get(codeSessions).find(s => s.id === id);
  activeCodeProjectId.set(found?.projectId ?? null);
  activeCodeSessionId.set(id);
  codeSessionResetNonce.update(n => n + 1);
}

export function ensureActiveCodeSession(workspacePath: string | null = null): string {
  const curId = get(activeCodeSessionId);
  const existing = curId ? get(codeSessions).find(s => s.id === curId) : null;
  if (existing) return existing.id;
  return startNewCodeSession(get(activeCodeProjectId), workspacePath);
}

export function saveCodeSessionMessages(
  id: string,
  messages: CodeMessage[],
  workspacePath: string | null,
) {
  const now = Date.now();
  codeSessions.update(list => {
    const exists = list.some(s => s.id === id);
    if (!exists) {
      return [
        {
          id,
          title: 'New Chat',
          projectId: get(activeCodeProjectId),
          workspacePath,
          messages,
          createdAt: now,
          updatedAt: now,
        },
        ...list,
      ];
    }
    return list.map(s => {
      if (s.id !== id) return s;
      const sameLength = s.messages.length === messages.length;
      const prevLast = s.messages[s.messages.length - 1];
      const nextLast = messages[messages.length - 1];
      const sameLast =
        messages.length === 0 ||
        (prevLast?.id === nextLast?.id &&
          prevLast?.content === nextLast?.content &&
          (prevLast?.reasoning ?? '') === (nextLast?.reasoning ?? '') &&
          (prevLast?.steps?.length ?? 0) === (nextLast?.steps?.length ?? 0) &&
          Boolean(prevLast?.wasStopped) === Boolean(nextLast?.wasStopped) &&
          prevLast?.durationSecs === nextLast?.durationSecs);
      const nextWp = workspacePath ?? s.workspacePath;
      if (sameLength && sameLast && s.workspacePath === nextWp) {
        return s;
      }
      return {
        ...s,
        messages,
        workspacePath: nextWp,
        updatedAt: sameLength && sameLast ? s.updatedAt : now,
      };
    });
  });
}

export function renameCodeSession(id: string, title: string) {
  const clean = title.replace(/\s+/g, ' ').trim().slice(0, 48);
  codeSessions.update(list =>
    list.map(s => (s.id === id ? { ...s, title: clean || 'Untitled chat', updatedAt: Date.now() } : s)),
  );
}

export function toggleCodeSessionPin(id: string) {
  codeSessions.update(list =>
    list.map(s => (s.id === id ? { ...s, pinned: !s.pinned } : s)),
  );
}

export function deleteCodeSession(id: string) {
  codeSessions.update(list => list.filter(s => s.id !== id));
  if (get(activeCodeSessionId) === id) {
    const remaining = get(codeSessions);
    activeCodeSessionId.set(remaining[0]?.id ?? null);
    activeCodeProjectId.set(remaining[0]?.projectId ?? null);
    codeSessionResetNonce.update(n => n + 1);
  }
}

export function moveCodeSessionToProject(id: string, projectId: string | null) {
  codeSessions.update(list =>
    list.map(s => (s.id === id ? { ...s, projectId: projectId ?? null, updatedAt: Date.now() } : s)),
  );
  if (get(activeCodeSessionId) === id) {
    activeCodeProjectId.set(projectId ?? null);
  }
}

export function detachCodeSessionsFromProject(projectId: string) {
  codeSessions.update(list =>
    list.map(s => (s.projectId === projectId ? { ...s, projectId: null } : s)),
  );
  if (get(activeCodeProjectId) === projectId) {
    activeCodeProjectId.set(null);
  }
  flushCodeSessions();
}

export function deleteCodeSessionsInProject(projectId: string) {
  const prev = get(codeSessions);
  const removedIds = new Set(prev.filter(s => s.projectId === projectId).map(s => s.id));
  if (removedIds.size === 0) return;
  codeSessions.update(list => list.filter(s => !removedIds.has(s.id)));
  const curActive = get(activeCodeSessionId);
  if (curActive && removedIds.has(curActive)) {
    const remaining = get(codeSessions);
    activeCodeSessionId.set(remaining[0]?.id ?? null);
    activeCodeProjectId.set(remaining[0]?.projectId ?? null);
    codeSessionResetNonce.update(n => n + 1);
  }
  flushCodeSessions();
}
