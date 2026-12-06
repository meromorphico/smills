
import { writable } from 'svelte/store';
import type { HardwareInfo } from '../types';

export const hardwareInfo = writable<HardwareInfo | null>(null);

export async function fetchHardwareInfo(): Promise<HardwareInfo | null> {
  try {
    const { invoke } = await import('@tauri-apps/api/core');
    const info = await invoke<HardwareInfo>('get_hardware_info');
    hardwareInfo.set(info);
    return info;
  } catch {

    hardwareInfo.set(null);
    return null;
  }
}
