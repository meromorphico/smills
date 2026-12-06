import type { CodeStep } from '../types';

export type DisplayEntry =
  | { type: 'single'; step: CodeStep }
  | {
      type: 'group';
      id: string;
      groupKind: 'read' | 'search' | 'explore';
      steps: CodeStep[];
      running: boolean;
      label: string;
    };

export function fmtDuration(secs: number): string {
  const s = Math.max(1, Math.round(secs));
  if (s < 60) return `${s}s`;
  const m = Math.floor(s / 60);
  const rem = s % 60;
  if (m < 60) return rem > 0 ? `${m}m ${rem}s` : `${m}m`;
  const h = Math.floor(m / 60);
  const remM = m % 60;
  return remM > 0 ? `${h}h ${remM}m` : `${h}h`;
}

export function isGroupableStep(s: CodeStep): boolean {
  return s.kind === 'read' || s.kind === 'list_dir' || s.kind === 'search';
}

export function groupStepsForDisplay(steps: CodeStep[]): DisplayEntry[] {
  const visibleSteps = steps.filter(
    s => !((s.kind === 'write' || s.kind === 'edit') && s.status === 'running'),
  );
  const out: DisplayEntry[] = [];
  let i = 0;
  while (i < visibleSteps.length) {
    const cur = visibleSteps[i];
    if (!isGroupableStep(cur)) {
      out.push({ type: 'single', step: cur });
      i++;
      continue;
    }
    let j = i + 1;
    while (j < visibleSteps.length && isGroupableStep(visibleSteps[j])) {
      j++;
    }
    const slice = visibleSteps.slice(i, j);
    if (slice.length === 1) {
      out.push({ type: 'single', step: cur });
    } else {
      const allRead = slice.every(s => s.kind === 'read');
      const allSearch = slice.every(s => s.kind === 'search');
      const running = slice.some(s => s.status === 'running');
      const groupKind = allRead ? 'read' : allSearch ? 'search' : 'explore';
      const label = running
        ? allRead
          ? `Reading ${slice.length} files`
          : allSearch
            ? `Searching ${slice.length} patterns`
            : `Exploring ${slice.length} items`
        : allRead
          ? `Read ${slice.length} files`
          : allSearch
            ? `Searched ${slice.length} patterns`
            : `Explored ${slice.length} items`;
      out.push({
        type: 'group',
        id: `grp_${slice[0].id}`,
        groupKind,
        steps: slice,
        running,
        label,
      });
    }
    i = j;
  }
  return out;
}
