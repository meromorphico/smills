import { writable } from 'svelte/store';
import type { DiffEntry } from '../types';

export interface DiffInfo {
  diffEntries: DiffEntry[];
  linesAdded?: number;
  linesRemoved?: number;
}

export interface FileEntry {
  path: string;
  name: string;
  content: string;
  diffInfo?: DiffInfo;
  isNew?: boolean;
  updatedAt?: number;
}

export type CanvasTab = 'changes' | 'files' | 'preview';
export type WorkspaceTabKind = 'new_tab' | 'file' | 'markdown' | 'review' | 'browser' | 'tasks' | 'subagent' | 'flock' | 'side_question';

export interface WorkspaceTab {
  id: string;
  kind: WorkspaceTabKind;
  title: string;
  path?: string;
  line?: number | null;
  mode?: 'code' | 'diff';
  content?: string;
  icon?: 'flock' | 'skill' | 'doc';
  url?: string;
  subagentId?: string;
  sideQuestionId?: string;
  slug?: string;
}

export const workspaceRefreshTick = writable<number>(0);
export const browserOverlayBlocked = writable<boolean>(false);

export function notifyWorkspaceFilesChanged() {
  workspaceRefreshTick.update(n => n + 1);
}

export interface CanvasState {
  open: boolean;
  tabs: WorkspaceTab[];
  activeTabId: string;
  explorerTrigger?: number;
  activePath: string | null;
  fileContent?: string;
  initialMode?: 'preview' | 'code' | 'diff';
  diffInfo?: DiffInfo;
  activeTab?: CanvasTab;
  targetLine?: number | null;
  previewUrl?: string | null;
}

const STORAGE_KEY = 'smills_canvas_width';
const DEFAULT_CANVAS_WIDTH = 560;
const MIN_PANEL_WIDTH = 380;
const MIN_MAIN_CONTENT_WIDTH = 420;

export function clampCanvasWidth(w: number): number {
  if (typeof window === 'undefined') return DEFAULT_CANVAS_WIDTH;
  const sidebarEl = document.querySelector('.sidebar');
  const sidebarW = sidebarEl ? sidebarEl.getBoundingClientRect().width : 64;
  const pctCap = Math.round(window.innerWidth * 0.65);
  const availCap = window.innerWidth - sidebarW - MIN_MAIN_CONTENT_WIDTH;
  const maxW = Math.max(MIN_PANEL_WIDTH, Math.min(pctCap, availCap));
  return Math.min(maxW, Math.max(MIN_PANEL_WIDTH, w));
}

function getInitialWidth(): number {
  if (typeof window === 'undefined') return DEFAULT_CANVAS_WIDTH;
  try {
    const saved = localStorage.getItem(STORAGE_KEY);
    if (saved) {
      const parsed = parseInt(saved, 10);
      if (!isNaN(parsed) && parsed >= 280) {
        return clampCanvasWidth(parsed);
      }
    }
  } catch {}
  return DEFAULT_CANVAS_WIDTH;
}

const DEFAULT_NEW_TAB: WorkspaceTab = {
  id: 'new_tab',
  kind: 'new_tab',
  title: 'New tab',
};

function deriveLegacyState(
  tabs: WorkspaceTab[],
  activeTabId: string,
  prev: CanvasState,
  overrides?: Partial<CanvasState>,
): CanvasState {
  const active = tabs.find(t => t.id === activeTabId) || tabs[0] || DEFAULT_NEW_TAB;
  const activeTab: CanvasTab =
    active.kind === 'browser'
      ? 'preview'
      : active.kind === 'review' || (active.kind === 'file' && active.mode === 'diff')
        ? 'changes'
        : 'files';

  return {
    ...prev,
    tabs,
    activeTabId: active.id,
    activeTab,
    activePath:
      overrides?.activePath !== undefined
        ? overrides.activePath
        : active.kind === 'file'
          ? (active.path ?? null)
          : prev.activePath,
    targetLine:
      overrides?.targetLine !== undefined
        ? overrides.targetLine
        : active.kind === 'file'
          ? (active.line ?? null)
          : null,
    previewUrl:
      overrides?.previewUrl !== undefined
        ? overrides.previewUrl
        : active.kind === 'browser'
          ? (active.url ?? prev.previewUrl ?? null)
          : prev.previewUrl,
    initialMode:
      overrides?.initialMode !== undefined
        ? overrides.initialMode
        : active.kind === 'browser'
          ? 'preview'
          : active.kind === 'file'
            ? (active.mode ?? 'code')
            : active.kind === 'review'
              ? 'diff'
              : 'code',
    ...overrides,
  };
}

export const canvasStore = writable<CanvasState>({
  open: false,
  tabs: [DEFAULT_NEW_TAB],
  activeTabId: DEFAULT_NEW_TAB.id,
  activePath: null,
  fileContent: undefined,
  initialMode: 'code',
  activeTab: 'files',
  targetLine: null,
  previewUrl: null,
});

export const activeProjectRoot = writable<string | null>(
  typeof window !== 'undefined' ? localStorage.getItem('smills_code_active') : null
);

export const canvasWidthStore = writable<number>(getInitialWidth());
export const isResizingCanvas = writable<boolean>(false);

export function setCanvasWidth(w: number) {
  const clamped = clampCanvasWidth(w);
  canvasWidthStore.set(clamped);
  if (typeof window !== 'undefined') {
    try {
      localStorage.setItem(STORAGE_KEY, String(clamped));
    } catch {}
  }
}

export const sessionFiles = writable<Record<string, FileEntry>>({});

export function clearSessionFiles() {
  sessionFiles.set({});
  canvasStore.update(s =>
    deriveLegacyState([DEFAULT_NEW_TAB], DEFAULT_NEW_TAB.id, s, {
      activePath: null,
      fileContent: undefined,
      diffInfo: undefined,
      targetLine: null,
    })
  );
}

export function registerCanvasFile(path: string, content: string, diffInfo?: DiffInfo, isNew?: boolean) {
  if (!path) return;
  const normalized = path.replace(/\\/g, '/');
  const name = normalized.split('/').pop() || normalized;
  sessionFiles.update(map => ({
    ...map,
    [normalized]: {
      path: normalized,
      name,
      content: content || '',
      diffInfo: diffInfo || map[normalized]?.diffInfo,
      isNew: isNew ?? map[normalized]?.isNew,
      updatedAt: Date.now(),
    },
  }));
}

if (typeof window !== 'undefined') {
  import('@tauri-apps/api/event').then(({ listen }) => {
    listen<any>('stream-tool-result', event => {
      const payload = event.payload || {};
      const { name, path, file_content, content, diff_entries, lines_added, lines_removed, is_new } = payload;
      if (path && (name === 'write_file' || name === 'edit_file' || file_content !== undefined)) {
        const diffInfo: DiffInfo | undefined = diff_entries && diff_entries.length > 0 ? {
          diffEntries: diff_entries,
          linesAdded: lines_added,
          linesRemoved: lines_removed,
        } : undefined;
        registerCanvasFile(
          path,
          file_content !== undefined ? file_content : (content || ''),
          diffInfo,
          typeof is_new === 'boolean' ? is_new : undefined,
        );
      }
    }).catch(() => {});
  }).catch(() => {});
}

export function openNewTab() {
  canvasStore.update(s => {
    const exists = s.tabs.some(t => t.id === 'new_tab');
    const nextTabs = exists ? s.tabs : [DEFAULT_NEW_TAB, ...s.tabs];
    return deriveLegacyState(nextTabs, 'new_tab', s, { open: true });
  });
}

export function openFilesExplorer() {
  canvasStore.update(s => ({
    ...s,
    open: true,
    explorerTrigger: Date.now(),
  }));
}

export function openFileTab(
  path: string,
  opts?: { line?: number; mode?: 'code' | 'diff'; content?: string; diffInfo?: DiffInfo }
) {
  if (!path) {
    openNewTab();
    return;
  }
  const norm = path.replace(/\\/g, '/');
  const title = norm.split('/').pop() || norm;

  if (opts?.content !== undefined || opts?.diffInfo !== undefined) {
    registerCanvasFile(norm, opts?.content ?? '', opts?.diffInfo);
  }

  canvasStore.update(s => {
    const existingIdx = s.tabs.findIndex(t => t.kind === 'file' && t.path === norm);
    const desiredMode = opts?.mode ?? (opts?.diffInfo ? 'diff' : undefined);
    let nextTabs: WorkspaceTab[];
    let targetId: string;

    if (existingIdx >= 0) {
      const existing = s.tabs[existingIdx];
      targetId = existing.id;
      const updated: WorkspaceTab = {
        ...existing,
        title,
        line: opts?.line !== undefined ? opts.line : (existing.line ?? null),
        mode: desiredMode ?? existing.mode ?? 'code',
      };
      nextTabs = s.tabs.map((t, idx) => (idx === existingIdx ? updated : t));
    } else {
      targetId = `file:${norm}`;
      const newTab: WorkspaceTab = {
        id: targetId,
        kind: 'file',
        title,
        path: norm,
        line: opts?.line ?? null,
        mode: desiredMode ?? 'code',
      };

      if (s.tabs.length === 1 && s.tabs[0].kind === 'new_tab') {
        nextTabs = [newTab];
      } else {
        nextTabs = [...s.tabs, newTab];
      }
    }

    return deriveLegacyState(nextTabs, targetId, s, {
      open: true,
      activePath: norm,
      fileContent: opts?.content !== undefined ? opts.content : s.fileContent,
      diffInfo: opts?.diffInfo !== undefined ? opts.diffInfo : s.diffInfo,
      targetLine: opts?.line ?? null,
    });
  });
}

export function openReviewTab(focusPath?: string) {
  const norm = focusPath ? focusPath.replace(/\\/g, '/') : undefined;
  canvasStore.update(s => {
    const exists = s.tabs.some(t => t.kind === 'review');
    const reviewTab: WorkspaceTab = { id: 'review', kind: 'review', title: 'Review' };
    const nextTabs = exists
      ? s.tabs
      : s.tabs.length === 1 && s.tabs[0].kind === 'new_tab'
        ? [reviewTab]
        : [...s.tabs, reviewTab];
    return deriveLegacyState(nextTabs, 'review', s, {
      open: true,
      activePath: norm !== undefined ? norm : s.activePath,
      targetLine: null,
    });
  });
}

export function openBrowserTab(url?: string) {
  canvasStore.update(s => {
    const idx = s.tabs.findIndex(t => t.kind === 'browser');
    let nextTabs: WorkspaceTab[];
    if (idx >= 0) {
      const cur = s.tabs[idx];
      const updated: WorkspaceTab = { ...cur, url: url !== undefined ? url : cur.url };
      nextTabs = s.tabs.map((t, i) => (i === idx ? updated : t));
    } else {
      const browserTab: WorkspaceTab = {
        id: 'browser',
        kind: 'browser',
        title: 'Browser',
        url: url ?? s.previewUrl ?? undefined,
      };
      nextTabs =
        s.tabs.length === 1 && s.tabs[0].kind === 'new_tab'
          ? [browserTab]
          : [...s.tabs, browserTab];
    }
    return deriveLegacyState(nextTabs, 'browser', s, {
      open: true,
      previewUrl: url !== undefined ? url : s.previewUrl,
    });
  });
}

export function openTasksTab() {
  canvasStore.update(s => {
    const exists = s.tabs.some(t => t.kind === 'tasks');
    const tasksTab: WorkspaceTab = { id: 'tasks', kind: 'tasks', title: 'Tasks' };
    const nextTabs = exists
      ? s.tabs
      : s.tabs.length === 1 && s.tabs[0].kind === 'new_tab'
        ? [tasksTab]
        : [...s.tabs, tasksTab];
    return deriveLegacyState(nextTabs, 'tasks', s, { open: true });
  });
}

export function openFlockTab(title?: string) {
  canvasStore.update(s => {
    const exists = s.tabs.some(t => t.kind === 'flock');
    const flockTab: WorkspaceTab = { id: 'flock', kind: 'flock', title: title || 'Flock' };
    const nextTabs = exists
      ? s.tabs.map(t => (t.kind === 'flock' && title ? { ...t, title } : t))
      : s.tabs.length === 1 && s.tabs[0].kind === 'new_tab'
        ? [flockTab]
        : [...s.tabs, flockTab];
    return deriveLegacyState(nextTabs, 'flock', s, { open: true });
  });
}

export function setActiveWorkspaceTab(id: string) {
  canvasStore.update(s => {
    const target = s.tabs.find(t => t.id === id);
    if (!target) return s;
    return deriveLegacyState(s.tabs, id, s, { open: true });
  });
}

export function setFileTabMode(tabId: string, mode: 'code' | 'diff') {
  canvasStore.update(s => {
    const nextTabs = s.tabs.map(t => (t.id === tabId && t.kind === 'file' ? { ...t, mode } : t));
    return deriveLegacyState(nextTabs, s.activeTabId, s);
  });
}

export function setBrowserTabUrl(tabId: string, url: string) {
  canvasStore.update(s => {
    const nextTabs = s.tabs.map(t => (t.id === tabId && t.kind === 'browser' ? { ...t, url } : t));
    return deriveLegacyState(nextTabs, s.activeTabId, s, { previewUrl: url });
  });
}

export function closeWorkspaceTab(id: string) {
  canvasStore.update(s => {
    const idx = s.tabs.findIndex(t => t.id === id);
    if (idx < 0) return s;
    const remaining = s.tabs.filter(t => t.id !== id);
    if (remaining.length === 0) {
      return deriveLegacyState([DEFAULT_NEW_TAB], DEFAULT_NEW_TAB.id, s, {
        activePath: null,
        targetLine: null,
      });
    }
    const nextActiveId =
      s.activeTabId === id
        ? remaining[Math.min(idx, remaining.length - 1)].id
        : s.activeTabId;
    return deriveLegacyState(remaining, nextActiveId, s);
  });
}

export function openCanvas(path?: string, content?: string, mode?: 'preview' | 'code' | 'diff', diffInfo?: DiffInfo) {
  if (mode === 'preview') {
    openBrowserTab();
    return;
  }
  if (path) {
    openFileTab(path, {
      content,
      mode: mode === 'diff' || diffInfo ? 'diff' : 'code',
      diffInfo,
    });
    return;
  }
  if (mode === 'diff') {
    openReviewTab();
    return;
  }
  canvasStore.update(s => ({ ...s, open: true }));
}

export function openCanvasTab(
  tab: CanvasTab,
  opts?: { path?: string; line?: number; previewUrl?: string }
) {
  if (tab === 'preview') {
    openBrowserTab(opts?.previewUrl);
    return;
  }
  if (tab === 'changes') {
    openReviewTab(opts?.path);
    return;
  }
  if (opts?.path) {
    openFileTab(opts.path, { line: opts?.line, mode: 'code' });
  } else {
    openNewTab();
  }
}

export function toggleCanvas() {
  canvasStore.update(s => ({ ...s, open: !s.open }));
}

export function closeCanvas() {
  canvasStore.update(s => ({ ...s, open: false }));
}

export function openSubagentTab(subagentId: string, title: string, slug?: string) {
  const tabId = `subagent:${subagentId}`;
  canvasStore.update(s => {
    const existing = s.tabs.find(t => t.id === tabId || t.subagentId === subagentId);
    if (existing) {
      const nextTabs = s.tabs.map(t =>
        t.id === existing.id ? { ...t, title: title || t.title, slug: slug ?? t.slug } : t,
      );
      return deriveLegacyState(nextTabs, existing.id, s, { open: true });
    }
    const newTab: WorkspaceTab = {
      id: tabId,
      kind: 'subagent',
      title: title || 'Subagent',
      subagentId,
      slug,
    };
    const nextTabs = [...s.tabs.filter(t => t.kind !== 'new_tab' || s.tabs.length > 1), newTab];
    return deriveLegacyState(nextTabs, newTab.id, s, { open: true });
  });
}

export function promoteSubagentTab(pendingId: string, realId: string, title: string, slug?: string) {
  const oldTabId = `subagent:${pendingId}`;
  const newTabId = `subagent:${realId}`;
  canvasStore.update(s => {
    const hasPending = s.tabs.some(t => t.id === oldTabId || t.subagentId === pendingId);
    if (!hasPending) {
      return s;
    }
    const nextTabs = s.tabs.map(t =>
      t.id === oldTabId || t.subagentId === pendingId
        ? { ...t, id: newTabId, subagentId: realId, title: title || t.title, slug: slug ?? t.slug }
        : t,
    );
    const nextActive = s.activeTabId === oldTabId ? newTabId : s.activeTabId;
    return deriveLegacyState(nextTabs, nextActive, s);
  });
}

export function openSideQuestionTab(sideQuestionId: string, title: string) {
  const tabId = `sideq:${sideQuestionId}`;
  canvasStore.update(s => {
    const existing = s.tabs.find(t => t.id === tabId || t.sideQuestionId === sideQuestionId);
    if (existing) {
      return deriveLegacyState(s.tabs, existing.id, s, { open: true });
    }
    const newTab: WorkspaceTab = {
      id: tabId,
      kind: 'side_question',
      title: title || 'Side Question',
      sideQuestionId,
    };
    const nextTabs = [...s.tabs.filter(t => t.kind !== 'new_tab' || s.tabs.length > 1), newTab];
    return deriveLegacyState(nextTabs, newTab.id, s, { open: true });
  });
}

export function openMarkdownTab(
  id: string,
  title: string,
  content: string,
  icon: 'flock' | 'skill' | 'doc' = 'doc',
) {
  canvasStore.update(s => {
    const existingIdx = s.tabs.findIndex(t => t.id === id);
    const tab: WorkspaceTab = { id, kind: 'markdown', title, content, icon };
    const tabs =
      existingIdx >= 0
        ? s.tabs.map((t, i) => (i === existingIdx ? tab : t))
        : [...s.tabs, tab];
    return deriveLegacyState(tabs, id, s, { open: true });
  });
}
