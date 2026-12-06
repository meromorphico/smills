
import { marked, type TokenizerAndRendererExtension } from 'marked';
import DOMPurify from 'dompurify';
import katex from 'katex';

function renderKatex(tex: string, displayMode: boolean): string {
  return katex.renderToString(tex.trim(), {
    displayMode,
    throwOnError: false,
    output: 'html',
  });
}

const blockMathExtension: TokenizerAndRendererExtension = {
  name: 'blockMath',
  level: 'block',
  start(src: string) {
    const idx = src.search(/\$\$|\\\[/);
    return idx >= 0 ? idx : undefined;
  },
  tokenizer(src: string) {
    const match = src.match(/^[ \t]*(?:\$\$([\s\S]+?)\$\$|\\\[([\s\S]+?)\\\])[ \t]*(?:\n+|$)/);
    if (!match) return undefined;
    const text = (match[1] ?? match[2] ?? '').trim();
    if (!text) return undefined;
    return {
      type: 'blockMath',
      raw: match[0],
      text,
    };
  },
  renderer(token) {
    return `<div class="md-math-block">${renderKatex(token.text ?? '', true)}</div>\n`;
  },
};

const inlineMathExtension: TokenizerAndRendererExtension = {
  name: 'inlineMath',
  level: 'inline',
  start(src: string) {
    const idx = src.search(/\$\$?|\\\(/);
    return idx >= 0 ? idx : undefined;
  },
  tokenizer(src: string) {

    const parenMatch = src.match(/^\\\(([\s\S]+?)\\\)/);
    if (parenMatch) {
      const text = parenMatch[1].trim();
      if (text) {
        return {
          type: 'inlineMath',
          raw: parenMatch[0],
          text,
          displayMode: false,
        };
      }
    }

    const doubleMatch = src.match(/^\$\$([^$\n]+?)\$\$/);
    if (doubleMatch) {
      const text = doubleMatch[1].trim();
      if (text) {
        return {
          type: 'inlineMath',
          raw: doubleMatch[0],
          text,
          displayMode: true,
        };
      }
    }

    const singleMatch = src.match(/^\$(?!\s)((?:\\.|[^$\\\n])+?)(?<!\s)\$(?!\d)/);
    if (singleMatch) {
      const text = singleMatch[1].trim();
      if (text) {
        return {
          type: 'inlineMath',
          raw: singleMatch[0],
          text,
          displayMode: false,
        };
      }
    }

    return undefined;
  },
  renderer(token) {
    return `<span class="md-math-inline">${renderKatex(token.text ?? '', Boolean(token.displayMode))}</span>`;
  },
};

marked.use({
  gfm: true,
  breaks: false,
  extensions: [blockMathExtension, inlineMathExtension],
});

function normalizeBrokenBoldSpaces(src: string): string {
  const parts = src.split(/(```[\s\S]*?```|`[^`\n]+`)/g);
  for (let i = 0; i < parts.length; i += 2) {
    parts[i] = parts[i].replace(/\*\*([^\n*]+?)\*\*/g, (full, inner: string) => {
      const lead = inner.startsWith(' ') ? ' ' : '';
      const trail = inner.endsWith(' ') ? ' ' : '';
      const core = inner.trim();
      if (!core) return full;
      return `${lead}**${core}**${trail}`;
    });
  }
  return parts.join('');
}

const SAFE_EXTERNAL_URL_PROTOCOLS = new Set(['http:', 'https:', 'mailto:']);
const SAFE_CLASS_RE = /^(?:katex(?:-[a-z0-9_-]+)?|md-[a-z0-9_-]+|language-[a-z0-9_+#-]+|hljs(?:-[a-z0-9_-]+)?|task-list-item|contains-task-list|sr-only)$/;
const SAFE_KATEX_TOKEN_RE = /^[a-zA-Z0-9_-]{1,64}$/;
const SAFE_DATA_IMAGE_RE = /^data:image\/(?:png|jpeg|jpg|gif|webp);base64,[A-Za-z0-9+/=]+$/i;

let purifyHardened = false;

function ensurePurifyHardened(): void {
  if (purifyHardened) return;
  purifyHardened = true;
  DOMPurify.addHook('afterSanitizeAttributes', (node) => {
    if (typeof Element === 'undefined' || !(node instanceof Element)) return;
    const tag = node.tagName.toLowerCase();

    if (tag === 'a') {
      const href = node.getAttribute('href')?.trim() ?? '';
      if (href && !href.startsWith('#') && !href.startsWith('/')) {
        try {
          const parsed = new URL(href, 'https://smills.local');
          if (!SAFE_EXTERNAL_URL_PROTOCOLS.has(parsed.protocol)) {
            node.removeAttribute('href');
          }
        } catch {
          node.removeAttribute('href');
        }
      }
      node.setAttribute('target', '_blank');
      node.setAttribute('rel', 'noopener noreferrer');
    } else if (tag === 'img') {
      const src = node.getAttribute('src')?.trim() ?? '';
      if (src && !src.startsWith('/') && !SAFE_DATA_IMAGE_RE.test(src)) {
        try {
          const parsed = new URL(src, 'https://smills.local');
          if (parsed.protocol !== 'http:' && parsed.protocol !== 'https:') {
            node.removeAttribute('src');
          }
        } catch {
          node.removeAttribute('src');
        }
      }
    } else if (tag === 'input') {
      if (node.getAttribute('type')?.toLowerCase() !== 'checkbox') {
        node.parentNode?.removeChild(node);
        return;
      }
      node.setAttribute('disabled', 'disabled');
    }

    if (node.hasAttribute('class')) {
      const inKatex = Boolean(node.closest('.katex, .md-math-block, .md-math-inline'));
      const pattern = inKatex ? SAFE_KATEX_TOKEN_RE : SAFE_CLASS_RE;
      const kept = node
        .getAttribute('class')!
        .split(/\s+/)
        .filter((cls) => cls && pattern.test(cls));
      if (kept.length > 0) {
        node.setAttribute('class', kept.join(' '));
      } else {
        node.removeAttribute('class');
      }
    }
  });
}

const PURIFY_CONFIG = {
  ADD_ATTR: ['target', 'rel', 'checked', 'disabled', 'id', 'class', 'aria-hidden'],
  ALLOW_DATA_ATTR: false,
  FORBID_TAGS: ['style', 'script', 'iframe', 'object', 'embed', 'form'],
};

function sanitizeMarkdownHtml(raw: string): string {
  ensurePurifyHardened();
  return DOMPurify.sanitize(raw, PURIFY_CONFIG);
}

const STREAM_BLOCK_CACHE_MAX = 400;
const streamBlockCache = new Map<string, string>();

function renderCleanedBlock(cleanedBlock: string): string {
  const raw = marked.parse(cleanedBlock, { async: false }) as string;
  return sanitizeMarkdownHtml(raw);
}

function splitStableMarkdownBlocks(cleaned: string): string[] {

  if (cleaned.length < 180 || /^\[[^\]]+\]:/m.test(cleaned)) {
    return [cleaned];
  }

  const lines = cleaned.split('\n');
  const blocks: string[] = [];
  let cur: string[] = [];
  let fenceChar = '';
  let fenceLen = 0;
  let inDollarMath = false;

  for (let i = 0; i < lines.length; i++) {
    const line = lines[i];
    const trimmed = line.trim();

    const fenceMatch = line.match(/^\s{0,3}(`{3,}|~{3,})/);
    if (fenceMatch) {
      const marker = fenceMatch[1];
      if (fenceLen === 0) {
        fenceChar = marker[0];
        fenceLen = marker.length;
      } else if (marker[0] === fenceChar && marker.length >= fenceLen && trimmed === marker) {
        fenceLen = 0;
        fenceChar = '';
      }
    } else if (fenceLen === 0) {
      const dollarFence = trimmed.match(/\$\$/g);
      if (dollarFence && dollarFence.length % 2 === 1) {
        inDollarMath = !inDollarMath;
      }
    }

    if (fenceLen === 0 && !inDollarMath && trimmed === '' && cur.length > 0) {
      let j = i + 1;
      while (j < lines.length && lines[j].trim() === '') j++;
      if (j < lines.length) {
        const nextLine = lines[j];
        const prevLine = cur[cur.length - 1];
        const blockContinuation =
          /^(?: {4}|\t|[-*+] |\d+[.)] |>|\|)/.test(nextLine) ||
          /^(?:[-*+] |\d+[.)] |>|\|)/.test(prevLine.trimStart());
        if (!blockContinuation) {
          blocks.push(cur.join('\n'));
          cur = [];
          i = j - 1;
          continue;
        }
      }
    }

    cur.push(line);
  }

  if (cur.length > 0) {
    blocks.push(cur.join('\n'));
  }

  return blocks.length > 0 ? blocks : [cleaned];
}

export function renderMarkdown(source: string): string {
  if (!source) return '';
  const cleaned = normalizeBrokenBoldSpaces(stripToolCalls(stripGhAlertMarkers(source)));
  return renderCleanedBlock(cleaned);
}

export function renderMarkdownStreaming(source: string): string {
  if (!source) return '';
  const cleaned = normalizeBrokenBoldSpaces(stripToolCalls(stripGhAlertMarkers(source)));
  const blocks = splitStableMarkdownBlocks(cleaned);
  if (blocks.length <= 1) {
    return renderCleanedBlock(cleaned);
  }

  const out: string[] = [];
  const lastIdx = blocks.length - 1;
  for (let i = 0; i < lastIdx; i++) {
    const b = blocks[i];
    let html = streamBlockCache.get(b);
    if (html === undefined) {
      html = renderCleanedBlock(b);
      if (streamBlockCache.size >= STREAM_BLOCK_CACHE_MAX) {
        const oldestKey = streamBlockCache.keys().next().value;
        if (oldestKey !== undefined) streamBlockCache.delete(oldestKey);
      }
      streamBlockCache.set(b, html);
    }
    out.push(html);
  }
  out.push(renderCleanedBlock(blocks[lastIdx]));
  return out.join('');
}

export function stripToolCalls(text: string): string {
  return text.replace(/<tool_call>[\s\S]*?(?:<\/tool_call>|$)/gi, '');
}

export function stripGhAlertMarkers(md: string): string {
  return md.replace(/^[ \t>]*\[!(?:NOTE|TIP|IMPORTANT|WARNING|CAUTION|ATTENTION)\][ \t]*/gim, '');
}

export function renderInlineMarkdown(source: string): string {
  if (!source) return '';
  const raw = marked.parse(source, { async: false }) as string;
  const sanitized = sanitizeMarkdownHtml(raw);
  const t = sanitized.trim();

  if (t.startsWith('<p>') && t.endsWith('</p>')) {
    return t.slice(3, -4);
  }
  return sanitized;
}

function closeParagraphInlineDelimiters(para: string, isLastParagraph: boolean): string {
  if (!para) return para;

  let text = para;

  if (isLastParagraph) {
    text = text.replace(/([ \t]|^)(\*\*|__|~~|\*|`)[ \t]*$/, '$1');

    text = text.replace(/\[([^\]\n]+)\]\(([^)\s\n]*)$/, (_m, label, urlPart) => {
      return `[${label}](${urlPart || '#'})`;
    });
  }

  const stack: string[] = [];
  let inInlineCode = false;
  let mathDelim: '' | '$' | '$$' | '\\(' | '\\[' = '';

  for (let i = 0; i < text.length; i++) {
    const ch = text[i];
    if (ch === '\\') {
      const nextCh = text[i + 1];
      if (!inInlineCode) {
        if (!mathDelim && (nextCh === '(' || nextCh === '[')) {
          mathDelim = nextCh === '(' ? '\\(' : '\\[';
          i++;
          continue;
        }
        if ((mathDelim === '\\(' && nextCh === ')') || (mathDelim === '\\[' && nextCh === ']')) {
          mathDelim = '';
          i++;
          continue;
        }
      }
      i++;
      continue;
    }

    if (ch === '`' && !mathDelim) {
      inInlineCode = !inInlineCode;
      continue;
    }
    if (inInlineCode) continue;

    if (ch === '$') {
      const isDouble = text[i + 1] === '$';
      if (mathDelim === '$$' && isDouble) {
        mathDelim = '';
        i++;
        continue;
      }
      if (mathDelim === '$' && !isDouble) {
        mathDelim = '';
        continue;
      }
      if (!mathDelim) {
        if (isDouble) {
          mathDelim = '$$';
          i++;
          continue;
        }
        if (text[i + 1] && !/\s/.test(text[i + 1])) {
          mathDelim = '$';
          continue;
        }
      }
    }
    if (mathDelim) continue;

    const atLineStart = i === 0 || text[i - 1] === '\n';
    if (ch === '*' && atLineStart && text[i + 1] === ' ') {
      continue;
    }

    const two = text.slice(i, i + 2);
    if (two === '**' || two === '__' || two === '~~') {
      const idx = stack.lastIndexOf(two);
      if (idx >= 0) {
        stack.splice(idx, 1);
      } else {
        stack.push(two);
      }
      i++;
      continue;
    }

    if (ch === '*') {
      const idx = stack.lastIndexOf('*');
      if (idx >= 0) {
        stack.splice(idx, 1);
      } else {
        stack.push('*');
      }
      continue;
    }

    if (ch === '_') {
      const prev = i > 0 ? text[i - 1] : ' ';
      const next = i + 1 < text.length ? text[i + 1] : ' ';
      const isIntraWord = /\w/.test(prev) && /\w/.test(next);
      if (!isIntraWord) {
        const idx = stack.lastIndexOf('_');
        if (idx >= 0) {
          stack.splice(idx, 1);
        } else {
          stack.push('_');
        }
      }
    }
  }

  const trailMatch = text.match(/([ \t]+)$/);
  const trailingWs = trailMatch ? trailMatch[1] : '';
  let core = trailingWs ? text.slice(0, -trailingWs.length) : text;

  if (inInlineCode) {
    core += '`';
  }
  while (stack.length > 0) {
    const opener = stack.pop()!;
    core += opener;
  }

  return core + trailingWs;
}

export function prepareStreamingSource(source: string): string {
  if (!source) return source;
  let out = normalizeBrokenBoldSpaces(stripToolCalls(stripGhAlertMarkers(source)));

  const segments = out.split(/(```[\s\S]*?(?:```|$))/g);
  const resultParts: string[] = [];

  for (let s = 0; s < segments.length; s++) {
    const seg = segments[s];
    if (!seg) continue;

    if (seg.startsWith('```')) {
      const hasClosing = /^```[^\n]*\n[\s\S]*```$/.test(seg) || (seg.length > 3 && seg.endsWith('```'));
      resultParts.push(hasClosing ? seg : `${seg}\n\`\`\``);
      continue;
    }

    const isLastTextSeg = s === segments.length - 1 || (s === segments.length - 2 && !segments[s + 1]);

    const paraChunks = seg.split(/(\n[ \t]*\n)/);
    for (let p = 0; p < paraChunks.length; p += 2) {
      const isLastPara = isLastTextSeg && p >= paraChunks.length - 2;
      paraChunks[p] = closeParagraphInlineDelimiters(paraChunks[p], isLastPara);
    }
    let joined = paraChunks.join('');

    if (isLastTextSeg) {
      const lines = joined.split('\n');
      if (lines.length >= 2) {
        const prevLine = lines[lines.length - 2].trim();
        const lastLine = lines[lines.length - 1].trim();
        if (prevLine.startsWith('|') && prevLine.endsWith('|') && /^\|[\s:|-]*$/.test(lastLine)) {
          const cols = Math.max(1, prevLine.split('|').length - 2);
          lines[lines.length - 1] = `| ${Array(cols).fill('---').join(' | ')} |`;
          joined = lines.join('\n');
        }
      }
    }

    resultParts.push(joined);
  }

  return resultParts.join('');
}

export function splitThink(raw: string): { reasoning: string; answer: string; sawThink: boolean } {
  const match = raw.match(/<(think|thought)>([\s\S]*?)(?:<\/\1>|$)/);
  if (!match) {
    const cleaned = raw.replace(/^\s*<\/(?:think|thought)>\s*/i, '');
    return { reasoning: '', answer: cleaned, sawThink: false };
  }
  const tag = match[1];
  const openTag = `<${tag}>`;
  const closeTag = `</${tag}>`;
  const thinkIdx = raw.indexOf(openTag);
  const before = raw.slice(0, thinkIdx);
  const reasoning = match[2];
  const closeIdx = raw.indexOf(closeTag, thinkIdx + openTag.length);
  const after = closeIdx >= 0 ? raw.slice(closeIdx + closeTag.length) : '';
  const answer = (before + (before && after ? '\n\n' : '') + after).replace(/^\s+/, '');
  return {
    reasoning,
    answer,
    sawThink: true,
  };
}
