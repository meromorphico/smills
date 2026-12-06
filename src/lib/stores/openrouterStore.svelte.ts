import { invoke } from '@tauri-apps/api/core';
import type { OpenRouterAuthStatus, OpenRouterModel } from '$lib/types/openrouter';
import { registerModelCapabilities } from '$lib/stores/thinking';

class OpenRouterStore {
  initialized = $state(false);
  connected = $state(false);
  keyHint = $state<string | null>(null);
  models = $state<OpenRouterModel[]>([]);
  modelsLoading = $state(false);
  modelsError = $state<string | null>(null);


  searchQuery = $state('');
  filterMode = $state<'all' | 'free' | 'provider'>('all');
  selectedAuthor = $state<string | null>(null);

  async ensureInitialized() {
    if (this.initialized) return;
    try {
      const status = await invoke<OpenRouterAuthStatus>('openrouter_get_auth_status');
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

  setConnected(status: OpenRouterAuthStatus) {
    this.connected = status.connected;
    this.keyHint = status.key_hint;
    this.initialized = true;
  }

  async loadModels(force = false) {
    if (this.modelsLoading) return;
    this.modelsLoading = true;
    this.modelsError = null;
    try {
      const loaded = await invoke<OpenRouterModel[]>('openrouter_list_models', {
        forceRefresh: force
      });
      this.models = loaded;
      registerModelCapabilities(
        loaded
          .filter(m => !!m.thinking_capability)
          .map(m => ({ key: `openrouter:${m.id}`, capability: m.thinking_capability! })),
      );
    } catch (e) {
      this.modelsError = String(e);
    } finally {
      this.modelsLoading = false;
    }
  }

  async disconnect() {
    await invoke('openrouter_disconnect').catch(() => {});
    this.connected = false;
    this.keyHint = null;
    this.models = [];
    this.filterMode = 'all';
    this.selectedAuthor = null;
    this.searchQuery = '';
  }
}

export const openrouterStore = new OpenRouterStore();
