<script lang="ts">

  import { onDestroy } from 'svelte';
  import { renderMarkdown, renderMarkdownStreaming } from '../markdown';
  import 'katex/dist/katex.min.css';
  import { activeProjectRoot } from '../stores/canvas';
  import { showFileTooltip, hideFileTooltip, formatFullFilePath } from '../stores/fileTooltip';

  type HljsModule = typeof import('highlight.js/lib/common').default;
  let hljsPromise: Promise<HljsModule> | null = null;
  function loadHljs(): Promise<HljsModule> {
    if (!hljsPromise) {
      hljsPromise = import('highlight.js/lib/common').then(m => m.default);
    }
    return hljsPromise;
  }

  let {
    source,
    streaming = false,
    enableFileChips = false,
    knownFiles = [],
    onOpenFile,
  }: {
    source: string;
    streaming?: boolean;
    enableFileChips?: boolean;
    knownFiles?: string[];
    onOpenFile?: (path: string, line?: number) => void;
  } = $props();

  let container = $state<HTMLDivElement>();
  let lastSource = '';
  let lastKnownKey = '';
  let wasStreaming = false;

  function resolveKnownFile(raw: string, files: string[]): { path: string; line?: number } | null {
    if (!raw || raw.length > 220 || /\s/.test(raw) || raw.includes('://')) return null;
    let candidate = raw;
    let line: number | undefined;
    const hashMatch = candidate.match(/^(.*?)#L(\d+)(?:-L?\d+)?$/i);
    if (hashMatch) {
      candidate = hashMatch[1];
      line = parseInt(hashMatch[2], 10);
    } else {
      const colonMatch = candidate.match(/^(.*?):(\d+)(?::\d+)?$/);
      if (colonMatch) {
        candidate = colonMatch[1];
        line = parseInt(colonMatch[2], 10);
      }
    }
    const norm = candidate.replace(/\\/g, '/').replace(/^\.\//, '');
    if (!norm || !norm.includes('.')) return null;
    if (files.includes(norm)) return { path: norm, line };
    const lower = norm.toLowerCase();
    const exactCI = files.find(f => f.toLowerCase() === lower);
    if (exactCI) return { path: exactCI, line };
    if (!norm.includes('/')) {
      const matches = files.filter(f => (f.split('/').pop() || f).toLowerCase() === lower);
      if (matches.length === 1) return { path: matches[0], line };
    }
    const suffixMatches = files.filter(f => f.toLowerCase().endsWith('/' + lower));
    if (suffixMatches.length === 1) return { path: suffixMatches[0], line };
    return null;
  }

  function getMiniFileIconSvg(filePath: string): string {
    const ext = (filePath.split('.').pop() || '').toLowerCase();
    if (ext === 'svelte') {
      return '<svg class="md-chip-svg" width="12" height="12" viewBox="0 0 24 24" fill="none"><path d="M19.5 6.4c-1.4-2-4.2-2.6-6.3-1.3L7.5 8.7c-1.4.9-2.2 2.5-1.9 4.2.2.8.6 1.6 1.2 2.2-.4.7-.5 1.5-.3 2.3.4 1.7 1.8 3 3.5 3.3 1 .2 2 0 2.9-.5l5.7-3.6c1.4-.9 2.2-2.5 1.9-4.2-.2-.8-.6-1.6-1.2-2.2.4-.7.5-1.5.3-2.3l-.1-.5Z" fill="#FF3E00"/><path d="M10.7 17.6c-1.2.8-2.8.4-3.6-.8-.3-.5-.4-1.1-.3-1.7l.2-.7.6.4c.7.5 1.5.9 2.3 1.1l.2.1v.2c0 .6.2 1.1.6 1.4Zm4.9-8.8c1.2-.8 2.8-.4 3.6.8.3.5.4 1.1.3 1.7l-.2.7-.6-.4c-.7-.5-1.5-.9-2.3-1.1l-.2-.1v-.2c0-.6-.2-1.1-.6-1.4Z" fill="#fff"/></svg>';
    }
    if (ext === 'ts' || ext === 'tsx' || ext === 'mts') {
      return '<svg class="md-chip-svg" width="12" height="12" viewBox="0 0 24 24"><rect x="2" y="2" width="20" height="20" rx="4" fill="#3178C6"/><text x="12" y="16" text-anchor="middle" font-size="10.5" font-weight="800" fill="#fff" font-family="sans-serif">TS</text></svg>';
    }
    if (ext === 'rs') {
      return '<svg class="md-chip-svg" width="12" height="12" viewBox="0 0 24 24"><rect x="2" y="2" width="20" height="20" rx="4" fill="#F74C00" fill-opacity="0.24" stroke="#F74C00" stroke-width="1.8"/><text x="12" y="15.5" text-anchor="middle" font-size="10" font-weight="800" fill="#F74C00" font-family="sans-serif">Rs</text></svg>';
    }
    if (ext === 'js' || ext === 'mjs' || ext === 'cjs' || ext === 'jsx') {
      return '<svg class="md-chip-svg" width="12" height="12" viewBox="0 0 24 24"><rect x="2" y="2" width="20" height="20" rx="4" fill="#F7DF1E"/><text x="12" y="16" text-anchor="middle" font-size="10.5" font-weight="800" fill="#111" font-family="sans-serif">JS</text></svg>';
    }
    if (ext === 'py') {
      return '<svg class="md-chip-svg" width="12" height="12" viewBox="0 0 24 24"><rect x="2" y="2" width="20" height="20" rx="4" fill="#38BDF8" fill-opacity="0.24" stroke="#38BDF8" stroke-width="1.8"/><text x="12" y="15.5" text-anchor="middle" font-size="10" font-weight="800" fill="#38BDF8" font-family="sans-serif">Py</text></svg>';
    }
    if (ext === 'html' || ext === 'htm' || ext === 'svg') {
      return '<svg class="md-chip-svg" width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="#F97316" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"><polyline points="8 7 3 12 8 17"/><polyline points="16 7 21 12 16 17"/><line x1="14" y1="5" x2="10" y2="19"/></svg>';
    }
    if (ext === 'css' || ext === 'scss') {
      return '<svg class="md-chip-svg" width="12" height="12" viewBox="0 0 24 24"><rect x="2" y="2" width="20" height="20" rx="4" fill="#2563EB"/><text x="12" y="16" text-anchor="middle" font-size="11" font-weight="800" fill="#fff" font-family="sans-serif">#</text></svg>';
    }
    if (ext === 'json' || ext === 'toml' || ext === 'yaml' || ext === 'yml') {
      return '<svg class="md-chip-svg" width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="#FBBF24" stroke-width="2.1"><path d="M8 4c-2 0-2 2-2 4v2c0 1-1 2-2 2 1 0 2 1 2 2v2c0 2 0 4 2 4M16 4c2 0 2 2 2 4v2c0 1 1 2 2 2-1 0-2 1-2 2v2c0 2 0 4-2 4"/></svg>';
    }
    return '<svg class="md-chip-svg" width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="#94A3B8" stroke-width="2"><path d="M14 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8z"/><path d="M14 2v6h6"/></svg>';
  }

  const COPY_ICON =
    '<svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><rect x="9" y="9" width="13" height="13" rx="2"/><path d="M5 15H4a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h9a2 2 0 0 1 2 2v1"/></svg>';
  const CHECK_ICON =
    '<svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"><path d="M20 6 9 17l-5-5"/></svg>';
  const CHEVRON_ICON =
    '<svg class="md-code-chevron-svg" width="11" height="11" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round"><path d="m6 9 6 6 6-6"/></svg>';

  function tokenizeWords(text: string): { text: string; isWord: boolean }[] {
    const rawParts = text.split(/(\s+)/);
    const tokens: { text: string; isWord: boolean }[] = [];

    for (let i = 0; i < rawParts.length; i++) {
      const p = rawParts[i];
      if (!p) continue;
      if (/^\s+$/.test(p)) {
        tokens.push({ text: p, isWord: false });
      } else {
        if (p.length < 2 && i + 2 < rawParts.length && !/^\s+$/.test(rawParts[i + 2])) {
          const space = rawParts[i + 1];
          const nextWord = rawParts[i + 2];
          tokens.push({ text: p + space + nextWord, isWord: true });
          i += 2;
        } else {
          tokens.push({ text: p, isWord: true });
        }
      }
    }
    return tokens;
  }

  function createWordNodes(text: string, visiblePrefixChars = 0): DocumentFragment {
    const frag = document.createDocumentFragment();
    const tokens = tokenizeWords(text);
    let batchIndex = 0;
    let charCursor = 0;

    for (const tok of tokens) {
      const endCursor = charCursor + tok.text.length;
      const isAlreadyVisible = visiblePrefixChars > 0 && endCursor <= visiblePrefixChars;
      charCursor = endCursor;

      if (!tok.isWord) {
        frag.appendChild(document.createTextNode(tok.text));
      } else if (isAlreadyVisible) {
        const span = document.createElement('span');
        span.className = 'stream-word';
        span.textContent = tok.text;
        frag.appendChild(span);
      } else {
        const span = document.createElement('span');
        span.className = 'stream-word stream-word-new';
        const delay = Math.min(batchIndex * 22, 180);
        if (delay > 0) {
          span.style.setProperty('--w-delay', `${delay}ms`);
        }
        span.textContent = tok.text;
        frag.appendChild(span);
        batchIndex++;
      }
    }
    return frag;
  }

  function wrapTextInWords(node: Node, visiblePrefixChars = 0): number {
    if (node.nodeType === Node.TEXT_NODE) {
      const text = node.textContent || '';
      if (text) {
        const frag = createWordNodes(text, visiblePrefixChars);
        node.parentNode?.replaceChild(frag, node);
      }
      return Math.max(0, visiblePrefixChars - text.length);
    }
    if (node.nodeType === Node.ELEMENT_NODE) {
      const el = node as HTMLElement;
      const tag = el.tagName.toLowerCase();
      if (
        tag === 'pre' ||
        tag === 'code' ||
        el.classList.contains('md-code') ||
        el.classList.contains('md-math-inline') ||
        el.classList.contains('md-math-block') ||
        el.classList.contains('katex')
      ) {
        return Math.max(0, visiblePrefixChars - (el.textContent?.length || 0));
      }
      let rem = visiblePrefixChars;
      for (const child of Array.from(el.childNodes)) {
        rem = wrapTextInWords(child, rem);
      }
      return rem;
    }
    return visiblePrefixChars;
  }

  type TgtSeg =
    | { kind: 'text'; nodes: Node[]; text: string }
    | { kind: 'el'; el: HTMLElement };

  type SrcSeg =
    | { kind: 'text'; text: string }
    | { kind: 'el'; el: HTMLElement };

  function isStreamWordNode(node: Node): boolean {
    if (node.nodeType === Node.TEXT_NODE) return true;
    if (node.nodeType === Node.ELEMENT_NODE) {
      const el = node as HTMLElement;
      return (
        el.classList.contains('stream-word') ||
        el.classList.contains('stream-char-tail')
      );
    }
    return false;
  }

  function collectTgtSegs(parent: HTMLElement): TgtSeg[] {
    const segs: TgtSeg[] = [];
    let curNodes: Node[] = [];
    let curText = '';

    const flushText = () => {
      if (curNodes.length > 0) {
        segs.push({ kind: 'text', nodes: curNodes, text: curText });
        curNodes = [];
        curText = '';
      }
    };

    for (const child of Array.from(parent.childNodes)) {
      if (isStreamWordNode(child)) {
        curNodes.push(child);
        curText += child.textContent || '';
      } else if (child.nodeType === Node.ELEMENT_NODE) {
        flushText();
        segs.push({ kind: 'el', el: child as HTMLElement });
      }
    }
    flushText();
    return segs;
  }

  function collectSrcSegs(parent: HTMLElement): SrcSeg[] {
    const segs: SrcSeg[] = [];
    let curText = '';

    const flushText = () => {
      if (curText.length > 0) {
        segs.push({ kind: 'text', text: curText });
        curText = '';
      }
    };

    for (const child of Array.from(parent.childNodes)) {
      if (child.nodeType === Node.TEXT_NODE) {
        curText += child.textContent || '';
      } else if (child.nodeType === Node.ELEMENT_NODE) {
        flushText();
        segs.push({ kind: 'el', el: child as HTMLElement });
      }
    }
    flushText();
    return segs;
  }

  function firstNodeOfSeg(seg: TgtSeg): Node {
    return seg.kind === 'text' ? seg.nodes[0] : seg.el;
  }

  function sameInlineEl(a: HTMLElement, b: HTMLElement): boolean {
    if (a.tagName !== b.tagName) return false;
    if (a.classList.contains('md-math-inline') || b.classList.contains('md-math-inline')) {
      return a.classList.contains('md-math-inline') && b.classList.contains('md-math-inline');
    }
    if (a.tagName === 'A') {
      return (a.getAttribute('href') || '') === (b.getAttribute('href') || '');
    }
    if (a.tagName === 'INPUT') {
      return (a as HTMLInputElement).checked === (b as HTMLInputElement).checked;
    }
    return true;
  }

  function appendDeltaSmooth(
    parent: HTMLElement,
    existingNodes: Node[],
    delta: string,
    anchor: Node | null,
  ) {
    if (!delta) return;
    const lastNode = existingNodes[existingNodes.length - 1];
    const lastIsWordSpan =
      lastNode &&
      lastNode.nodeType === Node.ELEMENT_NODE &&
      (lastNode as HTMLElement).classList.contains('stream-word');

    if (lastIsWordSpan && /^[^\s]+/.test(delta)) {
      const headMatch = delta.match(/^[^\s]+/);
      const head = headMatch ? headMatch[0] : '';
      const rest = delta.slice(head.length);

      if (head) {
        const tailSpan = document.createElement('span');
        tailSpan.className = 'stream-char-tail';
        tailSpan.textContent = head;
        (lastNode as HTMLElement).appendChild(tailSpan);
      }
      if (rest) {
        parent.insertBefore(createWordNodes(rest), anchor);
      }
    } else {
      parent.insertBefore(createWordNodes(delta), anchor);
    }
  }

  function syncInlineChildren(tgtParent: HTMLElement, srcParent: HTMLElement) {
    const tgtSegs = collectTgtSegs(tgtParent);
    const srcSegs = collectSrcSegs(srcParent);

    for (let i = 0; i < srcSegs.length; i++) {
      const srcSeg = srcSegs[i];
      const tgtSeg = tgtSegs[i];

      if (!tgtSeg) {
        if (srcSeg.kind === 'text') {
          tgtParent.appendChild(createWordNodes(srcSeg.text));
        } else {
          const clone = srcSeg.el.cloneNode(true) as HTMLElement;
          if (
            clone.tagName !== 'CODE' &&
            clone.tagName !== 'PRE' &&
            !clone.classList.contains('md-math-inline') &&
            !clone.classList.contains('md-math-block')
          ) {
            wrapTextInWords(clone);
          }
          tgtParent.appendChild(clone);
        }
        continue;
      }

      if (tgtSeg.kind === 'text' && srcSeg.kind === 'text') {
        if (tgtSeg.text === srcSeg.text) continue;
        const nextAnchor = i + 1 < tgtSegs.length ? firstNodeOfSeg(tgtSegs[i + 1]) : null;
        if (srcSeg.text.startsWith(tgtSeg.text)) {
          const delta = srcSeg.text.slice(tgtSeg.text.length);
          appendDeltaSmooth(tgtParent, tgtSeg.nodes, delta, nextAnchor);
        } else {
          for (const n of tgtSeg.nodes) tgtParent.removeChild(n);
          const visibleLen = commonPrefixLen(tgtSeg.text, srcSeg.text);
          tgtParent.insertBefore(createWordNodes(srcSeg.text, visibleLen), nextAnchor);
        }
        continue;
      }

      if (tgtSeg.kind === 'el' && srcSeg.kind === 'el' && sameInlineEl(tgtSeg.el, srcSeg.el)) {
        if (tgtSeg.el.classList.contains('md-math-inline')) {
          if (tgtSeg.el.innerHTML !== srcSeg.el.innerHTML) {
            tgtSeg.el.innerHTML = srcSeg.el.innerHTML;
          }
        } else if (tgtSeg.el.tagName === 'CODE') {
          if (tgtSeg.el.textContent !== srcSeg.el.textContent) {
            tgtSeg.el.textContent = srcSeg.el.textContent;
          }
        } else if (tgtSeg.el.tagName === 'BR' || tgtSeg.el.tagName === 'INPUT' || tgtSeg.el.tagName === 'IMG') {

        } else if (tgtSeg.el.tagName === 'UL' || tgtSeg.el.tagName === 'OL') {
          syncList(tgtSeg.el, srcSeg.el);
        } else if (tgtSeg.el.tagName === 'TABLE') {
          syncTable(tgtSeg.el, srcSeg.el);
        } else {
          syncInlineChildren(tgtSeg.el, srcSeg.el);
        }
        continue;
      }

      const prevText = tgtSeg.kind === 'text' ? tgtSeg.text : (tgtSeg.el.textContent || '');
      const anchor = firstNodeOfSeg(tgtSeg);
      if (srcSeg.kind === 'text') {
        const visibleLen = commonPrefixLen(prevText, srcSeg.text);
        tgtParent.insertBefore(createWordNodes(srcSeg.text, visibleLen), anchor);
      } else {
        const clone = srcSeg.el.cloneNode(true) as HTMLElement;
        if (
          clone.tagName !== 'CODE' &&
          clone.tagName !== 'PRE' &&
          !clone.classList.contains('md-math-inline') &&
          !clone.classList.contains('md-math-block')
        ) {
          const visibleLen = commonPrefixLen(prevText, clone.textContent || '');
          wrapTextInWords(clone, visibleLen);
        }
        tgtParent.insertBefore(clone, anchor);
      }
      if (tgtSeg.kind === 'text') {
        for (const n of tgtSeg.nodes) tgtParent.removeChild(n);
      } else {
        tgtParent.removeChild(tgtSeg.el);
      }
    }

    for (let i = srcSegs.length; i < tgtSegs.length; i++) {
      const ob = tgtSegs[i];
      if (ob.kind === 'text') {
        for (const n of ob.nodes) tgtParent.removeChild(n);
      } else {
        tgtParent.removeChild(ob.el);
      }
    }
  }

  function commonPrefixLen(a: string, b: string): number {
    const limit = Math.min(a.length, b.length);
    let k = 0;
    while (k < limit && a.charCodeAt(k) === b.charCodeAt(k)) k++;
    return k;
  }

  function syncList(tgt: HTMLElement, src: HTMLElement) {
    const tgtItems = Array.from(tgt.children) as HTMLElement[];
    const srcItems = Array.from(src.children) as HTMLElement[];

    for (let j = 0; j < srcItems.length; j++) {
      const srcLi = srcItems[j];
      const tgtLi = tgtItems[j];

      if (!tgtLi) {
        const clone = srcLi.cloneNode(true) as HTMLElement;
        wrapTextInWords(clone);
        tgt.appendChild(clone);
        continue;
      }

      syncInlineChildren(tgtLi, srcLi);
    }

    while (tgt.children.length > srcItems.length) {
      tgt.removeChild(tgt.lastChild!);
    }
  }

  function syncTableRow(tgtRow: HTMLElement, srcRow: HTMLElement) {
    const tgtCells = Array.from(tgtRow.children) as HTMLElement[];
    const srcCells = Array.from(srcRow.children) as HTMLElement[];

    for (let c = 0; c < srcCells.length; c++) {
      const srcCell = srcCells[c];
      const tgtCell = tgtCells[c];

      if (!tgtCell) {
        const clone = srcCell.cloneNode(true) as HTMLElement;
        wrapTextInWords(clone);
        tgtRow.appendChild(clone);
        continue;
      }

      if (tgtCell.tagName !== srcCell.tagName) {
        const clone = srcCell.cloneNode(true) as HTMLElement;
        wrapTextInWords(clone);
        tgtRow.replaceChild(clone, tgtCell);
        continue;
      }

      syncInlineChildren(tgtCell, srcCell);
    }

    while (tgtRow.children.length > srcCells.length) {
      tgtRow.removeChild(tgtRow.lastChild!);
    }
  }

  function syncTable(tgtTable: HTMLElement, srcTable: HTMLElement) {
    const tgtSecs = Array.from(tgtTable.children) as HTMLElement[];
    const srcSecs = Array.from(srcTable.children) as HTMLElement[];

    for (let s = 0; s < srcSecs.length; s++) {
      const srcSec = srcSecs[s];
      const tgtSec = tgtSecs[s];

      if (!tgtSec) {
        const clone = srcSec.cloneNode(true) as HTMLElement;
        wrapTextInWords(clone);
        tgtTable.appendChild(clone);
        continue;
      }

      if (tgtSec.tagName !== srcSec.tagName) {
        const clone = srcSec.cloneNode(true) as HTMLElement;
        wrapTextInWords(clone);
        tgtTable.replaceChild(clone, tgtSec);
        continue;
      }

      const tgtRows = Array.from(tgtSec.children) as HTMLElement[];
      const srcRows = Array.from(srcSec.children) as HTMLElement[];

      for (let r = 0; r < srcRows.length; r++) {
        const srcRow = srcRows[r];
        const tgtRow = tgtRows[r];

        if (!tgtRow) {
          const clone = srcRow.cloneNode(true) as HTMLElement;
          wrapTextInWords(clone);
          tgtSec.appendChild(clone);
          continue;
        }

        syncTableRow(tgtRow, srcRow);
      }

      while (tgtSec.children.length > srcRows.length) {
        tgtSec.removeChild(tgtSec.lastChild!);
      }
    }

    while (tgtTable.children.length > srcSecs.length) {
      tgtTable.removeChild(tgtTable.lastChild!);
    }
  }

  function syncStreamingDom(root: HTMLElement, rawHtml: string) {
    const temp = document.createElement('div');
    temp.innerHTML = rawHtml;

    const targetBlocks = Array.from(root.children) as HTMLElement[];
    const sourceBlocks = Array.from(temp.children) as HTMLElement[];

    for (let i = 0; i < sourceBlocks.length; i++) {
      const src = sourceBlocks[i];
      const tgt = targetBlocks[i];

      if (!tgt) {
        const isCode = src.tagName.toLowerCase() === 'pre' || !!src.querySelector('pre');
        const isMathBlock = src.classList.contains('md-math-block');
        if (isCode || isMathBlock) {
          root.appendChild(src);
        } else {
          const clone = src.cloneNode(true) as HTMLElement;
          wrapTextInWords(clone);
          root.appendChild(clone);
        }
        continue;
      }

      const isSrcMathBlock = src.classList.contains('md-math-block');
      const isTgtMathBlock = tgt.classList.contains('md-math-block');
      if (isSrcMathBlock && isTgtMathBlock) {
        if (tgt.innerHTML !== src.innerHTML) {
          tgt.innerHTML = src.innerHTML;
        }
        continue;
      }

      const isSrcCode = src.tagName.toLowerCase() === 'pre' || !!src.querySelector('pre');
      const isTgtCode = tgt.tagName.toLowerCase() === 'pre' || tgt.classList.contains('md-code');

      if (isSrcCode && isTgtCode) {
        const tgtCode = tgt.querySelector('pre > code') || tgt.querySelector('code');
        const srcCode = src.querySelector('code') || src;
        if (tgtCode && srcCode && tgtCode.textContent !== srcCode.textContent) {
          tgtCode.textContent = srcCode.textContent;
        }
        continue;
      }

      const actualTgt = tgt.classList.contains('md-table-wrap')
        ? ((tgt.querySelector('table') as HTMLElement) || tgt)
        : tgt;

      if (src.tagName === 'TABLE' && actualTgt.tagName === 'TABLE') {
        syncTable(actualTgt, src);
        continue;
      }

      const isList = src.tagName === 'OL' || src.tagName === 'UL';
      if (isList && actualTgt.tagName === src.tagName) {
        syncList(actualTgt, src);
        continue;
      }

      if (actualTgt.tagName === src.tagName) {
        syncInlineChildren(actualTgt, src);
      } else {
        const isCode = src.tagName.toLowerCase() === 'pre' || !!src.querySelector('pre');
        if (isCode) {
          root.replaceChild(src, tgt);
        } else {
          const clone = src.cloneNode(true) as HTMLElement;
          const visibleLen = commonPrefixLen(actualTgt.textContent || '', clone.textContent || '');
          wrapTextInWords(clone, visibleLen);
          root.replaceChild(clone, tgt);
        }
      }
    }

    while (root.children.length > sourceBlocks.length) {
      root.removeChild(root.lastChild!);
    }
  }

  let streamCleanupTimer: ReturnType<typeof setTimeout> | null = null;

  function clearStreamCleanupTimer() {
    if (streamCleanupTimer) {
      clearTimeout(streamCleanupTimer);
      streamCleanupTimer = null;
    }
  }

  function unwrapStreamingSpans(root: HTMLElement) {
    const parents = new Set<Node>();
    const spans = root.querySelectorAll('span.stream-word, span.stream-char-tail');
    spans.forEach(span => {
      if (span.closest('.md-code, .katex')) return;
      const parent = span.parentNode;
      if (!parent) return;
      const text = document.createTextNode(span.textContent || '');
      parent.replaceChild(text, span);
      parents.add(parent);
    });
    parents.forEach(p => p.normalize());
  }

  onDestroy(() => {
    clearStreamCleanupTimer();
  });

  $effect(() => {
    const src = source;
    const isStream = streaming;
    const filesKey = enableFileChips ? `${knownFiles.length}:${knownFiles[0] || ''}` : '';
    if (!container) return;

    if (!isStream) {
      if (wasStreaming) {

        const rawHtml = renderMarkdown(src);
        try {
          syncStreamingDom(container, rawHtml);
          enhance(container, false);
        } catch {
          container.innerHTML = rawHtml;
          enhance(container, false);
        }
        wasStreaming = false;
        lastSource = src;
        lastKnownKey = filesKey;
        clearStreamCleanupTimer();
        const rootRef = container;
        streamCleanupTimer = setTimeout(() => {
          streamCleanupTimer = null;
          if (rootRef.isConnected && !wasStreaming) {
            unwrapStreamingSpans(rootRef);
          }
        }, 700);
      } else if (src !== lastSource || filesKey !== lastKnownKey || !container.innerHTML) {
        clearStreamCleanupTimer();
        container.innerHTML = renderMarkdown(src);
        enhance(container, false);
        lastSource = src;
        lastKnownKey = filesKey;
      }
      return;
    }

    clearStreamCleanupTimer();
    wasStreaming = true;
    if (src === lastSource && container.children.length > 0) return;
    lastSource = src;

    const rawHtml = renderMarkdownStreaming(src);
    try {
      syncStreamingDom(container, rawHtml);
    } catch {
      container.innerHTML = rawHtml;
    }
    enhance(container, true);
  });

  function enhance(root: HTMLElement, isStreaming: boolean) {

    root.querySelectorAll('pre > code').forEach(code => {
      const pre = code.parentElement as HTMLPreElement;
      if (!pre || pre.parentElement?.classList.contains('md-code-body')) return;

      const langClass = [...code.classList].find(c => c.startsWith('language-'));
      const lang = langClass ? langClass.slice('language-'.length) : '';

      const wrapper = document.createElement('div');
      wrapper.className = 'md-code';

      const head = document.createElement('div');
      head.className = 'md-code-head';
      head.setAttribute('data-toggle-collapse', '');

      const headLeft = document.createElement('div');
      headLeft.className = 'md-code-left';

      const chev = document.createElement('span');
      chev.className = 'md-code-chevron';
      chev.innerHTML = CHEVRON_ICON;

      const label = document.createElement('span');
      label.className = 'md-code-lang';
      label.textContent = lang || 'code';

      headLeft.appendChild(chev);
      headLeft.appendChild(label);

      const btn = document.createElement('button');
      btn.className = 'md-code-copy';
      btn.type = 'button';
      btn.setAttribute('data-copy-code', '');
      btn.setAttribute('title', 'Copy code');
      btn.setAttribute('aria-label', 'Copy code');
      btn.innerHTML = COPY_ICON;

      head.appendChild(headLeft);
      head.appendChild(btn);

      const body = document.createElement('div');
      body.className = 'md-code-body';

      pre.replaceWith(wrapper);
      body.appendChild(pre);
      wrapper.appendChild(head);
      wrapper.appendChild(body);
    });

    if (!isStreaming) {
      const pendingBlocks = Array.from(root.querySelectorAll('.md-code pre > code')).filter(
        code => (code as HTMLElement).dataset.highlighted !== 'yes',
      ) as HTMLElement[];
      if (pendingBlocks.length > 0) {
        loadHljs()
          .then(hljs => {
            if (!root.isConnected) return;
            for (const el of pendingBlocks) {
              if (!el.isConnected || el.dataset.highlighted === 'yes') continue;
              try {
                hljs.highlightElement(el);
              } catch {  }
            }
          })
          .catch(() => {});
      }
    }

    root.querySelectorAll('a').forEach(a => {
      a.setAttribute('target', '_blank');
      a.setAttribute('rel', 'noopener noreferrer');
    });

    root.querySelectorAll('img').forEach(img => {
      if (img.dataset.errBound === '1') return;
      img.dataset.errBound = '1';
      img.addEventListener('error', () => {
        img.style.display = 'none';
      });
    });

    root.querySelectorAll('table').forEach(tbl => {
      if (tbl.parentElement?.classList.contains('md-table-wrap')) return;
      const wrap = document.createElement('div');
      wrap.className = 'md-table-wrap';
      tbl.replaceWith(wrap);
      wrap.appendChild(tbl);
    });

    if (!isStreaming && enableFileChips && knownFiles.length > 0) {
      root.querySelectorAll('code').forEach(code => {
        if (code.closest('pre') || code.closest('.md-code') || code.closest('.md-file-chip')) return;
        const rawText = code.textContent?.trim() || '';
        const resolved = resolveKnownFile(rawText, knownFiles);
        if (!resolved) return;

        const btn = document.createElement('button');
        btn.type = 'button';
        btn.className = 'md-file-chip';
        btn.setAttribute('data-file-path', resolved.path);
        if (resolved.line !== undefined) {
          btn.setAttribute('data-file-line', String(resolved.line));
        }

        const iconHolder = document.createElement('span');
        iconHolder.className = 'md-chip-icon';
        iconHolder.innerHTML = getMiniFileIconSvg(resolved.path);

        const labelSpan = document.createElement('span');
        labelSpan.className = 'md-chip-label';
        labelSpan.textContent = rawText;

        btn.appendChild(iconHolder);
        btn.appendChild(labelSpan);
        code.replaceWith(btn);
      });
    }
  }

  function handleMouseOver(event: MouseEvent) {
    const target = event.target as HTMLElement | null;
    const chip = target?.closest?.('[data-file-path]') as HTMLElement | null;
    if (!chip) return;
    const fpath = chip.getAttribute('data-file-path') || '';
    const flineAttr = chip.getAttribute('data-file-line');
    const fline = flineAttr ? parseInt(flineAttr, 10) : undefined;
    if (!fpath) return;
    showFileTooltip(
      chip,
      formatFullFilePath($activeProjectRoot, fpath, Number.isFinite(fline) ? fline : undefined),
    );
  }

  function handleMouseOut(event: MouseEvent) {
    const target = event.target as HTMLElement | null;
    const chip = target?.closest?.('[data-file-path]') as HTMLElement | null;
    if (!chip) return;
    const rel = event.relatedTarget as Node | null;
    if (rel && chip.contains(rel)) return;
    hideFileTooltip();
  }

  async function handleClick(event: MouseEvent) {
    const target = event.target as HTMLElement;

    const fileChip = target.closest('[data-file-path]') as HTMLElement | null;
    if (fileChip && onOpenFile) {
      event.preventDefault();
      event.stopPropagation();
      hideFileTooltip();
      const fpath = fileChip.getAttribute('data-file-path') || '';
      const flineAttr = fileChip.getAttribute('data-file-line');
      const fline = flineAttr ? parseInt(flineAttr, 10) : undefined;
      if (fpath) onOpenFile(fpath, Number.isFinite(fline) ? fline : undefined);
      return;
    }

    const copyBtn = target.closest('[data-copy-code]') as HTMLButtonElement | null;
    if (copyBtn) {
      event.stopPropagation();
      const code = copyBtn.closest('.md-code')?.querySelector('pre code')?.textContent ?? '';
      try {
        await navigator.clipboard.writeText(code);
        copyBtn.classList.add('copied');
        copyBtn.innerHTML = CHECK_ICON;
        setTimeout(() => {
          copyBtn.classList.remove('copied');
          copyBtn.innerHTML = COPY_ICON;
        }, 1600);
      } catch {  }
      return;
    }

    const head = target.closest('[data-toggle-collapse]') as HTMLElement | null;
    if (head) {
      const codeBlock = head.closest('.md-code');
      if (codeBlock) {
        codeBlock.classList.toggle('collapsed');
      }
      return;
    }

    const link = target.closest('a');
    if (link) {
      event.preventDefault();
      const href = link.getAttribute('href')?.trim();
      if (!href || href.startsWith('#')) return;
      try {
        const parsed = new URL(href, window.location.origin);
        if (!['http:', 'https:', 'mailto:'].includes(parsed.protocol)) return;
        const { openUrl } = await import('@tauri-apps/plugin-opener');
        await openUrl(parsed.href);
      } catch {

      }
    }
  }
</script>

<div class="md" bind:this={container} onclick={handleClick} onmouseover={handleMouseOver} onmouseout={handleMouseOut} role="presentation"></div>

<style>

  .md :global(.stream-word) {
    display: inline;
    white-space: pre-wrap;
  }

  .md :global(.stream-word.stream-word-new) {
    display: inline;
    white-space: pre-wrap;
    opacity: 0;
    transform: translate3d(0, 3px, 0);
    filter: blur(3px);
    animation: streamWordFadeIn 0.54s cubic-bezier(0.22, 1, 0.36, 1) forwards;
    animation-delay: var(--w-delay, 0ms);
  }

  .md :global(.stream-char-tail) {
    display: inline;
    opacity: 0;
    filter: blur(1.8px);
    animation: streamTailFadeIn 0.38s cubic-bezier(0.22, 1, 0.36, 1) forwards;
  }

  @keyframes streamWordFadeIn {
    0% {
      opacity: 0;
      transform: translate3d(0, 3px, 0);
      filter: blur(3px);
    }
    100% {
      opacity: 1;
      transform: translate3d(0, 0, 0);
      filter: blur(0);
    }
  }

  @keyframes streamTailFadeIn {
    0% {
      opacity: 0;
      filter: blur(1.8px);
    }
    100% {
      opacity: 1;
      filter: blur(0);
    }
  }

  .md :global(pre),
  .md :global(code),
  .md :global(.md-code),
  .md :global(.md-math-inline),
  .md :global(.md-math-block),
  .md :global(.katex) {
    animation: none !important;
    filter: none !important;
  }

  .md :global(.md-math-block) {
    margin: 0.9em 0;
    padding: 4px 0;
    overflow-x: auto;
    overflow-y: hidden;
    text-align: center;
    scrollbar-width: thin;
  }
  .md :global(.md-math-block .katex-display) {
    margin: 0;
  }
  .md :global(.md-math-inline) {
    display: inline-block;
    vertical-align: baseline;
  }
  .md :global(.katex) {
    font-size: 1.04em;
    color: var(--chat-text, var(--text, #e8e8e8));
  }
  .md {
    font-size: 14.5px;
    line-height: 1.7;
    color: var(--chat-text, var(--text));
    word-break: break-word;
    overflow-wrap: anywhere;
  }

  .md :global(p) {
    display: block;
    margin: 0.65em 0;
  }
  .md :global(> *:first-child),
  .md :global(.md-code:first-child) { margin-top: 0; }
  .md :global(> *:last-child) { margin-bottom: 0; }

  .md :global(h1),
  .md :global(h2),
  .md :global(h3),
  .md :global(h4) {
    color: var(--chat-text, #fff);
    font-weight: 700;
    letter-spacing: -0.2px;
    line-height: 1.35;
    margin: 1.25em 0 0.5em;
  }
  .md :global(h1) { font-size: 1.35em; }
  .md :global(h2) { font-size: 1.22em; }
  .md :global(h3) { font-size: 1.1em; }
  .md :global(h4) { font-size: 1em; }

  .md :global(ul) {
    list-style: none;
    margin: 0.6em 0;
    padding-left: 1.35em;
  }
  .md :global(ol) {
    margin: 0.6em 0;
    padding-left: 1.7em;
  }
  .md :global(li) { margin: 0.3em 0; }
  .md :global(li > p) { margin: 0.2em 0; }

  .md :global(ol) { list-style: none; counter-reset: md-ol; }
  .md :global(ol > li) {
    counter-increment: md-ol;
    position: relative;
  }
  .md :global(ol > li)::before {
    content: counter(md-ol) '.';
    position: absolute;
    left: -1.7em;
    width: 1.4em;
    text-align: right;
    color: var(--text-dim);
    font-variant-numeric: tabular-nums;
  }
  .md :global(ol ol) { margin: 0.25em 0; }
  .md :global(ul > li) { position: relative; }
  .md :global(ul > li::before) {
    content: '';
    position: absolute;
    left: -0.95em;
    top: 0.62em;
    width: 5px;
    height: 5px;
    border-radius: 50%;
    background: #fff;
  }

  .md :global(ul ul) { margin: 0.25em 0; }
  .md :global(ul ul > li::before) {
    width: 6px;
    height: 6px;
    top: 0.58em;
    background: none;
    border: 1.2px solid rgba(255, 255, 255, 0.75);
  }
  .md :global(ul ul ul > li::before) {
    border: none;
    background: rgba(255, 255, 255, 0.55);
    width: 5px;
    height: 5px;
  }

  .md :global(li:has(> input[type='checkbox'])) { list-style: none; }
  .md :global(ul > li:has(> input[type='checkbox'])::before) { display: none; }
  .md :global(input[type='checkbox']) {
    appearance: none;
    -webkit-appearance: none;
    width: 13px;
    height: 13px;
    margin-right: 7px;
    vertical-align: -1.5px;
    border: 1.3px solid rgba(255, 255, 255, 0.55);
    border-radius: 4px;
    background: transparent;
    position: relative;
    cursor: default;
  }
  .md :global(input[type='checkbox']:checked) {
    background: #fff;
    border-color: #fff;
  }
  .md :global(input[type='checkbox']:checked::after) {
    content: '';
    position: absolute;
    inset: 0;

    background: no-repeat center/9px 9px
      url("data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 24 24' fill='none' stroke='black' stroke-width='3.4' stroke-linecap='round' stroke-linejoin='round'%3E%3Cpath d='M20 6 9 17l-5-5'/%3E%3C/svg%3E");
  }

  .md :global(blockquote) {
    margin: 0.8em 0;
    padding: 8px 14px;
    border-left: 3px solid var(--chat-quote-border, rgba(255, 255, 255, 0.35));
    border-radius: 6px;
    background: var(--chat-quote-bg, rgba(255, 255, 255, 0.05));
    color: var(--chat-text-dim, var(--text-dim));
  }
  .md :global(blockquote p) { margin: 0.3em 0; }

  .md :global(hr) {
    border: none;
    border-top: 1px solid var(--line);
    margin: 1.2em 0;
  }

  .md :global(strong) { display: inline; color: var(--chat-text, #fff); font-weight: 650; }
  .md :global(em) { color: var(--chat-text-dim, var(--text-dim)); }
  .md :global(del) { color: var(--chat-text-faint, var(--text-faint)); }

  .md :global(a) {
    color: var(--chat-text, #fff);
    text-decoration: underline;
    text-decoration-color: var(--chat-quote-border, rgba(255, 255, 255, 0.35));
    text-underline-offset: 2px;
    transition: text-decoration-color var(--t-fast);
  }
  .md :global(a:hover) { text-decoration-color: var(--chat-text, #fff); }

  .md :global(code) {
    font-family: var(--font-mono);
    font-size: 0.86em;
    background: var(--chat-code-bg, rgba(255, 255, 255, 0.07));
    padding: 2px 6px;
    border-radius: 6px;
  }

  .md :global(.md-file-chip) {
    display: inline-flex;
    align-items: center;
    gap: 4.5px;
    padding: 1px 6.5px 1px 5px;
    margin: 0 1px;
    border: none !important;
    outline: none;
    border-radius: 7px;
    background: transparent !important;
    color: #7bb2ff;
    font-family: var(--font-sans);
    font-size: 0.9em;
    font-weight: 500;
    line-height: 1.45;
    vertical-align: baseline;
    cursor: pointer;
    transition: background 160ms cubic-bezier(0.16, 1, 0.3, 1), color 150ms ease, transform 120ms ease;
  }

  .md :global(.md-file-chip:hover) {
    background: rgba(123, 178, 255, 0.14) !important;
    color: #a8cdff;
  }

  .md :global(.md-file-chip:active) {
    transform: scale(0.97);
  }

  .md :global(.md-chip-icon) {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    flex-shrink: 0;
  }

  :global(.light-theme) .md :global(.md-file-chip) {
    background: transparent !important;
    color: #1d4ed8;
  }

  :global(.light-theme) .md :global(.md-file-chip:hover) {
    background: rgba(37, 99, 235, 0.10) !important;
    color: #1e40af;
  }

  .md :global(.md-code) {
    margin: 0.9em 0;
    border: none !important;
    outline: none !important;
    border-radius: 18px;
    background: #141414;
    overflow: hidden;
  }
  .md :global(.md-code:hover) {
    border: none !important;
  }

  .md :global(.md-code-head) {
    display: flex;
    align-items: center;
    justify-content: space-between;
    height: 30px;
    padding: 0 8px 0 12px;
    background: #181818;
    cursor: pointer;
    user-select: none;
    border-bottom: none !important;
    transition: background 0.2s cubic-bezier(0.16, 1, 0.3, 1);
  }
  .md :global(.md-code-head:hover) {
    background: #1e1e1e;
  }
  .md :global(.md-code.collapsed .md-code-head) {
    border-bottom: none !important;
  }

  .md :global(.md-code-left) {
    display: flex;
    align-items: center;
    gap: 7px;
  }

  .md :global(.md-code-chevron) {
    display: flex;
    align-items: center;
    justify-content: center;
    color: var(--text-faint, #737373);
    transition: color 0.2s ease;
  }
  .md :global(.md-code-chevron-svg) {
    transition: transform 0.36s cubic-bezier(0.16, 1, 0.3, 1);
  }
  .md :global(.md-code-head:hover .md-code-chevron) {
    color: #ffffff;
  }
  .md :global(.md-code.collapsed .md-code-chevron-svg) {
    transform: rotate(-90deg);
  }

  .md :global(.md-code-lang) {
    font-family: var(--font-mono);
    font-size: 11px;
    text-transform: uppercase;
    letter-spacing: 0.8px;
    color: var(--text-dim, #999999);
    font-weight: 500;
  }
  .md :global(.md-code-head:hover .md-code-lang) {
    color: #ffffff;
  }

  .md :global(.md-code-copy) {
    display: flex;
    align-items: center;
    justify-content: center;
    width: 22px;
    height: 22px;
    padding: 0;
    border: none;
    border-radius: 6px;
    background: none;
    color: var(--text-faint, #737373);
    cursor: pointer;
    transition: all 0.2s cubic-bezier(0.16, 1, 0.3, 1);
  }
  .md :global(.md-code-copy:hover) {
    color: #ffffff;
    background: rgba(255, 255, 255, 0.09);
  }
  .md :global(.md-code-copy.copied) {
    color: #ffffff;
  }

  .md :global(.md-code-body) {
    display: grid;
    grid-template-rows: 1fr;
    opacity: 1;
    transition:
      grid-template-rows 0.45s cubic-bezier(0.16, 1, 0.3, 1),
      opacity 0.35s cubic-bezier(0.16, 1, 0.3, 1);
  }
  .md :global(.md-code-body > pre) {
    min-height: 0;
    overflow-x: auto;
    margin: 0;
    padding: 12px 16px;
    background: #141414;
    border: none !important;
  }
  .md :global(.md-code.collapsed .md-code-body) {
    grid-template-rows: 0fr;
    opacity: 0;
  }
  .md :global(.md-code.collapsed .md-code-body > pre) {
    padding-top: 0;
    padding-bottom: 0;
    overflow: hidden;
  }

  .md :global(pre code) {
    background: none;
    padding: 0;
    font-size: 12.5px;
    line-height: 1.6;
    display: block;
  }

  .md :global(.md-table-wrap) {
    width: 100%;
    overflow-x: auto;
    margin: 1.2em 0;
    scrollbar-width: thin;
    -webkit-overflow-scrolling: touch;
  }
  .md :global(table) {
    width: 100%;
    border-collapse: collapse;
    margin: 0.4em 0;
    font-size: 13.5px;
    line-height: 1.6;
    text-align: left;
  }
  .md :global(th),
  .md :global(td) {
    padding: 12px 24px 12px 0;
    background: none;
    border: none;
    border-bottom: 1px solid rgba(255, 255, 255, 0.05);
    vertical-align: top;
    text-align: left;
  }
  .md :global(th:first-child),
  .md :global(td:first-child) {
    padding-left: 0;
    min-width: 140px;
    width: 26%;
  }
  .md :global(th) {
    color: #ffffff;
    font-weight: 700;
    font-size: 14px;
    letter-spacing: -0.01em;
    border-bottom: 1px solid rgba(255, 255, 255, 0.08);
    padding-bottom: 14px;
  }
  .md :global(td) {
    color: #d1d1d1;
    font-weight: 400;
  }
  .md :global(td:first-child) {
    color: #ffffff;
    font-weight: 600;
  }
  .md :global(tbody tr:hover td) {
    background: rgba(255, 255, 255, 0.02);
  }

  .md :global(img) {
    max-width: 100%;
    border-radius: 10px;
  }

  .md :global(sub),
  .md :global(sup) { font-size: 0.72em; line-height: 0; }
  .md :global(u) { text-decoration-color: rgba(255, 255, 255, 0.5); text-underline-offset: 2px; }
  .md :global(kbd) {
    font-family: var(--font-mono);
    font-size: 0.82em;
    padding: 2px 6px;
    border-radius: 6px;
    border: 1px solid var(--line-strong);
    border-bottom-width: 2px;
    background: rgba(255, 255, 255, 0.05);
  }

  .md :global(details) {
    margin: 0.8em 0;
    padding: 8px 14px;
    border: 1px solid var(--line);
    border-radius: 12px;
    background: rgba(255, 255, 255, 0.02);
  }
  .md :global(summary) {
    cursor: pointer;
    color: var(--text);
    font-weight: 550;
    user-select: none;
  }
  .md :global(details[open] summary) { margin-bottom: 6px; }

  .md :global(.footnotes) {
    margin-top: 1.2em;
    padding-top: 0.8em;
    border-top: 1px solid var(--line);
    font-size: 0.88em;
    color: var(--text-dim);
  }

  .md :global(.hljs-keyword),
  .md :global(.hljs-selector-tag),
  .md :global(.hljs-operator) {
    color: #ff7b72;
    font-weight: 550;
  }
  .md :global(.hljs-string),
  .md :global(.hljs-regexp),
  .md :global(.hljs-addition) {
    color: #a5d6ff;
  }
  .md :global(.hljs-title),
  .md :global(.hljs-title.function_) {
    color: #d2a8ff;
    font-weight: 550;
  }
  .md :global(.hljs-title.class_) {
    color: #ffa657;
    font-weight: 600;
  }
  .md :global(.hljs-comment),
  .md :global(.hljs-quote) {
    color: #8b949e;
    font-style: italic;
  }
  .md :global(.hljs-number),
  .md :global(.hljs-literal),
  .md :global(.hljs-symbol) {
    color: #79c0ff;
  }
  .md :global(.hljs-built_in),
  .md :global(.hljs-type) {
    color: #ffa657;
  }
  .md :global(.hljs-variable),
  .md :global(.hljs-template-variable),
  .md :global(.hljs-attr),
  .md :global(.hljs-attribute),
  .md :global(.hljs-property) {
    color: #7ee787;
  }
  .md :global(.hljs-bullet),
  .md :global(.hljs-meta),
  .md :global(.hljs-tag),
  .md :global(.hljs-name) {
    color: #7ee787;
  }
  .md :global(.hljs-deletion) {
    color: #ffa198;
    background-color: rgba(248, 81, 73, 0.15);
  }
  .md :global(.hljs-emphasis) { font-style: italic; }
  .md :global(.hljs-strong) { font-weight: 700; }
  .md :global(.hljs-strong) { font-weight: 700; }
</style>
