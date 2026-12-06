import { writable } from 'svelte/store';
import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { openFlockTab } from './canvas';

export type FlockMemberState = 'working' | 'waiting' | 'completed' | 'killed' | 'error';

export interface FlockPlanTask {
  id: string;
  member: string;
  summary: string;
  done: boolean;
}

export interface FlockPlan {
  goal: string;
  tasks: FlockPlanTask[];
}

export interface FlockBoardPost {
  seq: number;
  from: string;
  mentions: string[];
  tag: string | null;
  text: string;
  timestamp_ms: number;
}

export interface FlockMember {
  name: string;
  subagent_id: string;
  access: 'read_only' | 'full';
  owned_paths: string[];
  state: FlockMemberState;
  model_override: string | null;
  wait_since: number;
  mentions_only: boolean;
  last_read_seq: number;
  last_post_seq: number | null;
  joined_at_ms: number;
}

export interface FlockSnapshot {
  active: boolean;
  title: string;
  plan: FlockPlan | null;
  members: FlockMember[];
  posts: FlockBoardPost[];
  head: number;
  created_at_ms: number;
  updated_at_ms: number;
}

export const flockStore = writable<FlockSnapshot | null>(null);

let initialized = false;
let autoOpened = false;

export async function initFlockListener(): Promise<void> {
  if (initialized) return;
  initialized = true;

  try {
    const initial = await invoke<FlockSnapshot | null>('get_flock_state');
    flockStore.set(initial);
    if (initial && initial.members.length > 0) {
      autoOpened = true;
    }
  } catch {}

  await listen<FlockSnapshot | null>('flock-state-update', event => {
    const snap = event.payload ?? null;
    flockStore.set(snap);
    if (snap && snap.members.length > 0 && !autoOpened) {
      autoOpened = true;
      openFlockTab(snap.title);
    }
    if (!snap) {
      autoOpened = false;
    }
  });
}

export async function postUserFlockMessage(text: string): Promise<FlockBoardPost> {
  return await invoke<FlockBoardPost>('post_user_flock_message', { text });
}

export async function stopFlock(): Promise<void> {
  await invoke('stop_flock');
}

export async function clearFlock(): Promise<void> {
  autoOpened = false;
  await invoke('clear_flock');
  flockStore.set(null);
}
