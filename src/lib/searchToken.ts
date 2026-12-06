export interface SearchToken {
  id: number;
  start: number;
  end: number;
  dissolving?: boolean;
}

export interface BackdropSegment {
  text: string;
  token?: SearchToken;
}

const TOKEN_WORD = 'Search';

export function insertSearchToken(
  text: string,
  cursorPos: number,
  tokens: SearchToken[],
  nextId: number,
): { text: string; tokens: SearchToken[]; caretPos: number } {
  const pos = Math.max(0, Math.min(text.length, cursorPos));
  const needLeadingSpace = pos > 0 && !/\s/.test(text[pos - 1]);
  const needTrailingSpace = pos >= text.length || !/\s/.test(text[pos]);

  const prefix = needLeadingSpace ? ' ' : '';
  const suffix = needTrailingSpace ? ' ' : '';
  const inserted = prefix + TOKEN_WORD + suffix;

  const newText = text.slice(0, pos) + inserted + text.slice(pos);
  const tokenStart = pos + prefix.length;
  const tokenEnd = tokenStart + TOKEN_WORD.length;

  const shifted: SearchToken[] = [];
  for (const tok of tokens) {
    if (tok.end <= pos) {
      shifted.push(tok);
    } else if (tok.start >= pos) {
      shifted.push({
        ...tok,
        start: tok.start + inserted.length,
        end: tok.end + inserted.length,
      });
    } else {

      shifted.push({
        ...tok,
        end: Math.min(newText.length, tok.end + inserted.length),
        dissolving: true,
      });
    }
  }

  shifted.push({ id: nextId, start: tokenStart, end: tokenEnd });
  shifted.sort((a, b) => a.start - b.start);

  return {
    text: newText,
    tokens: shifted,
    caretPos: tokenEnd + (suffix ? 1 : 0),
  };
}

export function reconcileSearchTokens(
  prevText: string,
  nextText: string,
  tokens: SearchToken[],
): { tokens: SearchToken[]; newlyDissolvedIds: number[] } {
  if (tokens.length === 0 || prevText === nextText) {
    return { tokens, newlyDissolvedIds: [] };
  }

  const minLen = Math.min(prevText.length, nextText.length);
  let prefixLen = 0;
  while (prefixLen < minLen && prevText.charCodeAt(prefixLen) === nextText.charCodeAt(prefixLen)) {
    prefixLen++;
  }

  let suffixLen = 0;
  while (
    suffixLen < minLen - prefixLen &&
    prevText.charCodeAt(prevText.length - 1 - suffixLen) ===
      nextText.charCodeAt(nextText.length - 1 - suffixLen)
  ) {
    suffixLen++;
  }

  const prevEditEnd = prevText.length - suffixLen;
  const delta = nextText.length - prevText.length;

  const updated: SearchToken[] = [];
  const newlyDissolvedIds: number[] = [];

  for (const tok of tokens) {
    if (prevEditEnd <= tok.start) {
      const start = Math.max(0, tok.start + delta);
      const end = Math.max(start, tok.end + delta);
      if (end > start) {
        updated.push({ ...tok, start, end });
      }
      continue;
    }

    if (prefixLen >= tok.end) {
      updated.push(tok);
      continue;
    }

    const newStart = Math.max(0, Math.min(tok.start, prefixLen));
    const newEnd = Math.max(newStart, Math.min(nextText.length, tok.end + delta));
    if (newEnd <= newStart) {
      continue;
    }

    const slice = nextText.slice(newStart, newEnd);
    if (!tok.dissolving && slice !== TOKEN_WORD) {
      newlyDissolvedIds.push(tok.id);
      updated.push({ ...tok, start: newStart, end: newEnd, dissolving: true });
    } else {
      updated.push({ ...tok, start: newStart, end: newEnd });
    }
  }

  return { tokens: updated, newlyDissolvedIds };
}

export function removeSearchToken(
  text: string,
  tokens: SearchToken[],
  tokenId: number,
): { text: string; tokens: SearchToken[]; caretPos: number } {
  const idx = tokens.findIndex(t => t.id === tokenId);
  if (idx < 0) return { text, tokens, caretPos: text.length };

  const target = tokens[idx];
  let removeStart = target.start;
  let removeEnd = target.end;

  const charBefore = removeStart > 0 ? text[removeStart - 1] : '';
  const charAfter = removeEnd < text.length ? text[removeEnd] : '';

  if (charAfter === ' ' && (removeStart === 0 || charBefore === ' ')) {
    removeEnd += 1;
  } else if (charBefore === ' ' && removeEnd === text.length) {
    removeStart -= 1;
  }

  const removedLen = removeEnd - removeStart;
  const newText = text.slice(0, removeStart) + text.slice(removeEnd);

  const nextTokens: SearchToken[] = [];
  for (let i = 0; i < tokens.length; i++) {
    if (i === idx) continue;
    const tok = tokens[i];
    if (tok.end <= removeStart) {
      nextTokens.push(tok);
    } else if (tok.start >= removeEnd) {
      nextTokens.push({
        ...tok,
        start: tok.start - removedLen,
        end: tok.end - removedLen,
      });
    }
  }

  return {
    text: newText,
    tokens: nextTokens,
    caretPos: removeStart,
  };
}

export function buildBackdropSegments(text: string, tokens: SearchToken[]): BackdropSegment[] {
  if (!text) return [];
  const sorted = [...tokens]
    .filter(t => t.start >= 0 && t.end > t.start && t.end <= text.length)
    .sort((a, b) => a.start - b.start);

  if (sorted.length === 0) {
    return [{ text }];
  }

  const segs: BackdropSegment[] = [];
  let cursor = 0;

  for (const tok of sorted) {
    if (tok.start < cursor) continue;
    if (tok.start > cursor) {
      segs.push({ text: text.slice(cursor, tok.start) });
    }
    segs.push({ text: text.slice(tok.start, tok.end), token: tok });
    cursor = tok.end;
  }

  if (cursor < text.length) {
    segs.push({ text: text.slice(cursor) });
  }

  return segs;
}

export interface SentMessageSegment {
  text: string;
  isSearch: boolean;
}

export function getTrimmedSearchRanges(
  rawText: string,
  tokens: SearchToken[],
): Array<{ start: number; end: number }> {
  const trimmedStartLen = rawText.length - rawText.trimStart().length;
  const trimmedLen = rawText.trim().length;
  return tokens
    .filter(t => !t.dissolving && t.end > t.start)
    .map(t => ({
      start: Math.max(0, t.start - trimmedStartLen),
      end: Math.min(trimmedLen, t.end - trimmedStartLen),
    }))
    .filter(r => r.end > r.start)
    .sort((a, b) => a.start - b.start);
}

export function buildSentMessageSegments(
  content: string,
  ranges?: Array<{ start: number; end: number }>,
): SentMessageSegment[] {
  if (!content) return [];
  if (!ranges || ranges.length === 0) return [{ text: content, isSearch: false }];

  const sorted = [...ranges]
    .filter(r => r.start >= 0 && r.end > r.start && r.end <= content.length)
    .sort((a, b) => a.start - b.start);

  if (sorted.length === 0) return [{ text: content, isSearch: false }];

  const segs: SentMessageSegment[] = [];
  let cursor = 0;
  for (const r of sorted) {
    if (r.start < cursor) continue;
    if (r.start > cursor) {
      segs.push({ text: content.slice(cursor, r.start), isSearch: false });
    }
    segs.push({ text: content.slice(r.start, r.end), isSearch: true });
    cursor = r.end;
  }
  if (cursor < content.length) {
    segs.push({ text: content.slice(cursor), isSearch: false });
  }
  return segs;
}
