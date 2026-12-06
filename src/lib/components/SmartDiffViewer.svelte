<script lang="ts">
  import { slide } from 'svelte/transition';
  import { cubicOut } from 'svelte/easing';
  import FileTypeIcon from './FileTypeIcon.svelte';
  import type { DiffEntry } from '../types';

  interface Props {
    filePath: string;
    diffEntries?: DiffEntry[];
    fileContent?: string;
    linesAdded?: number;
    linesRemoved?: number;
    compact?: boolean;
    maxHeight?: string;
  }

  let {
    filePath,
    diffEntries = [],
    fileContent = '',
    linesAdded = 0,
    linesRemoved = 0,
    compact = false,
    maxHeight = 'none',
  }: Props = $props();

  interface WordToken {
    text: string;
    changed: boolean;
  }

  export interface RenderRow {
    type: 'line' | 'gap';
    kind?: 'context' | 'del' | 'add';
    oldLine?: number;
    newLine?: number;
    text?: string;
    tokens?: WordToken[];
    gapId?: string;
    gapCount?: number;
    hiddenLines?: RenderRow[];
    isExpanded?: boolean;
  }

  let expandedGaps = $state<Record<string, boolean>>({});

  $effect(() => {
    void filePath;
    expandedGaps = {};
  });

  function toggleGap(gapId: string) {
    expandedGaps[gapId] = !expandedGaps[gapId];
  }

  function tokenize(str: string): string[] {
    return str.match(/\w+|\s+|[^\w\s]/g) || [str];
  }

  function computeWordDiff(oldStr: string, newStr: string): { oldParts: WordToken[]; newParts: WordToken[] } {
    if (oldStr === newStr) {
      return {
        oldParts: [{ text: oldStr, changed: false }],
        newParts: [{ text: newStr, changed: false }],
      };
    }

    const oldTokens = tokenize(oldStr);
    const newTokens = tokenize(newStr);
    const m = oldTokens.length;
    const n = newTokens.length;

    if (m * n > 40000) {
      return {
        oldParts: [{ text: oldStr, changed: true }],
        newParts: [{ text: newStr, changed: true }],
      };
    }

    const dp: number[][] = Array.from({ length: m + 1 }, () => new Array(n + 1).fill(0));
    for (let i = 0; i < m; i++) {
      for (let j = 0; j < n; j++) {
        dp[i + 1][j + 1] =
          oldTokens[i] === newTokens[j]
            ? dp[i][j] + 1
            : Math.max(dp[i + 1][j], dp[i][j + 1]);
      }
    }

    let i = m;
    let j = n;
    const oldParts: WordToken[] = [];
    const newParts: WordToken[] = [];

    while (i > 0 || j > 0) {
      if (i > 0 && j > 0 && oldTokens[i - 1] === newTokens[j - 1]) {
        oldParts.push({ text: oldTokens[i - 1], changed: false });
        newParts.push({ text: newTokens[j - 1], changed: false });
        i--;
        j--;
      } else if (j > 0 && (i === 0 || dp[i][j - 1] >= dp[i - 1][j])) {
        newParts.push({ text: newTokens[j - 1], changed: true });
        j--;
      } else if (i > 0) {
        oldParts.push({ text: oldTokens[i - 1], changed: true });
        i--;
      }
    }

    oldParts.reverse();
    newParts.reverse();
    return { oldParts, newParts };
  }

  const pathParts = $derived.by(() => {
    const clean = (filePath || '').replace(/\\/g, '/');
    const segs = clean.split('/').filter(Boolean);
    const fileName = segs.pop() || clean || 'file';
    return { dirs: segs, fileName };
  });

  const smartRows = $derived.by<RenderRow[]>(() => {
    if (!diffEntries || diffEntries.length === 0) {
      if (fileContent) {
        return fileContent.split('\n').map((l, idx) => ({
          type: 'line',
          kind: 'context',
          oldLine: idx + 1,
          newLine: idx + 1,
          text: l,
          tokens: [{ text: l, changed: false }],
        }));
      }
      return [];
    }

    const preRows: Array<{
      kind: 'context' | 'del' | 'add';
      oldLine?: number;
      newLine?: number;
      text: string;
      tokens?: WordToken[];
    }> = [];

    let idx = 0;
    while (idx < diffEntries.length) {
      const entry = diffEntries[idx];

      if (entry.kind === 'del' || entry.kind === 'add') {
        const dels: DiffEntry[] = [];
        const adds: DiffEntry[] = [];

        while (idx < diffEntries.length && (diffEntries[idx].kind === 'del' || diffEntries[idx].kind === 'add')) {
          if (diffEntries[idx].kind === 'del') dels.push(diffEntries[idx]);
          else adds.push(diffEntries[idx]);
          idx++;
        }

        const pairs = Math.min(dels.length, adds.length);
        const delTokens: WordToken[][] = [];
        const addTokens: WordToken[][] = [];

        for (let p = 0; p < pairs; p++) {
          const wd = computeWordDiff(dels[p].text, adds[p].text);
          delTokens.push(wd.oldParts);
          addTokens.push(wd.newParts);
        }

        for (let d = 0; d < dels.length; d++) {
          preRows.push({
            kind: 'del',
            oldLine: dels[d].old_line ?? undefined,
            text: dels[d].text,
            tokens: d < pairs ? delTokens[d] : [{ text: dels[d].text, changed: false }],
          });
        }
        for (let a = 0; a < adds.length; a++) {
          preRows.push({
            kind: 'add',
            newLine: adds[a].new_line ?? undefined,
            text: adds[a].text,
            tokens: a < pairs ? addTokens[a] : [{ text: adds[a].text, changed: false }],
          });
        }
      } else {
        preRows.push({
          kind: 'context',
          oldLine: entry.old_line ?? undefined,
          newLine: entry.new_line ?? undefined,
          text: entry.text,
          tokens: [{ text: entry.text, changed: false }],
        });
        idx++;
      }
    }

    if (preRows.length <= 20) {
      return preRows.map(r => ({ type: 'line', ...r }));
    }

    const visible = new Set<number>();
    for (let i = 0; i < Math.min(3, preRows.length); i++) visible.add(i);
    for (let i = Math.max(0, preRows.length - 3); i < preRows.length; i++) visible.add(i);

    preRows.forEach((r, i) => {
      if (r.kind === 'del' || r.kind === 'add') {
        for (let off = -3; off <= 3; off++) {
          const t = i + off;
          if (t >= 0 && t < preRows.length) visible.add(t);
        }
      }
    });

    const result: RenderRow[] = [];
    let gapBuf: RenderRow[] = [];
    let gapCount = 0;

    const flushGap = () => {
      if (gapBuf.length === 0) return;
      if (gapBuf.length <= 2) {
        result.push(...gapBuf);
      } else {
        const gapId = `gap-${gapCount++}`;
        result.push({
          type: 'gap',
          gapId,
          gapCount: gapBuf.length,
          hiddenLines: [...gapBuf],
          isExpanded: !!expandedGaps[gapId],
        });
      }
      gapBuf = [];
    };

    for (let i = 0; i < preRows.length; i++) {
      if (visible.has(i)) {
        flushGap();
        result.push({ type: 'line', ...preRows[i] });
      } else {
        gapBuf.push({ type: 'line', ...preRows[i] });
      }
    }
    flushGap();

    return result;
  });
</script>

<div class="sd-shell" class:compact style="max-height: {maxHeight};">
  <header class="sd-header">
    <div class="sd-crumbs">
      <span class="sd-icon"><FileTypeIcon fileName={pathParts.fileName} class="w-3.5 h-3.5" /></span>
      {#each pathParts.dirs as dir}
        <span class="sd-dir">{dir}</span>
        <span class="sd-sep">/</span>
      {/each}
      <span class="sd-file">{pathParts.fileName}</span>
    </div>

    {#if linesAdded > 0 || linesRemoved > 0}
      <div class="sd-stats">
        {#if linesAdded > 0}<span class="sd-add">+{linesAdded}</span>{/if}
        {#if linesRemoved > 0}<span class="sd-rem">-{linesRemoved}</span>{/if}
      </div>
    {/if}
  </header>

  <div class="sd-viewport">
    <div class="sd-table">
      {#each smartRows as row}
        {#if row.type === 'gap'}
          <div class="sd-gap-row">
            <button
              type="button"
              class="sd-gap-btn"
              onclick={() => row.gapId && toggleGap(row.gapId)}
            >
              <svg class="sd-gap-svg" class:open={row.isExpanded} width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
                <polyline points="7 15 12 20 17 15" />
                <polyline points="7 9 12 4 17 9" />
              </svg>
              <span>{row.isExpanded ? 'Collapse' : `${row.gapCount} unchanged lines`}</span>
            </button>
          </div>

          {#if row.isExpanded && row.hiddenLines}
            <div transition:slide={{ duration: 200, easing: cubicOut }}>
              {#each row.hiddenLines as sub}
                <div class="sd-line context">
                  <span class="sd-gutter"></span>
                  <span class="sd-num">{sub.newLine ?? sub.oldLine ?? ''}</span>
                  <span class="sd-code">{sub.text || ' '}</span>
                </div>
              {/each}
            </div>
          {/if}
        {:else}
          <div class="sd-line {row.kind}">
            <span class="sd-gutter"></span>
            <span class="sd-num">{row.kind === 'del' ? (row.oldLine ?? '') : (row.newLine ?? row.oldLine ?? '')}</span>
            <span class="sd-code">
              {#if row.tokens && row.tokens.length > 0}
                {#each row.tokens as tok}
                  {#if tok.changed}
                    <span class={row.kind === 'del' ? 'sd-word-del' : 'sd-word-add'}>{tok.text}</span>
                  {:else}
                    <span>{tok.text}</span>
                  {/if}
                {/each}
              {:else}
                {row.text || ' '}
              {/if}
            </span>
          </div>
        {/if}
      {/each}
    </div>
  </div>
</div>

<style>
  .sd-shell {
    display: flex;
    flex-direction: column;
    width: 100%;
    background: #111111;
    border-radius: 18px;
    border: none;
    overflow: hidden;
    user-select: text;
    box-shadow: 0 10px 30px rgba(0, 0, 0, 0.32);
  }

  .sd-shell.compact {
    border-radius: 16px;
    box-shadow: none;
  }

  :global(.light-theme) .sd-shell {
    background: #f4f4f5;
  }

  .sd-header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    padding: 9px 14px;
    background: #161616;
    flex-shrink: 0;
  }

  :global(.light-theme) .sd-header {
    background: #eaeaea;
  }

  .sd-crumbs {
    display: flex;
    align-items: center;
    gap: 5px;
    min-width: 0;
    font-family: var(--font-mono, monospace);
    font-size: 11.5px;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .sd-icon {
    display: inline-flex;
    align-items: center;
    flex-shrink: 0;
    margin-right: 2px;
  }

  .sd-dir { color: rgba(255, 255, 255, 0.42); }
  .sd-sep { color: rgba(255, 255, 255, 0.22); }
  .sd-file { color: #ffffff; font-weight: 600; }

  :global(.light-theme) .sd-dir { color: rgba(0, 0, 0, 0.48); }
  :global(.light-theme) .sd-file { color: #111111; }

  .sd-stats {
    display: inline-flex;
    align-items: center;
    gap: 7px;
    font-family: var(--font-mono, monospace);
    font-size: 11px;
    font-weight: 700;
    flex-shrink: 0;
  }

  .sd-add { color: #4ade80; }
  .sd-rem { color: #f87171; }

  .sd-viewport {
    flex: 1;
    width: 100%;
    overflow: auto;
    font-family: var(--font-mono, 'JetBrains Mono', monospace);
    font-size: 12px;
    line-height: 1.62;
    scrollbar-width: thin;
    scrollbar-color: rgba(255, 255, 255, 0.14) transparent;
  }

  .sd-viewport::-webkit-scrollbar { width: 6px; height: 6px; }
  .sd-viewport::-webkit-scrollbar-track { background: transparent; }
  .sd-viewport::-webkit-scrollbar-thumb {
    background: rgba(255, 255, 255, 0.12);
    border-radius: 999px;
  }
  .sd-viewport::-webkit-scrollbar-thumb:hover { background: rgba(255, 255, 255, 0.24); }
  .sd-viewport::-webkit-scrollbar-corner { background: transparent; }

  .sd-table {
    display: flex;
    flex-direction: column;
    min-width: 100%;
    width: max-content;
    padding: 4px 0;
  }

  .sd-line {
    display: flex;
    align-items: stretch;
    min-height: 21px;
    padding-right: 16px;
    transition: background 120ms ease;
  }

  .sd-gutter {
    width: 3px;
    flex-shrink: 0;
    background: transparent;
  }

  .sd-line.context {
    background: transparent;
    color: rgba(255, 255, 255, 0.78);
  }
  .sd-line.context:hover { background: rgba(255, 255, 255, 0.025); }

  .sd-line.del {
    background: rgba(239, 68, 68, 0.11);
    color: #f3d4d4;
  }
  .sd-line.del .sd-gutter { background: #ef4444; }

  .sd-line.add {
    background: rgba(34, 197, 94, 0.11);
    color: #d6f5e1;
  }
  .sd-line.add .sd-gutter { background: #22c55e; }

  :global(.light-theme) .sd-line.context { color: #262626; }
  :global(.light-theme) .sd-line.del { background: rgba(239, 68, 68, 0.12); color: #7f1d1d; }
  :global(.light-theme) .sd-line.add { background: rgba(34, 197, 94, 0.13); color: #14532d; }

  .sd-num {
    width: 44px;
    min-width: 44px;
    text-align: right;
    padding-right: 14px;
    user-select: none;
    font-size: 11px;
    color: rgba(255, 255, 255, 0.28);
    font-variant-numeric: tabular-nums;
  }

  .sd-line.del .sd-num { color: rgba(248, 113, 113, 0.72); }
  .sd-line.add .sd-num { color: rgba(74, 222, 128, 0.72); }

  .sd-code {
    flex: 1;
    white-space: pre;
    font-family: inherit;
  }

  .sd-word-del {
    background: rgba(239, 68, 68, 0.48);
    color: #ffffff;
    border-radius: 3px;
    box-shadow: 0 0 0 1px rgba(248, 113, 113, 0.25);
  }

  .sd-word-add {
    background: rgba(34, 197, 94, 0.44);
    color: #ffffff;
    border-radius: 3px;
    box-shadow: 0 0 0 1px rgba(74, 222, 128, 0.28);
  }

  :global(.light-theme) .sd-word-del { background: rgba(239, 68, 68, 0.28); color: #450a0a; }
  :global(.light-theme) .sd-word-add { background: rgba(34, 197, 94, 0.28); color: #052e16; }

  .sd-gap-row {
    display: flex;
    justify-content: center;
    padding: 5px 0;
  }

  .sd-gap-btn {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 3px 12px;
    border: none;
    border-radius: 999px;
    background: #191919;
    color: rgba(255, 255, 255, 0.54);
    font-family: var(--font-sans);
    font-size: 11px;
    font-weight: 600;
    cursor: pointer;
    transition: background 180ms cubic-bezier(0.16, 1, 0.3, 1), color 180ms ease, transform 180ms ease;
  }

  .sd-gap-btn:hover {
    background: #242424;
    color: #ffffff;
    transform: scale(1.02);
  }

  .sd-gap-svg {
    transition: transform 240ms cubic-bezier(0.16, 1, 0.3, 1);
  }

  .sd-gap-btn:hover .sd-gap-svg {
    transform: scaleY(1.18);
  }
</style>
