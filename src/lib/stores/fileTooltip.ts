import { writable } from 'svelte/store';

export interface FileTooltipState {
  visible: boolean;
  text: string;
  x: number;
  y: number;
}

export const fileTooltipStore = writable<FileTooltipState>({
  visible: false,
  text: '',
  x: 0,
  y: 0,
});

export function formatFullFilePath(
  projectRoot: string | null | undefined,
  relPath: string,
  line?: number,
): string {
  const cleanRel = (relPath || '').trim();
  if (!cleanRel) return '';

  const isAbs = /^[A-Za-z]:[\\/]/.test(cleanRel) || cleanRel.startsWith('/') || cleanRel.startsWith('\\\\');
  let full = cleanRel;
  if (!isAbs && projectRoot && projectRoot.trim()) {
    const cleanRoot = projectRoot.trim().replace(/[\\/]+$/, '');
    const sep = cleanRoot.includes('\\') ? '\\' : '/';
    full = `${cleanRoot}${sep}${cleanRel.replace(/[\\/]+/g, sep).replace(/^[\\/]+/, '')}`;
  }
  return line && line > 0 ? `${full}:${line}` : full;
}

export function showFileTooltip(targetEl: HTMLElement, text: string) {
  if (!targetEl || !text) return;
  const rect = targetEl.getBoundingClientRect();
  const winW = typeof window !== 'undefined' ? window.innerWidth : 1200;
  const rawX = rect.left + rect.width / 2;
  const clampedX = Math.max(90, Math.min(rawX, winW - 90));
  const y = Math.max(36, rect.top - 8);

  fileTooltipStore.set({
    visible: true,
    text,
    x: clampedX,
    y,
  });
}

export function hideFileTooltip() {
  fileTooltipStore.update(s => (s.visible ? { ...s, visible: false } : s));
}
