import { writable, get } from 'svelte/store';
import type { CodeStep, SubagentMessage, SubagentRecord, SubagentSummary } from '../types';
import { notifyWorkspaceFilesChanged, openSubagentTab, promoteSubagentTab, registerCanvasFile } from './canvas';

export async function hydrateSubagent(subagentId: string): Promise<void> {
  if (!subagentId || get(subagentsStore)[subagentId]) return;
  try {
    const { invoke } = await import('@tauri-apps/api/core');
    const res = await invoke<{
      summary: SubagentSummary;
      messages: { role: string; content: string }[];
    }>('get_subagent_history', { subagentId });
    if (!res?.summary?.id) return;
    const sum = res.summary;
    const now = Date.now();
    const mapped: SubagentMessage[] = (res.messages || []).map((m, i) => ({
      id: `sub_hyd_${sum.id}_${i}_${now}`,
      role: m.role === 'user' ? 'parent' : 'assistant',
      content: m.content,
      timestamp: now + i,
    }));
    subagentsStore.update(map => {
      if (map[sum.id]) return map;
      return {
        ...map,
        [sum.id]: {
          id: sum.id,
          name: sum.name,
          slug: sum.slug,
          modelId: '',
          access: sum.access,
          status: sum.status,
          createdAt: sum.created_at || now,
          updatedAt: sum.updated_at || now,
          isGenerating: sum.status === 'running',
          timerSecs: 0,
          messages: mapped,
          activeTurnId: null,
          draftTarget: '',
          draftDisplayed: '',
          isDrafting: false,
          isSendingDraft: false,
        },
      };
    });
  } catch {
  }
}

export const subagentsStore = writable<Record<string, SubagentRecord>>({});

let initialized = false;
const callIdToSubId = new Map<string, string>();
const timers = new Map<string, ReturnType<typeof setInterval>>();
const queuedParentPrompts = new Map<
  string,
  { role: 'parent' | 'user'; content: string; timestamp: number }
>();
let draftRaf: number | null = null;

function slugify(name: string): string {
  const s = name
    .trim()
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, '-')
    .replace(/^-+|-+$/g, '')
    .slice(0, 42);
  return s || 'subagent';
}

function splitPath(raw: string): { fileName: string; fileDir: string } {
  const clean = (raw || '').replace(/\\/g, '/');
  const idx = clean.lastIndexOf('/');
  return idx >= 0
    ? { fileName: clean.slice(idx + 1), fileDir: clean.slice(0, idx) }
    : { fileName: clean, fileDir: '' };
}

function flushQueuedPrompt(subId: string) {
  const queued = queuedParentPrompts.get(subId);
  if (!queued) return;
  queuedParentPrompts.delete(subId);

  subagentsStore.update(map => {
    const rec = map[subId];
    if (!rec) return map;
    return {
      ...map,
      [subId]: {
        ...rec,
        isSendingDraft: true,
      },
    };
  });

  setTimeout(() => {
    subagentsStore.update(map => {
      const rec = map[subId];
      if (!rec) return map;
      const promptMsg: SubagentMessage = {
        id: `sub_usr_${queued.timestamp}_${Math.random().toString(36).slice(2, 6)}`,
        role: queued.role,
        content: queued.content,
        timestamp: queued.timestamp,
      };

      const msgs = [...rec.messages];
      const activeIdx = rec.activeTurnId
        ? msgs.findIndex(m => m.id === rec.activeTurnId)
        : -1;
      if (activeIdx >= 0) {
        msgs.splice(activeIdx, 0, promptMsg);
      } else {
        msgs.push(promptMsg);
      }
      return {
        ...map,
        [subId]: {
          ...rec,
          draftTarget: '',
          draftDisplayed: '',
          isDrafting: false,
          isSendingDraft: false,
          messages: msgs,
        },
      };
    });
  }, 210);
}

function ensureDraftLoop() {
  if (draftRaf !== null || typeof requestAnimationFrame === 'undefined') return;
  const step = () => {
    let anyActive = false;
    const readyToFlush: string[] = [];

    subagentsStore.update(map => {
      let changed = false;
      const next = { ...map };
      for (const id of Object.keys(next)) {
        const rec = next[id];
        if (!rec.isDrafting) continue;
        if (rec.draftDisplayed.length < rec.draftTarget.length) {
          anyActive = true;
          const remaining = rec.draftTarget.length - rec.draftDisplayed.length;
          const hasQueued = queuedParentPrompts.has(id);
          const chunk = hasQueued
            ? Math.max(4, Math.ceil(remaining / 16))
            : Math.min(24, Math.max(4, Math.ceil(remaining * 0.24)));
          const nextDisplayed = rec.draftTarget.slice(0, rec.draftDisplayed.length + chunk);
          next[id] = {
            ...rec,
            draftDisplayed: nextDisplayed,
          };
          changed = true;
          if (nextDisplayed.length >= rec.draftTarget.length && hasQueued) {
            readyToFlush.push(id);
          }
        } else if (queuedParentPrompts.has(id) && !rec.isSendingDraft) {
          readyToFlush.push(id);
        }
      }
      return changed ? next : map;
    });

    for (const id of readyToFlush) {
      flushQueuedPrompt(id);
    }

    if (anyActive) {
      draftRaf = requestAnimationFrame(step);
    } else {
      draftRaf = null;
    }
  };
  draftRaf = requestAnimationFrame(step);
}

function startTurnTimer(subId: string) {
  stopTurnTimer(subId);
  const t = setInterval(() => {
    subagentsStore.update(map => {
      const rec = map[subId];
      if (!rec || !rec.isGenerating) return map;
      return { ...map, [subId]: { ...rec, timerSecs: rec.timerSecs + 1 } };
    });
  }, 1000);
  timers.set(subId, t);
}

function stopTurnTimer(subId: string) {
  const t = timers.get(subId);
  if (t) {
    clearInterval(t);
    timers.delete(subId);
  }
}

function updateActiveAssistant(
  subId: string,
  updater: (msg: SubagentMessage, rec: SubagentRecord) => SubagentMessage,
) {
  subagentsStore.update(map => {
    const rec = map[subId];
    if (!rec) return map;
    const msgs = [...rec.messages];
    let idx = rec.activeTurnId ? msgs.findIndex(m => m.id === rec.activeTurnId) : -1;
    if (idx < 0) {
      for (let i = msgs.length - 1; i >= 0; i--) {
        if (msgs[i].role === 'assistant') {
          idx = i;
          break;
        }
      }
    }
    if (idx < 0) return map;
    msgs[idx] = updater(msgs[idx], rec);
    return { ...map, [subId]: { ...rec, messages: msgs } };
  });
}

export function clearSubagentsStore() {
  for (const id of timers.keys()) stopTurnTimer(id);
  callIdToSubId.clear();
  queuedParentPrompts.clear();
  subagentsStore.set({});
}

export async function initSubagentListeners() {
  if (initialized || typeof window === 'undefined') return;
  initialized = true;

  try {
    const { listen } = await import('@tauri-apps/api/event');

    await listen<any>('subagent-prompt-draft', e => {
      const p = e.payload || {};
      const callId: string = p.call_id || '';
      const isFollowup = Boolean(p.is_followup);
      const targetId = isFollowup
        ? (p.subagent_id || '')
        : (callIdToSubId.get(callId) || (callId ? `pending_${callId}` : ''));

      if (!targetId) return;

      const name = (p.name || '').trim() || 'Subagent';
      const slug = (p.slug || '').trim() || slugify(name);
      const text = typeof p.text === 'string' ? p.text : '';

      subagentsStore.update(map => {
        const existing = map[targetId];
        if (!existing && !isFollowup) {
          const rec: SubagentRecord = {
            id: targetId,
            name,
            slug,
            role: null,
            access: 'read_only',
            status: 'running',
            createdAt: Date.now(),
            updatedAt: Date.now(),
            messages: [],
            isGenerating: false,
            activeTurnId: null,
            timerSecs: 1,
            draftTarget: text,
            draftDisplayed: '',
            isDrafting: true,
            isSendingDraft: false,
          };
          return { ...map, [targetId]: rec };
        }
        if (!existing) return map;
        return {
          ...map,
          [targetId]: {
            ...existing,
            name: !isFollowup && p.name ? name : existing.name,
            slug: !isFollowup && p.slug ? slug : existing.slug,
            draftTarget: text,
            isDrafting: true,
          },
        };
      });

      const currentRec = get(subagentsStore)[targetId];
      if (currentRec) {
        openSubagentTab(targetId, currentRec.name, currentRec.slug);
      }
      ensureDraftLoop();
    });

    await listen<any>('subagent-created', e => {
      const p = e.payload || {};
      const sum: SubagentSummary | undefined = p.summary;
      if (!sum) return;
      const callId: string = p.call_id || '';
      const pendingId = callId ? `pending_${callId}` : '';
      if (callId) callIdToSubId.set(callId, sum.id);

      subagentsStore.update(map => {
        const next = { ...map };
        const pending = pendingId ? next[pendingId] : undefined;
        if (pending) delete next[pendingId];

        next[sum.id] = {
          id: sum.id,
          name: sum.name,
          slug: sum.slug,
          role: sum.role,
          access: sum.access,
          status: sum.status,
          createdAt: sum.created_at,
          updatedAt: sum.updated_at,
          messages: pending?.messages || [],
          isGenerating: true,
          activeTurnId: pending?.activeTurnId || null,
          timerSecs: 1,
          draftTarget: pending?.draftTarget || '',
          draftDisplayed: pending?.draftDisplayed || '',
          isDrafting: pending?.isDrafting || false,
          isSendingDraft: pending?.isSendingDraft || false,
        };
        return next;
      });

      if (pendingId) {
        promoteSubagentTab(pendingId, sum.id, sum.name, sum.slug);
      } else if (!p?.from_flock) {
        openSubagentTab(sum.id, sum.name, sum.slug);
      }
    });

    await listen<any>('subagent-message', e => {
      const p = e.payload || {};
      const subId: string = p.subagent_id || '';
      if (!subId) return;
      const role: 'parent' | 'user' = p.role === 'user' ? 'user' : 'parent';
      const content: string = p.content || '';
      const ts: number = p.timestamp || Date.now();
      const asstId = `sub_asst_${ts}_${Math.random().toString(36).slice(2, 6)}`;

      if (role === 'user') {
        subagentsStore.update(map => {
          const rec = map[subId];
          if (!rec) return map;
          const promptMsg: SubagentMessage = {
            id: `sub_usr_${ts}_${Math.random().toString(36).slice(2, 6)}`,
            role,
            content,
            timestamp: ts,
          };
          const asstMsg: SubagentMessage = {
            id: asstId,
            role: 'assistant',
            content: '',
            reasoning: '',
            steps: [],
            timestamp: ts,
          };
          return {
            ...map,
            [subId]: {
              ...rec,
              status: 'running',
              isGenerating: true,
              activeTurnId: asstId,
              timerSecs: 1,
              draftTarget: '',
              draftDisplayed: '',
              isDrafting: false,
              isSendingDraft: false,
              messages: [...rec.messages, promptMsg, asstMsg],
            },
          };
        });
        startTurnTimer(subId);
        return;
      }

      queuedParentPrompts.set(subId, { role: 'parent', content, timestamp: ts });
      subagentsStore.update(map => {
        const rec = map[subId];
        if (!rec) return map;
        const asstMsg: SubagentMessage = {
          id: asstId,
          role: 'assistant',
          content: '',
          reasoning: '',
          steps: [],
          timestamp: ts,
        };
        return {
          ...map,
          [subId]: {
            ...rec,
            status: 'running',
            isGenerating: true,
            activeTurnId: asstId,
            timerSecs: 1,
            draftTarget: content,
            isDrafting: true,
            messages: [...rec.messages, asstMsg],
          },
        };
      });
      startTurnTimer(subId);
      ensureDraftLoop();
    });

    await listen<any>('subagent-updated', e => {
      const sum: SubagentSummary | undefined = e.payload?.summary;
      if (!sum) return;
      subagentsStore.update(map => {
        const rec = map[sum.id];
        if (!rec) return map;
        return {
          ...map,
          [sum.id]: {
            ...rec,
            status: sum.status,
            updatedAt: sum.updated_at,
            isGenerating: sum.status === 'running' ? rec.isGenerating : false,
          },
        };
      });
      if (sum.status !== 'running') stopTurnTimer(sum.id);
    });

    await listen<any>('subagent-turn-done', e => {
      const p = e.payload || {};
      const subId: string = p.subagent_id || '';
      if (!subId) return;
      stopTurnTimer(subId);
      subagentsStore.update(map => {
        const rec = map[subId];
        if (!rec) return map;
        const msgs = rec.messages.map(m => {
          if (m.id !== rec.activeTurnId) return m;
          const closedSteps = (m.steps || []).map(s =>
            s.status === 'running' ? { ...s, status: 'done' as const } : s,
          );
          return {
            ...m,
            content: m.content || p.content || '',
            durationSecs: p.duration_secs || rec.timerSecs,
            steps: closedSteps,
          };
        });
        return {
          ...map,
          [subId]: {
            ...rec,
            isGenerating: false,
            activeTurnId: null,
            messages: msgs,
          },
        };
      });
    });

    await listen<any>('stream-token', e => {
      const p = e.payload;
      if (!p?.is_subagent_stream || !p?.subagent_id) return;
      const subId: string = p.subagent_id;
      const delta: string = p.delta || '';
      if (!delta) return;

      updateActiveAssistant(subId, msg => {
        if (p.kind === 'reasoning') {
          const steps = [...(msg.steps || [])];
          let rStep = steps.find(s => s.kind === 'reasoning' && s.status === 'running');
          if (!rStep) {
            rStep = {
              id: `r_${Date.now()}`,
              kind: 'reasoning',
              title: 'Thinking...',
              content: delta,
              status: 'running',
              timestamp: Date.now(),
            };
            steps.push(rStep);
          } else {
            rStep.content = (rStep.content || '') + delta;
          }
          return { ...msg, reasoning: (msg.reasoning || '') + delta, steps };
        }
        return { ...msg, content: (msg.content || '') + delta };
      });
    });

    await listen<any>('stream-tool-call', e => {
      const p = e.payload;
      if (!p?.is_subagent_stream || !p?.subagent_id) return;
      if (
        p?.name === 'spawn_subagent' ||
        p?.name === 'message_subagent' ||
        p?.name === 'close_subagent' ||
        p?.name === 'todo_write'
      )
        return;

      const subId: string = p.subagent_id;
      const name: string = p.name || '';
      const id: string = p.id || `tc_${Date.now()}`;
      const path: string = p.path || '';
      const { fileName, fileDir } = splitPath(path);

      let kind: CodeStep['kind'] = 'command';
      let title = `Running ${name}...`;
      if (name === 'read_file') {
        kind = 'read';
        title = fileName ? `Reading ${fileName}` : 'Reading file...';
      } else if (name === 'write_file') {
        kind = 'write';
        title = fileName ? `Write ${fileName}` : 'Writing file...';
      } else if (name === 'edit_file' || name === 'patch_lines' || name === 'edit_file_lines') {
        kind = 'edit';
        title = fileName ? `Edit ${fileName}` : 'Editing file...';
      } else if (name === 'list_dir') {
        kind = 'list_dir';
        title = path && path !== '.' ? `Listing ${path}` : 'Listing files...';
      } else if (name === 'glob' || name === 'grep' || name === 'search_in_files' || name === 'web_search') {
        kind = 'search';
        title = p.pattern || p.query ? `Search "${p.pattern || p.query}"` : 'Searching...';
      } else if (name === 'run_command') {
        kind = 'command';
        title = p.description ? `Running ${p.description}` : `Running ${p.command || 'command'}`;
      }

      updateActiveAssistant(subId, msg => {
        const steps = (msg.steps || []).map(s =>
          s.kind === 'reasoning' && s.status === 'running'
            ? { ...s, status: 'done' as const, title: 'Thought' }
            : s,
        );
        if (steps.some(s => s.id === id)) return { ...msg, steps };
        const newStep: CodeStep = {
          id,
          kind,
          title,
          description: p.description,
          fileName,
          fileDir,
          liveLines: p.lines || p.lines_added || 0,
          linesAdded: p.lines_added || 0,
          linesRemoved: p.lines_removed || 0,
          fileContent: name === 'run_command' ? '' : (p.partial_content || ''),
          detail: path || p.command || p.process_id || p.pattern || p.query || '',
          status: 'running',
          timestamp: Date.now(),
        };
        return { ...msg, steps: [...steps, newStep] };
      });
    });

    await listen<any>('stream-tool-delta', e => {
      const p = e.payload;
      if (!p?.is_subagent_stream || !p?.subagent_id) return;
      if (
        p?.name === 'spawn_subagent' ||
        p?.name === 'message_subagent' ||
        p?.name === 'close_subagent' ||
        p?.name === 'todo_write'
      )
        return;

      const subId: string = p.subagent_id;
      const id: string = p.id || '';
      const name: string = p.name || '';
      const path: string = p.path || '';
      const { fileName, fileDir } = splitPath(path);

      updateActiveAssistant(subId, msg => {
        const steps = [...(msg.steps || [])];
        const idx = steps.findIndex(s => s.id === id);
        if (idx < 0) return msg;
        const cur = steps[idx];
        steps[idx] = {
          ...cur,
          fileName: fileName || cur.fileName,
          fileDir: fileDir || cur.fileDir,
          detail: path || p.command || cur.detail,
          liveLines: p.lines ?? cur.liveLines,
          linesAdded: p.lines_added ?? cur.linesAdded,
          linesRemoved: p.lines_removed ?? cur.linesRemoved,
          fileContent: name === 'run_command' ? cur.fileContent : (p.partial_content ?? cur.fileContent),
        };
        return { ...msg, steps };
      });
    });

    await listen<any>('stream-tool-result', e => {
      const p = e.payload;
      if (!p?.is_subagent_stream || !p?.subagent_id) return;
      if (
        p?.name === 'spawn_subagent' ||
        p?.name === 'message_subagent' ||
        p?.name === 'close_subagent' ||
        p?.name === 'todo_write'
      )
        return;

      const subId: string = p.subagent_id;
      const id: string = p.id || '';
      const name: string = p.name || '';
      const path: string = p.path || '';
      const { fileName, fileDir } = splitPath(path);

      if (
        path &&
        !p.error &&
        !p.error &&
        (name === 'write_file' ||
          name === 'edit_file' ||
          name === 'patch_lines' ||
          name === 'edit_file_lines')
      ) {
        const diffInfo =
          Array.isArray(p.diff_entries) && p.diff_entries.length > 0
            ? {
                diffEntries: p.diff_entries,
                linesAdded: p.lines_added ?? 0,
                linesRemoved: p.lines_removed ?? 0,
              }
            : undefined;
        registerCanvasFile(path, p.file_content || p.content || '', diffInfo);
        notifyWorkspaceFilesChanged();
      }

      updateActiveAssistant(subId, msg => {
        const steps = [...(msg.steps || [])];
        const idx = steps.findIndex(s => s.id === id);
        const existing = idx >= 0 ? steps[idx] : undefined;

        const mappedKind: CodeStep['kind'] =
          existing?.kind ??
          (name === 'write_file'
            ? 'write'
            : name === 'edit_file' || name === 'patch_lines' || name === 'edit_file_lines'
              ? 'edit'
              : name === 'read_file'
                ? 'read'
                : name === 'list_dir'
                  ? 'list_dir'
                  : name === 'glob' || name === 'grep' || name === 'search_in_files' || name === 'web_search'
                    ? 'search'
                    : 'command');

        let finalTitle = existing?.title || `Ran ${name}`;
        let linesCount: number | undefined;
        if (name === 'write_file' && (fileName || existing?.fileName)) {
          const fn = fileName || existing?.fileName || '';
          const mLines = p.content ? String(p.content).match(/(\d+)\s*lines/) : null;
          linesCount = mLines
            ? parseInt(mLines[1], 10)
            : p.file_content
              ? String(p.file_content).split('\n').length
              : existing?.liveLines;
          finalTitle = `Wrote ${fn}`;
        } else if ((name === 'edit_file' || name === 'patch_lines' || name === 'edit_file_lines') && (fileName || existing?.fileName)) {
          finalTitle = `Edited ${fileName || existing?.fileName}`;
        } else if (name === 'read_file' && (path || existing?.detail)) {
          finalTitle = `Read file ${path || existing?.detail}`;
        } else if (name === 'list_dir') {
          finalTitle = path && path !== '.' ? `Listed directory ${path}` : 'Listed files';
        } else if (name === 'glob') {
          finalTitle = `Found files "${p.pattern || p.query || existing?.detail || ''}"`;
        } else if (name === 'grep') {
          finalTitle = `Searched "${p.pattern || p.query || existing?.detail || ''}"`;
        } else if (name === 'search_in_files') {
          finalTitle = `Searched "${p.query || existing?.detail || ''}" in files`;
        } else if (name === 'web_search') {
          finalTitle = `Web search "${p.query || existing?.detail || ''}"`;
        } else if (name === 'run_command') {
          finalTitle = p.description || existing?.description ? `Ran ${p.description || existing?.description}` : 'Ran command';
        }

        const updated: CodeStep = {
          ...(existing || {
            id,
            kind: mappedKind,
            timestamp: Date.now(),
          }),
          kind: mappedKind,
          title: finalTitle,
          description: p.description || existing?.description,
          detail: path || p.command || p.process_id || p.pattern || p.query || existing?.detail || '',
          fileName: fileName || existing?.fileName,
          fileDir: fileDir || existing?.fileDir,
          linesDelta: linesCount ?? p.lines_added ?? existing?.liveLines ?? 0,
          liveLines: undefined,
          linesAdded: p.lines_added !== undefined ? p.lines_added : existing?.linesAdded,
          linesRemoved: p.lines_removed !== undefined ? p.lines_removed : existing?.linesRemoved,
          startLine: p.start_line ?? existing?.startLine,
          diffEntries: p.diff_entries ?? existing?.diffEntries,
          content: p.content || p.error || '',
          fileContent: p.file_content || p.content || existing?.fileContent || '',
          status: p.error ? 'error' : 'done',
          error: p.error || undefined,
        };
        if (idx >= 0) steps[idx] = updated;
        else steps.push(updated);
        return { ...msg, steps };
      });
    });
  } catch {}
}
