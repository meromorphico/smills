import type { ThinkingCapability } from '$lib/stores/thinking';

export interface FreeDailyQuota {
  used: number;
  limit: number;
  remaining: number;
}

export interface OpenRouterKeyInfo {
  label: string | null;
  limit: number | null;
  limit_remaining: number | null;
  is_free_tier: boolean | null;
  usage: number | null;
  usage_daily: number | null;
  free_model_daily_requests: FreeDailyQuota | null;
}

export interface OpenRouterAuthStatus {
  connected: boolean;
  key_hint: string | null;
  key_info: OpenRouterKeyInfo | null;
}

export interface OpenRouterModel {
  id: string;
  author: string;
  display_name: string;
  description: string;
  context_length: number;
  context_label: string;
  is_free: boolean;
  prompt_price_per_m: number;
  completion_price_per_m: number;
  pricing_label: string;
  supports_thinking: boolean;
  reasoning_mandatory: boolean;
  reasoning_default_enabled: boolean;
  reasoning_efforts: string[];
  thinking_capability?: ThinkingCapability;
  supports_tools: boolean;
  input_modalities: string[];
  output_modalities: string[];
  max_completion_tokens: number | null;
  supported_parameters?: string[];
}

export type OpenRouterStreamEvent =
  | { type: 'first_token'; ttft_ms: number }
  | { type: 'text_delta'; text: string }
  | { type: 'reasoning_delta'; text: string }
  | { type: 'reasoning_detail'; detail: any }
  | {
      type: 'tool_call_delta';
      index: number;
      id?: string;
      name?: string;
      arguments_delta?: string;
    }
  | {
      type: 'done';
      ttft_ms?: number;
      generation_ms?: number;
      total_ms: number;
      prompt_tokens?: number;
      completion_tokens?: number;
      reasoning_tokens?: number;
      total_tokens?: number;
      tokens_per_sec?: number;
      cost_usd?: number;
      finish_reason?: string;
      reasoning_details: any[];
    }
  | {
      type: 'error';
      code?: number;
      message: string;
      limit_source?: string;
    };
