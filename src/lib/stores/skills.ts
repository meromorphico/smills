import { writable } from 'svelte/store';
import { invoke } from '@tauri-apps/api/core';

export interface SkillMeta {
  name: string;
  description: string;
  icon: string;
  source: string;
  disable_model_invocation: boolean;
  disable_slash_command: boolean;
  path: string;
}

export const skillsStore = writable<SkillMeta[]>([]);

export async function refreshSkills(projectRoot?: string | null): Promise<SkillMeta[]> {
  try {
    const list = await invoke<SkillMeta[]>('list_skills', {
      projectRoot: projectRoot ?? null,
    });
    skillsStore.set(list ?? []);
    return list ?? [];
  } catch {
    return [];
  }
}

export async function fetchSkillContent(name: string, projectRoot?: string | null): Promise<string> {
  return await invoke<string>('get_skill_content', {
    projectRoot: projectRoot ?? null,
    name,
  });
}
