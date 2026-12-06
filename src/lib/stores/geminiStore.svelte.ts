import { invoke } from '@tauri-apps/api/core';
import type { GeminiAuthStatus, GeminiModel } from '$lib/types/gemini';
import { registerModelCapabilities } from '$lib/stores/thinking';

class GeminiStore {
  initialized = $state(false);
  connected = $state(false);
  keyHint = $state<string | null>(null);
  models = $state<GeminiModel[]>([]);
  modelsLoading = $state(false);
  modelsError = $state<string | null>(null);
  searchQuery = $state('');

  async ensureInitialized() {
    if (this.initialized) return;
    try {
      const status = await invoke<GeminiAuthStatus>('gemini_get_auth_status');
      this.connected = status.connected;
      this.keyHint = status.key_hint;
      this.initialized = true;
      if (this.connected && this.models.length === 0) {
        this.loadModels(false);
      }
    } catch {
      this.initialized = true;
    }
  }

  setConnected(status: GeminiAuthStatus) {
    this.connected = status.connected;
    this.keyHint = status.key_hint;
    this.initialized = true;
  }

  async loadModels(force = false) {
    if (this.modelsLoading) return;
    this.modelsLoading = true;
    this.modelsError = null;
    try {
      const loaded = await invoke<GeminiModel[]>('gemini_list_models', {
        forceRefresh: force,
      });
      this.models = loaded;
      registerModelCapabilities(
        loaded
          .filter(m => !!m.thinking_capability)
          .map(m => ({ key: `gemini:${m.id}`, capability: m.thinking_capability! })),
      );
    } catch (e) {
      this.modelsError = String(e);
    } finally {
      this.modelsLoading = false;
    }
  }

  async disconnect() {
    await invoke('gemini_disconnect').catch(() => {});
    this.connected = false;
    this.keyHint = null;
    this.models = [];
    this.searchQuery = '';
  }
}

export const geminiStore = new GeminiStore();
