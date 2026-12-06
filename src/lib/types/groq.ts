import type { ThinkingCapability } from '$lib/stores/thinking';

export interface GroqAuthStatus {
  connected: boolean;
  key_hint: string | null;
}

export interface GroqModel {
  id: string;
  author: string;
  display_name: string;
  context_length: number;
  context_label: string;
  max_completion_tokens: number | null;
  supports_thinking: boolean;
  thinking_capability?: ThinkingCapability;
  supports_tools: boolean;
  input_modalities?: string[];
}
