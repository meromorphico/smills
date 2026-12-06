<script lang="ts">
  import { tick } from 'svelte';
  import { fade, slide } from 'svelte/transition';
  import { cubicOut } from 'svelte/easing';
  import { subagentsStore, hydrateSubagent } from '../stores/subagents';
  import { openFileTab, openReviewTab, sessionFiles, activeProjectRoot } from '../stores/canvas';
  import { groupStepsForDisplay, fmtDuration } from '../utils/stepGrouping';
  import { smoothReveal } from '../utils/transitions';
  import SubagentGlyph from './SubagentGlyph.svelte';
  import WorkingGlyph from './WorkingGlyph.svelte';
  import ArrowPlaneMorph from './ArrowPlaneMorph.svelte';
  import FileTypeIcon from './FileTypeIcon.svelte';
  import Odometer from './Odometer.svelte';
  import Markdown from './Markdown.svelte';
  import SmartDiffViewer from './SmartDiffViewer.svelte';
  import Icon from './Icon.svelte';
  import type { CodeStep, SubagentRecord } from '../types';

  interface Props {
    subagentId: string;
  }

  let { subagentId }: Props = $props();

  const sub = $derived<SubagentRecord | undefined>($subagentsStore[subagentId]);
  $effect(() => {
    if (subagentId && !$subagentsStore[subagentId]) {
      hydrateSubagent(subagentId);
    }
  });
  const fmtCount = (n: number): string => Math.round(n).toLocaleString('en-US').replace(/,/g, ' ');

  let draft = $state('');
  let sending = $state(false);
  let messagesEl = $state<HTMLDivElement | null>(null);
  let draftViewEl = $state<HTMLDivElement | null>(null);
  let openStepsByMsg = $state<Record<string, boolean>>({});
  let expandedStepIds = $state<Record<string, boolean>>({});
  let expandedGroupIds = $state<Record<string, boolean>>({});
  let workspaceFilePaths = $state<string[]>([]);

  const canSend = $derived(!sub?.isGenerating && !sub?.isDrafting && draft.trim().length > 0);

  const knownFiles = $derived.by(() => {
    const set = new Set<string>(workspaceFilePaths);
    for (const k of Object.keys($sessionFiles)) set.add(k);
    return Array.from(set);
  });

  $effect(() => {
    const root = $activeProjectRoot;
    if (!root) {
      workspaceFilePaths = [];
      return;
    }
    void import('@tauri-apps/api/core')
      .then(({ invoke }) => invoke<string[]>('list_workspace_tree', { projectRoot: root }))
      .then(paths => {
        if (Array.isArray(paths)) workspaceFilePaths = paths;
      })
      .catch(() => {});
  });

  function toggleMsgSteps(msgId: string) {
    openStepsByMsg = { ...openStepsByMsg, [msgId]: !(openStepsByMsg[msgId] ?? false) };
  }

  function toggleStep(stepId: string) {
    expandedStepIds = { ...expandedStepIds, [stepId]: !expandedStepIds[stepId] };
  }

  function toggleGroup(groupId: string) {
    expandedGroupIds = { ...expandedGroupIds, [groupId]: !expandedGroupIds[groupId] };
  }

  function isExpandable(step: CodeStep): boolean {
    if (step.status !== 'running') {
      return Boolean(
        step.content ||
          step.fileContent ||
          (step.diffEntries && step.diffEntries.length > 0) ||
          step.error,
      );
    }
    return step.kind === 'command' || step.kind === 'reasoning';
  }

  function getCodeLines(step: CodeStep): string[] {
    const raw = step.fileContent || step.content || '';
    if (!raw) return [];
    return raw.split('\n').slice(0, 260);
  }

  function openChipFile(p: string, line?: number) {
    const norm = p.replace(/\\/g, '/');
    const sess = $sessionFiles[norm];
    openFileTab(norm, {
      line,
      mode: sess?.diffInfo && !line ? 'diff' : 'code',
      content: sess?.content,
      diffInfo: sess?.diffInfo,
    });
  }

  function getSubagentMsgChangedFiles(steps: CodeStep[] | undefined) {
    const map = new Map<string, { path: string; fileName: string; linesAdded: number; linesRemoved: number }>();
    for (const s of steps || []) {
      if ((s.kind === 'write' || s.kind === 'edit') && s.status === 'done') {
        const p = (s.detail || s.fileName || '').replace(/\\/g, '/');
        if (!p) continue;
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
          });
        }
      }
    }
    const files = Array.from(map.values());
    const totalAdded = files.reduce((acc, f) => acc + f.linesAdded, 0);
    const totalRemoved = files.reduce((acc, f) => acc + f.linesRemoved, 0);
    return { files, totalAdded, totalRemoved };
  }

  $effect(() => {
    const count = sub?.messages.length ?? 0;
    const lastContentLen = sub?.messages[count - 1]?.content?.length ?? 0;
    const lastStepsLen = sub?.messages[count - 1]?.steps?.length ?? 0;
    void count;
    void lastContentLen;
    void lastStepsLen;
    void tick().then(() => {
      if (messagesEl) {
        messagesEl.scrollTop = messagesEl.scrollHeight;
      }
    });
  });

  $effect(() => {
    void sub?.draftDisplayed;
    if (draftViewEl) {
      draftViewEl.scrollTop = draftViewEl.scrollHeight;
    }
  });

  async function handleSend() {
    if (!sub || sub.isGenerating || sub.isDrafting || sending) return;
    const text = draft.trim();
    if (!text) return;
    draft = '';
    sending = true;
    try {
      const { invoke } = await import('@tauri-apps/api/core');
      await invoke('send_user_message_to_subagent', {
        subagentId: sub.id,
        message: text,
      });
    } catch {
      draft = text;
    } finally {
      sending = false;
    }
  }

  async function handleStop() {
    if (!sub) return;
    try {
      const { invoke } = await import('@tauri-apps/api/core');
      await invoke('stop_subagent', { subagentId: sub.id });
    } catch {}
  }

  function handleKeydown(e: KeyboardEvent) {
    if (e.key === 'Enter' && !e.shiftKey) {
      e.preventDefault();
      void handleSend();
    }
  }
</script>

<div class="sub-panel-root" in:fade={{ duration: 220, easing: cubicOut }}>
  {#if !sub}
    <div class="sub-empty">
      <SubagentGlyph status="idle" size={20} />
      <span>Subagent session unavailable</span>
    </div>
  {:else}
    <div class="sub-header">
      <div class="sub-head-left">
        <SubagentGlyph status={sub.status} size={15} />
        <span class="sub-head-name">{sub.name}</span>
        <span class="sub-access-badge">
          {sub.access === 'full' ? 'Full' : 'Read-only'}
        </span>
      </div>
      <div class="sub-head-right">
        <span class="sub-status-pill" class:running={sub.status === 'running'}>
          {#if sub.status === 'running'}
            Working for {fmtDuration(sub.timerSecs)}
          {:else if sub.status === 'completed'}
            Completed
          {:else if sub.status === 'error'}
            Error
          {:else}
            Idle
          {/if}
        </span>
      </div>
    </div>

    <div class="sub-conversation" bind:this={messagesEl}>
      {#if sub.messages.length === 0 && sub.isDrafting}
        <div class="sub-draft-intro">
          <SubagentGlyph status="running" size={15} />
          <span>Preparing task from Smills Code...</span>
        </div>
      {/if}

      {#each sub.messages as msg (msg.id)}
        {#if msg.role === 'parent'}
          <div class="sub-parent-row sub-msg-in">
            <div class="sub-parent-cap">From Smills Code</div>
            <div class="sub-parent-pill">{msg.content}</div>
          </div>
        {:else if msg.role === 'user'}
          <div class="sub-user-row sub-msg-in">
            <div class="sub-user-pill">{msg.content}</div>
          </div>
        {:else}
          {@const isActiveTurn = sub.isGenerating && sub.activeTurnId === msg.id}
          {@const stepsOpen = openStepsByMsg[msg.id] ?? isActiveTurn}
          <div class="sub-asst-row sub-msg-in">
            {#if (msg.steps && msg.steps.length > 0) || isActiveTurn}
              <div class="sub-work-head">
                {#if isActiveTurn}
                  <WorkingGlyph size={16} />
                  <button
                    type="button"
                    class="sub-work-btn"
                    onclick={() => toggleMsgSteps(msg.id)}
                  >
                    <span class="sub-work-wave">Working for {fmtDuration(sub.timerSecs)}</span>
                    <span class="sub-chev" class:open={stepsOpen}>
                      <Icon name="chevron" size={11} />
                    </span>
                  </button>
                {:else}
                  <button
                    type="button"
                    class="sub-work-btn done"
                    onclick={() => toggleMsgSteps(msg.id)}
                  >
                    <span>Worked for {fmtDuration(msg.durationSecs || 1)}</span>
                    <span class="sub-chev" class:open={stepsOpen}>
                      <Icon name="chevron" size={11} />
                    </span>
                  </button>
                {/if}
              </div>

              {#if stepsOpen && msg.steps && msg.steps.length > 0}
                <div class="sub-steps-container" transition:smoothReveal={{ duration: 240 }}>
                  {#each groupStepsForDisplay(msg.steps) as entry (entry.type === 'single' ? entry.step.id : entry.id)}
                    {#if entry.type === 'group'}
                      <div class="sub-step-group tool-blur-in">
                        <button
                          type="button"
                          class="sub-step-row expandable"
                          onclick={() => toggleGroup(entry.id)}
                        >
                          <span class="sub-step-ico" class:running={entry.running}>
                            {#if entry.groupKind === 'read'}
                              <Icon name="file" size={13} strokeWidth={1.7} />
                            {:else if entry.groupKind === 'search'}
                              <Icon name="search" size={13} strokeWidth={1.7} />
                            {:else}
                              <Icon name="folder" size={13} strokeWidth={1.7} />
                            {/if}
                          </span>
                          <span class="sub-step-title" class:wave={entry.running}>
                            {entry.label}
                          </span>
                          <span class="sub-chev" class:open={expandedGroupIds[entry.id]}>
                            <Icon name="chevron" size={11} />
                          </span>
                        </button>
                        {#if expandedGroupIds[entry.id]}
                          <div class="sub-group-items" transition:smoothReveal={{ duration: 240 }}>
                            {#each entry.steps as subStep (subStep.id)}
                              <div class="sub-group-item">
                                <span class="sub-step-ico">
                                  {#if subStep.kind === 'read'}
                                    <Icon name="file" size={12} strokeWidth={1.7} />
                                  {:else if subStep.kind === 'search'}
                                    <Icon name="search" size={12} strokeWidth={1.7} />
                                  {:else}
                                    <Icon name="folder" size={12} strokeWidth={1.7} />
                                  {/if}
                                </span>
                                {#if subStep.kind === 'read' && (subStep.detail || subStep.fileName)}
                                  <span class="sub-action-tag">Read</span>
                                  <span
                                    role="button"
                                    tabindex="0"
                                    class="sub-file-link"
                                    onclick={() => openFileTab(subStep.detail || subStep.fileName || '', { mode: 'code' })}
                                    onkeydown={e => {
                                      if (e.key === 'Enter' || e.key === ' ') {
                                        openFileTab(subStep.detail || subStep.fileName || '', { mode: 'code' });
                                      }
                                    }}
                                  >
                                    {subStep.fileName || subStep.detail}
                                  </span>
                                {:else}
                                  <span class="sub-step-title">{subStep.title}</span>
                                {/if}
                              </div>
                            {/each}
                          </div>
                        {/if}
                      </div>
                    {:else}
                      {@const step = entry.step}
                      <div class="sub-step-item tool-blur-in">
                        <button
                          type="button"
                          class="sub-step-row"
                          class:expandable={isExpandable(step)}
                          onclick={() => isExpandable(step) && toggleStep(step.id)}
                        >
                          <span class="sub-step-ico" class:running={step.status === 'running'}>
                            {#if step.kind === 'reasoning'}
                              <Icon name="bulb" size={13} strokeWidth={1.7} />
                            {:else if step.kind === 'read'}
                              <Icon name="file" size={13} strokeWidth={1.7} />
                            {:else if step.kind === 'write' || step.kind === 'edit'}
                              <Icon name="pencil" size={13} strokeWidth={1.7} />
                            {:else if step.kind === 'command' || step.kind === 'terminal_group'}
                              <Icon name="terminal" size={13} strokeWidth={1.7} />
                            {:else if step.kind === 'list_dir'}
                              <Icon name="folder" size={13} strokeWidth={1.7} />
                            {:else}
                              <Icon name="search" size={13} strokeWidth={1.7} />
                            {/if}
                          </span>

                          {#if (step.kind === 'write' || step.kind === 'edit') && step.status !== 'running'}
                            <span class="sub-action-tag" class:edited={step.kind === 'edit' && step.status === 'done'}>
                              {#if step.kind === 'edit'}
                                {step.status === 'done' ? 'Edited' : 'Edit failed'}
                              {:else}
                                {step.status === 'done' ? 'Wrote' : 'Write failed'}
                              {/if}
                            </span>
                            <FileTypeIcon fileName={step.fileName || step.detail || ''} class="w-3.5 h-3.5" />
                            <span
                              role="button"
                              tabindex="0"
                              class="sub-file-link"
                              onclick={e => {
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
                              onkeydown={e => {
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
                              <span class="sub-file-dir">{step.fileDir}</span>
                            {/if}
                            {#if step.status !== 'error'}
                              {@const liveAdded = step.kind === 'edit'
                                ? (step.linesAdded ?? 0)
                                : (step.linesAdded ?? step.linesDelta ?? step.liveLines ?? 0)}
                              {@const liveRemoved = step.linesRemoved ?? 0}
                              {#if liveAdded > 0 || liveRemoved > 0}
                                <span class="sub-delta">
                                  {#if liveAdded > 0}
                                    <span class="add"><Odometer value={'+' + fmtCount(liveAdded)} /></span>
                                  {/if}
                                  {#if liveRemoved > 0}
                                    <span class="del"><Odometer value={'-' + fmtCount(liveRemoved)} /></span>
                                  {/if}
                                </span>
                              {/if}
                            {/if}
                          {:else if step.kind === 'read' && step.status !== 'running' && (step.detail || step.fileName)}
                            <span class="sub-action-tag">Read</span>
                            <FileTypeIcon fileName={step.fileName || step.detail || ''} class="w-3.5 h-3.5" />
                            <span
                              role="button"
                              tabindex="0"
                              class="sub-file-link"
                              onclick={e => {
                                e.stopPropagation();
                                openFileTab(step.detail || step.fileName || '', { mode: 'code' });
                              }}
                              onkeydown={e => {
                                if (e.key === 'Enter' || e.key === ' ') {
                                  e.stopPropagation();
                                  openFileTab(step.detail || step.fileName || '', { mode: 'code' });
                                }
                              }}
                            >
                              {step.fileName || step.detail}
                            </span>
                            {#if step.fileDir}
                              <span class="sub-file-dir">{step.fileDir}</span>
                            {/if}
                          {:else}
                            <span class="sub-step-title" class:wave={step.status === 'running'}>
                              {step.title}
                            </span>
                          {/if}

                          {#if isExpandable(step)}
                            <span class="sub-chev" class:open={expandedStepIds[step.id]}>
                              <Icon name="chevron" size={11} />
                            </span>
                          {/if}
                        </button>

                        {#if expandedStepIds[step.id] && isExpandable(step)}
                          <div class="sub-step-body" transition:smoothReveal={{ duration: 240 }}>
                            {#if step.kind === 'edit' && step.diffEntries && step.diffEntries.length > 0}
                              <SmartDiffViewer
                                filePath={step.fileName || step.detail || 'file'}
                                diffEntries={step.diffEntries}
                                fileContent={step.fileContent}
                                linesAdded={step.linesAdded}
                                linesRemoved={step.linesRemoved}
                                compact={true}
                                maxHeight="360px"
                              />
                            {:else if step.kind === 'write' || step.kind === 'edit' || step.kind === 'read'}
                              <div class="sub-code-panel">
                                <div class="sub-code-scroll">
                                  {#each getCodeLines(step) as line, idx}
                                    <div class="sub-code-row">
                                      <span class="sub-code-num">{idx + 1}</span>
                                      <span class="sub-code-txt">{line}</span>
                                    </div>
                                  {/each}
                                </div>
                              </div>
                            {:else}
                              <pre class="sub-step-pre">{step.error || step.content || step.fileContent}</pre>
                            {/if}
                          </div>
                        {/if}
                      </div>
                    {/if}
                  {/each}
                </div>
              {/if}
            {/if}

            {#if msg.content}
              <div class="sub-asst-md">
                <Markdown
                  source={msg.content}
                  streaming={isActiveTurn}
                  enableFileChips={true}
                  {knownFiles}
                  onOpenFile={(p, line) => openChipFile(p, line)}
                />
              </div>
            {:else if isActiveTurn && (!msg.steps || msg.steps.length === 0)}
              <div class="sub-typing">
                <span></span><span></span><span></span>
              </div>
            {/if}

            {#if !isActiveTurn}
              {@const review = getSubagentMsgChangedFiles(msg.steps)}
              {#if review.files.length > 0}
                <div class="sub-review-bar">
                  <div class="sub-review-head">
                    <span class="sub-review-summary">
                      <span class="sub-review-count">
                        {review.files.length} {review.files.length === 1 ? 'file' : 'files'} changed
                      </span>
                      {#if review.totalAdded > 0 || review.totalRemoved > 0}
                        <span class="sub-delta inline">
                          {#if review.totalAdded > 0}<span class="add">+{review.totalAdded}</span>{/if}
                          {#if review.totalRemoved > 0}<span class="del">-{review.totalRemoved}</span>{/if}
                        </span>
                      {/if}
                    </span>
                    <button
                      type="button"
                      class="sub-review-btn"
                      onclick={() => openReviewTab(review.files[0].path)}
                    >
                      Review
                    </button>
                  </div>
                  <div class="sub-review-files">
                    {#each review.files as rf (rf.path)}
                      <button
                        type="button"
                        class="sub-review-file"
                        onclick={() => openFileTab(rf.path, { mode: 'diff' })}
                      >
                        <FileTypeIcon fileName={rf.fileName} class="w-3.5 h-3.5" />
                        <span class="sub-file-link">{rf.fileName}</span>
                        {#if rf.linesAdded > 0 || rf.linesRemoved > 0}
                          <span class="sub-delta inline">
                            {#if rf.linesAdded > 0}<span class="add">+{rf.linesAdded}</span>{/if}
                            {#if rf.linesRemoved > 0}<span class="del">-{rf.linesRemoved}</span>{/if}
                          </span>
                        {/if}
                      </button>
                    {/each}
                  </div>
                </div>
              {/if}
            {/if}
          </div>
        {/if}
      {/each}
    </div>

    <div class="sub-docked-input">
      <div class="sub-input-pill" class:drafting={sub.isDrafting}>
        {#if sub.isDrafting}
          <div class="sub-draft-view" bind:this={draftViewEl}>
            <span>{sub.draftDisplayed}</span><span class="sub-draft-caret"></span>
          </div>
        {:else}
          <textarea
            bind:value={draft}
            rows="1"
            class="sub-textarea"
            placeholder="Message subagent..."
            disabled={sub.isGenerating}
            onkeydown={handleKeydown}
          ></textarea>
        {/if}

        <div class="sub-input-bottom">

          <div class="sub-handle-static" aria-label={sub.slug}>
            <SubagentGlyph status={sub.status} size={13} />
            <span>{sub.slug}</span>
          </div>

          <div class="sub-input-actions">
            {#if sub.isGenerating && !sub.isDrafting && !sub.isSendingDraft}
              <button
                type="button"
                class="sub-stop-btn"
                onclick={handleStop}
                title="Stop subagent"
                aria-label="Stop subagent"
              >
                <span class="sub-stop-sq"></span>
              </button>
            {:else}
              <button
                type="button"
                class="sub-send-btn"
                class:ready={canSend || sub.isDrafting || sub.isSendingDraft}
                disabled={!canSend || sending}
                onclick={handleSend}
                title="Send message"
                aria-label="Send message"
              >
                <ArrowPlaneMorph
                  direction="up"
                  launching={sub.isSendingDraft}
                  ready={canSend || sub.isDrafting || sub.isSendingDraft}
                  size={16}
                  strokeWidth={2.2}
                />
              </button>
            {/if}
          </div>
        </div>
      </div>
    </div>
  {/if}
</div>

<style>
  .sub-panel-root {
    position: relative;
    flex: 1;
    display: flex;
    flex-direction: column;
    height: 100%;
    min-height: 0;
    overflow: hidden;
    background: transparent;
  }

  .sub-empty {
    flex: 1;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 8px;
    color: rgba(255, 255, 255, 0.45);
    font-size: 12.5px;
  }

  :global(.light-theme) .sub-empty {
    color: rgba(0, 0, 0, 0.45);
  }

  .sub-header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    padding: 10px 14px 6px;
    flex-shrink: 0;
  }

  .sub-head-left {
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
  }

  .sub-head-name {
    font-size: 13px;
    font-weight: 650;
    color: #ffffff;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  :global(.light-theme) .sub-head-name {
    color: #111111;
  }

  .sub-access-badge {
    font-size: 10.5px;
    font-weight: 600;
    padding: 2px 7px;
    border-radius: 999px;
    background: rgba(255, 255, 255, 0.08);
    color: rgba(255, 255, 255, 0.65);
    flex-shrink: 0;
  }

  :global(.light-theme) .sub-access-badge {
    background: rgba(0, 0, 0, 0.07);
    color: rgba(0, 0, 0, 0.62);
  }

  .sub-head-right {
    flex-shrink: 0;
  }

  .sub-status-pill {
    font-size: 11px;
    font-weight: 550;
    padding: 2px 9px;
    border-radius: 999px;
    background: rgba(255, 255, 255, 0.08);
    color: rgba(255, 255, 255, 0.72);
  }

  .sub-status-pill.running {
    background: rgba(255, 255, 255, 0.13);
    color: #ffffff;
  }

  :global(.light-theme) .sub-status-pill {
    background: rgba(0, 0, 0, 0.07);
    color: rgba(0, 0, 0, 0.66);
  }

  :global(.light-theme) .sub-status-pill.running {
    background: rgba(0, 0, 0, 0.11);
    color: #111111;
  }

  .sub-conversation {
    position: relative;
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    overflow-x: hidden;
    padding: 16px 14px 124px;
    display: flex;
    flex-direction: column;
    gap: 12px;
    -webkit-mask-image: linear-gradient(
      to bottom,
      transparent 0px,
      #000 28px,
      #000 calc(100% - 108px),
      transparent calc(100% - 14px)
    );
    mask-image: linear-gradient(
      to bottom,
      transparent 0px,
      #000 28px,
      #000 calc(100% - 108px),
      transparent calc(100% - 14px)
    );
  }

  .sub-msg-in {
    animation: sub-msg-enter 320ms cubic-bezier(0.16, 1, 0.3, 1) both;
  }

  @keyframes sub-msg-enter {
    from {
      opacity: 0;
      filter: blur(6px);
      transform: translateY(10px);
    }
    to {
      opacity: 1;
      filter: blur(0px);
      transform: translateY(0);
    }
  }

  .tool-blur-in {
    animation: tool-blur-enter 260ms cubic-bezier(0.16, 1, 0.3, 1) both;
  }

  @keyframes tool-blur-enter {
    from {
      opacity: 0;
      filter: blur(4px);
      transform: translateY(4px);
    }
    to {
      opacity: 1;
      filter: blur(0px);
      transform: translateY(0);
    }
  }

  .sub-draft-intro {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    font-size: 12px;
    color: rgba(255, 255, 255, 0.58);
    padding: 8px 4px;
  }

  :global(.light-theme) .sub-draft-intro {
    color: rgba(0, 0, 0, 0.56);
  }

  .sub-parent-row {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 3px;
  }

  .sub-parent-cap {
    font-size: 10.5px;
    font-weight: 600;
    color: rgba(255, 255, 255, 0.42);
    padding-left: 4px;
  }

  :global(.light-theme) .sub-parent-cap {
    color: rgba(0, 0, 0, 0.44);
  }

  .sub-parent-pill {
    max-width: 94%;
    padding: 9px 12px;
    border-radius: 16px;
    background: rgba(255, 255, 255, 0.07);
    color: rgba(255, 255, 255, 0.92);
    font-size: 12.5px;
    line-height: 1.45;
    white-space: pre-wrap;
    word-break: break-word;
  }

  :global(.light-theme) .sub-parent-pill {
    background: rgba(0, 0, 0, 0.06);
    color: #111111;
  }

  .sub-user-row {
    display: flex;
    justify-content: flex-end;
  }

  .sub-user-pill {
    max-width: 86%;
    padding: 8px 12px;
    border-radius: 16px;
    background: rgba(255, 255, 255, 0.14);
    color: #ffffff;
    font-size: 12.5px;
    line-height: 1.45;
    white-space: pre-wrap;
    word-break: break-word;
  }

  :global(.light-theme) .sub-user-pill {
    background: #141416;
    color: #ffffff;
  }

  .sub-asst-row {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .sub-work-head {
    display: flex;
    align-items: center;
    gap: 6px;
  }

  .sub-work-btn {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    padding: 0;
    border: none;
    background: transparent;
    color: rgba(255, 255, 255, 0.65);
    font-family: var(--font-sans);
    font-size: 11.5px;
    font-weight: 550;
    cursor: pointer;
  }

  .sub-work-btn:hover {
    color: #ffffff;
  }

  :global(.light-theme) .sub-work-btn {
    color: rgba(0, 0, 0, 0.58);
  }

  :global(.light-theme) .sub-work-btn:hover {
    color: #111111;
  }

  .sub-work-wave {
    color: rgba(255, 255, 255, 0.9);
  }

  :global(.light-theme) .sub-work-wave {
    color: #111111;
  }

  .sub-chev {
    display: inline-flex;
    transition: transform 160ms ease;
    transform: rotate(-90deg);
  }

  .sub-chev.open {
    transform: rotate(0deg);
  }

  .sub-steps-container {
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding-left: 4px;
  }

  .sub-step-row {
    width: 100%;
    display: flex;
    align-items: center;
    gap: 7px;
    padding: 3px 6px;
    border: none;
    border-radius: 9px;
    background: transparent;
    color: rgba(255, 255, 255, 0.78);
    font-family: var(--font-sans);
    font-size: 12px;
    text-align: left;
  }

  .sub-step-row.expandable {
    cursor: pointer;
  }

  .sub-step-row.expandable:hover {
    background: rgba(255, 255, 255, 0.06);
  }

  :global(.light-theme) .sub-step-row {
    color: rgba(0, 0, 0, 0.76);
  }

  :global(.light-theme) .sub-step-row.expandable:hover {
    background: rgba(0, 0, 0, 0.05);
  }

  .sub-step-ico {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    color: rgba(255, 255, 255, 0.56);
    flex-shrink: 0;
  }

  .sub-step-ico.running {
    color: #ffffff;
  }

  :global(.light-theme) .sub-step-ico {
    color: rgba(0, 0, 0, 0.55);
  }

  .sub-step-title {
    flex: 1;
    min-width: 0;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .sub-step-title.wave {
    color: #ffffff;
  }

  :global(.light-theme) .sub-step-title.wave {
    color: #111111;
  }

  .sub-group-items {
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding: 2px 0 4px 18px;
  }

  .sub-group-item {
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: 11.5px;
    color: rgba(255, 255, 255, 0.62);
    padding: 1px 0;
  }

  :global(.light-theme) .sub-group-item {
    color: rgba(0, 0, 0, 0.6);
  }

  .sub-action-tag {
    font-size: 11px;
    font-weight: 600;
    color: rgba(255, 255, 255, 0.55);
    flex-shrink: 0;
  }

  .sub-file-link {
    font-weight: 550;
    color: #ffffff;
    cursor: pointer;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    flex-shrink: 0;
  }

  .sub-file-link:hover {
    text-decoration: underline;
  }

  :global(.light-theme) .sub-file-link {
    color: #111111;
  }

  .sub-file-dir {
    font-size: 11px;
    color: rgba(255, 255, 255, 0.38);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    min-width: 0;
  }

  :global(.light-theme) .sub-file-dir {
    color: rgba(0, 0, 0, 0.42);
  }

  .sub-delta {
    display: inline-flex;
    gap: 5px;
    font-family: var(--font-mono, monospace);
    font-size: 11px;
    flex-shrink: 0;
    margin-left: auto;
  }

  .sub-delta .add {
    color: #4ade80;
  }

  .sub-delta .del {
    color: #f87171;
  }

  .sub-step-body {
    padding: 4px 0 4px 18px;
  }

  .sub-code-panel {
    border-radius: 12px;
    background: rgba(14, 14, 14, 0.72);
    overflow: hidden;
  }

  .sub-code-scroll {
    max-height: 220px;
    overflow: auto;
    padding: 6px 8px;
    font-family: var(--font-mono, monospace);
    font-size: 11px;
    line-height: 1.45;
  }

  .sub-code-row {
    display: flex;
    gap: 10px;
  }

  .sub-code-num {
    min-width: 24px;
    text-align: right;
    color: rgba(255, 255, 255, 0.3);
    user-select: none;
  }

  .sub-code-txt {
    color: rgba(255, 255, 255, 0.85);
    white-space: pre;
  }

  :global(.light-theme) .sub-code-panel {
    background: rgba(0, 0, 0, 0.045);
  }

  :global(.light-theme) .sub-code-num {
    color: rgba(0, 0, 0, 0.35);
  }

  :global(.light-theme) .sub-code-txt {
    color: #111111;
  }

  .sub-step-pre {
    margin: 0;
    padding: 8px 10px;
    border-radius: 12px;
    background: rgba(14, 14, 14, 0.72);
    color: rgba(255, 255, 255, 0.78);
    font-family: var(--font-mono, monospace);
    font-size: 11px;
    max-height: 200px;
    overflow: auto;
    white-space: pre-wrap;
    word-break: break-word;
  }

  :global(.light-theme) .sub-step-pre {
    background: rgba(0, 0, 0, 0.05);
    color: #111111;
  }

  .sub-asst-md {
    font-size: 13px;
    line-height: 1.5;
  }

  .sub-review-bar {
    margin-top: 4px;
    padding: 8px 10px;
    border-radius: 14px;
    background: rgba(255, 255, 255, 0.045);
    display: flex;
    flex-direction: column;
    gap: 5px;
  }

  :global(.light-theme) .sub-review-bar {
    background: rgba(0, 0, 0, 0.045);
  }

  .sub-review-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
  }

  .sub-review-summary {
    display: inline-flex;
    align-items: center;
    gap: 8px;
  }

  .sub-delta.inline {
    margin-left: 0;
  }

  .sub-review-count {
    font-size: 11.5px;
    font-weight: 600;
    color: rgba(255, 255, 255, 0.8);
  }

  :global(.light-theme) .sub-review-count {
    color: #111111;
  }

  .sub-review-btn {
    margin-left: auto;
    padding: 2px 9px;
    border: none;
    border-radius: 999px;
    background: rgba(255, 255, 255, 0.12);
    color: #ffffff;
    font-family: var(--font-sans);
    font-size: 11px;
    font-weight: 600;
    cursor: pointer;
    transition: background 140ms ease;
  }

  .sub-review-btn:hover {
    background: rgba(255, 255, 255, 0.2);
  }

  :global(.light-theme) .sub-review-btn {
    background: rgba(0, 0, 0, 0.1);
    color: #111111;
  }

  .sub-review-files {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .sub-review-file {
    width: 100%;
    display: flex;
    align-items: center;
    gap: 7px;
    padding: 3px 6px;
    border: none;
    border-radius: 8px;
    background: transparent;
    cursor: pointer;
    text-align: left;
    transition: background 140ms ease;
  }

  .sub-review-file:hover {
    background: rgba(255, 255, 255, 0.06);
  }

  :global(.light-theme) .sub-review-file:hover {
    background: rgba(0, 0, 0, 0.05);
  }

  .sub-typing {
    display: inline-flex;
    gap: 4px;
    padding: 4px 2px;
  }

  .sub-typing span {
    width: 5px;
    height: 5px;
    border-radius: 999px;
    background: rgba(255, 255, 255, 0.55);
    animation: sub-pulse 1.1s ease-in-out infinite;
  }

  .sub-typing span:nth-child(2) {
    animation-delay: 150ms;
  }
  .sub-typing span:nth-child(3) {
    animation-delay: 300ms;
  }

  @keyframes sub-pulse {
    0%,
    100% {
      opacity: 0.35;
    }
    50% {
      opacity: 1;
    }
  }

  .sub-docked-input {
    position: absolute;
    left: 0;
    right: 0;
    bottom: 0;
    z-index: 12;
    padding: 8px 14px 14px;
    background: transparent;
    border: none;
    pointer-events: none;
    display: flex;
    flex-direction: column;
    align-items: stretch;
  }

  .sub-input-pill {
    pointer-events: auto;
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: 10px 12px 8px;
    border-radius: 26px;
    border: none !important;
    outline: none !important;
    background: rgba(24, 24, 24, 0.36);
    backdrop-filter: blur(14px);
    -webkit-backdrop-filter: blur(14px);
    box-shadow: 0 12px 36px rgba(0, 0, 0, 0.34);
    transition: background 240ms cubic-bezier(0.16, 1, 0.3, 1), box-shadow 240ms ease;
  }

  :global(.light-theme) .sub-input-pill {
    background: rgba(240, 240, 240, 0.54);
    box-shadow: 0 10px 28px rgba(0, 0, 0, 0.1);
  }

  .sub-textarea {
    width: 100%;
    min-height: 22px;
    max-height: 110px;
    padding: 0;
    border: none !important;
    outline: none !important;
    resize: none;
    background: transparent;
    color: #ffffff;
    font-family: var(--font-sans);
    font-size: 13px;
    line-height: 1.4;
  }

  .sub-textarea::placeholder {
    color: rgba(255, 255, 255, 0.42);
  }

  :global(.light-theme) .sub-textarea {
    color: #111111;
  }

  :global(.light-theme) .sub-textarea::placeholder {
    color: rgba(0, 0, 0, 0.44);
  }

  .sub-draft-view {
    min-height: 22px;
    max-height: 110px;
    overflow-y: auto;
    color: rgba(255, 255, 255, 0.92);
    font-family: var(--font-sans);
    font-size: 13px;
    line-height: 1.4;
    white-space: pre-wrap;
    word-break: break-word;
  }

  :global(.light-theme) .sub-draft-view {
    color: #111111;
  }

  .sub-draft-caret {
    display: inline-block;
    width: 1.5px;
    height: 13px;
    margin-left: 2px;
    vertical-align: -2px;
    background: currentColor;
    animation: sub-pulse 0.8s ease-in-out infinite;
  }

  .sub-input-bottom {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
  }

  .sub-handle-static {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    font-size: 11.5px;
    font-weight: 550;
    color: rgba(255, 255, 255, 0.55);
    pointer-events: none;
    user-select: none;
    cursor: default;
  }

  :global(.light-theme) .sub-handle-static {
    color: rgba(0, 0, 0, 0.56);
  }

  .sub-input-actions {
    display: inline-flex;
    align-items: center;
  }

  .sub-send-btn,
  .sub-stop-btn {
    width: 28px;
    height: 28px;
    border: none !important;
    outline: none !important;
    border-radius: 999px;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    transition: background 160ms ease, color 160ms ease, transform 140ms ease;
  }

  .sub-send-btn {
    background: rgba(255, 255, 255, 0.12);
    color: rgba(255, 255, 255, 0.36);
    cursor: default;
  }

  .sub-send-btn.ready {
    background: #ffffff;
    color: #000000;
    cursor: pointer;
  }

  .sub-send-btn.ready:hover {
    transform: translateY(-0.5px);
  }

  .sub-stop-btn {
    background: rgba(239, 68, 68, 0.2);
    color: #f87171;
    cursor: pointer;
  }

  .sub-stop-btn:hover {
    background: rgba(239, 68, 68, 0.3);
  }

  .sub-stop-sq {
    width: 9px;
    height: 9px;
    border-radius: 2px;
    background: currentColor;
  }

  :global(.light-theme) .sub-send-btn {
    background: rgba(0, 0, 0, 0.08);
    color: rgba(0, 0, 0, 0.36);
  }

  :global(.light-theme) .sub-send-btn.ready {
    background: #121212;
    color: #ffffff;
  }
</style>
