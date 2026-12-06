import type { ThinkingCapability } from '$lib/stores/thinking';

export interface GeminiAuthStatus {
  connected: boolean;
  key_hint: string | null;
}

export interface GeminiModel {
  id: string;
  author: string;
  display_name: string;
  description: string;
  context_length: number;
  context_label: string;
  max_completion_tokens: number | null;
  supports_thinking: boolean;
  thinking_capability?: ThinkingCapability;
  supports_tools: boolean;
  input_modalities?: string[];
}
