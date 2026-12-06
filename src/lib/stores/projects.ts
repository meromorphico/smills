import { writable, get } from 'svelte/store';

export type SessionMode = 'chat' | 'code';

export interface UserProject {
  id: string;
  mode: SessionMode;
  name: string;
  icon: string;
  color: string;
  instructions: string;
  collapsed: boolean;
  createdAt: number;
  updatedAt: number;
}

const STORAGE_KEY = 'smills_user_projects';

function loadInitial(): UserProject[] {
  try {
    const raw = localStorage.getItem(STORAGE_KEY);
    if (!raw) return [];
    const parsed = JSON.parse(raw);
    return Array.isArray(parsed) ? parsed : [];
  } catch {
    return [];
  }
}

export const userProjects = writable<UserProject[]>(loadInitial());

userProjects.subscribe(list => {
  try {
    localStorage.setItem(STORAGE_KEY, JSON.stringify(list));
  } catch {}
});

export function createUserProject(input: {
  mode: SessionMode;
  name: string;
  icon: string;
  color: string;
  instructions?: string;
}): UserProject {
  const now = Date.now();
  const project: UserProject = {
    id: `proj_${now}_${Math.random().toString(36).slice(2, 7)}`,
    mode: input.mode,
    name: input.name.trim() || 'Untitled Project',
    icon: input.icon || 'folder',
    color: input.color || '#F2F2F2',
    instructions: (input.instructions || '').trim(),
    collapsed: false,
    createdAt: now,
    updatedAt: now,
  };
  userProjects.update(list => [project, ...list]);
  return project;
}

export function updateUserProject(
  id: string,
  patch: Partial<Pick<UserProject, 'name' | 'icon' | 'color' | 'instructions' | 'collapsed'>>,
) {
  userProjects.update(list =>
    list.map(p => (p.id === id ? { ...p, ...patch, updatedAt: Date.now() } : p)),
  );
}

export function toggleProjectCollapsed(id: string) {
  userProjects.update(list =>
    list.map(p => (p.id === id ? { ...p, collapsed: !p.collapsed } : p)),
  );
}

export function deleteUserProject(id: string, onDetachChats?: (projectId: string) => void) {
  onDetachChats?.(id);
  userProjects.update(list => list.filter(p => p.id !== id));
}

export function findUserProject(id: string | null | undefined): UserProject | null {
  if (!id) return null;
  return get(userProjects).find(p => p.id === id) ?? null;
}
