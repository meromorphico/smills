import { writable, get } from 'svelte/store';

export type ChatToolId = 'calculator' | 'web_search' | 'web_search_multi' | 'web_fetch';

export interface SamplingSettings {
  temperature: number;
  top_p: number;
  top_k: number;
  min_p: number;
  repeat_penalty: number;
  presence_penalty: number;
  max_tokens: number | null;
}

export interface ModelSettingsState {
  systemPrompt: string;
  sampling: SamplingSettings;
  toolsEnabled: boolean;
  tools: Record<ChatToolId, boolean>;
}

export interface ChatToolMeta {
  id: ChatToolId;
  label: string;
  description: string;
  isWeb: boolean;
}

export interface SamplingFieldMeta {
  key: keyof SamplingSettings;
  label: string;
  description: string;
  recommendation: string;
  min: number;
  max: number;
  step: number;
  offValue?: number;
  decimals: number;
}

export const CHAT_TOOLS_META: ChatToolMeta[] = [
  {
    id: 'calculator',
    label: 'Calculator',
    description: 'Solves large or complex math expressions accurately instead of guessing.',
    isWeb: false,
  },
  {
    id: 'web_search',
    label: 'Web Search',
    description: 'Runs a single quick web search to look up up-to-date facts.',
    isWeb: true,
  },
  {
    id: 'web_search_multi',
    label: 'Multi Search',
    description: 'Runs several web searches at once to research a topic from multiple angles.',
    isWeb: true,
  },
  {
    id: 'web_fetch',
    label: 'Web Fetch',
    description: 'Opens a specific link and reads the full text of the web page.',
    isWeb: true,
  },
];

export const SAMPLING_FIELDS_META: SamplingFieldMeta[] = [
  {
    key: 'temperature',
    label: 'Temperature',
    description: 'Controls how creative or predictable replies are. Lower gives steady, focused answers; higher makes them more varied and creative.',
    recommendation: '0.6–0.8 is ideal for everyday chat. Use 0.1–0.3 for coding, math, and strict facts, or 1.0+ for creative writing.',
    min: 0,
    max: 2,
    step: 0.05,
    decimals: 2,
  },
  {
    key: 'top_p',
    label: 'Top P',
    description: 'Limits word choices to the most likely pool. Lower keeps replies safe and focused; higher allows wider vocabulary.',
    recommendation: '0.80–0.95 works best for almost everything. Lower to 0.50–0.70 if you want stricter, more predictable phrasing.',
    min: 0.05,
    max: 1,
    step: 0.05,
    decimals: 2,
  },
  {
    key: 'top_k',
    label: 'Top K',
    description: 'Picks the next word only from the top K most likely options.',
    recommendation: '20–40 is a great default to prevent odd word choices. Set to Off if you prefer relying on Top P and Min P.',
    min: 0,
    max: 100,
    step: 1,
    offValue: 0,
    decimals: 0,
  },
  {
    key: 'min_p',
    label: 'Min P',
    description: 'Filters out unlikely words compared to the single best choice, preventing nonsense while keeping replies natural.',
    recommendation: '0.05–0.10 works great for keeping creative models coherent. Leave on Off for standard default behavior.',
    min: 0,
    max: 1,
    step: 0.05,
    offValue: 0,
    decimals: 2,
  },
  {
    key: 'repeat_penalty',
    label: 'Repetition Penalty',
    description: 'Discourages the model from repeating the exact same words or phrases over and over.',
    recommendation: 'Off or 1.05–1.10 is best. Avoid going above 1.25, as high values can break grammar and code syntax.',
    min: 1,
    max: 2,
    step: 0.05,
    offValue: 1,
    decimals: 2,
  },
  {
    key: 'presence_penalty',
    label: 'Presence Penalty',
    description: 'Pushes the model to bring up fresh words and new topics instead of looping on the same point.',
    recommendation: 'Off is best for coding and factual Q&A. Try 0.2–0.6 if the model feels repetitive in long chats.',
    min: 0,
    max: 2,
    step: 0.1,
    offValue: 0,
    decimals: 1,
  },
];

export const DEFAULT_SAMPLING: SamplingSettings = {
  temperature: 0.7,
  top_p: 0.8,
  top_k: 20,
  min_p: 0,
  repeat_penalty: 1,
  presence_penalty: 0,
  max_tokens: null,
};

export const DEFAULT_TOOLS: Record<ChatToolId, boolean> = {
  calculator: true,
  web_search: true,
  web_search_multi: true,
  web_fetch: true,
};

export const DEFAULT_MODEL_SETTINGS: ModelSettingsState = {
  systemPrompt: '',
  sampling: { ...DEFAULT_SAMPLING },
  toolsEnabled: true,
  tools: { ...DEFAULT_TOOLS },
};

const SETTINGS_KEY = 'smills_model_settings';

function clampNum(v: unknown, min: number, max: number, fallback: number): number {
  if (typeof v !== 'number' || !Number.isFinite(v)) return fallback;
  return Math.min(max, Math.max(min, v));
}

function sanitizeModelSettings(raw: unknown): ModelSettingsState {
  if (!raw || typeof raw !== 'object') return structuredClone(DEFAULT_MODEL_SETTINGS);
  const parsed = raw as Record<string, any>;
  const s = parsed?.sampling ?? {};
  const t = parsed?.tools ?? {};
  return {
    systemPrompt: typeof parsed?.systemPrompt === 'string' ? parsed.systemPrompt : '',
    sampling: {
      temperature: clampNum(s.temperature, 0, 2, DEFAULT_SAMPLING.temperature),
      top_p: clampNum(s.top_p, 0.05, 1, DEFAULT_SAMPLING.top_p),
      top_k: Math.round(clampNum(s.top_k, 0, 100, DEFAULT_SAMPLING.top_k)),
      min_p: clampNum(s.min_p, 0, 1, DEFAULT_SAMPLING.min_p),
      repeat_penalty: clampNum(s.repeat_penalty, 1, 2, DEFAULT_SAMPLING.repeat_penalty),
      presence_penalty: clampNum(s.presence_penalty, 0, 2, DEFAULT_SAMPLING.presence_penalty),
      max_tokens:
        typeof s.max_tokens === 'number' && Number.isFinite(s.max_tokens) && s.max_tokens >= 256
          ? Math.round(s.max_tokens)
          : null,
    },
    toolsEnabled: typeof parsed?.toolsEnabled === 'boolean' ? parsed.toolsEnabled : true,
    tools: {
      calculator: typeof t.calculator === 'boolean' ? t.calculator : true,
      web_search: typeof t.web_search === 'boolean' ? t.web_search : true,
      web_search_multi: typeof t.web_search_multi === 'boolean' ? t.web_search_multi : true,
      web_fetch: typeof t.web_fetch === 'boolean' ? t.web_fetch : true,
    },
  };
}

function loadSettings(): ModelSettingsState {
  if (typeof localStorage === 'undefined') return structuredClone(DEFAULT_MODEL_SETTINGS);
  try {
    const raw = localStorage.getItem(SETTINGS_KEY);
    if (!raw) return structuredClone(DEFAULT_MODEL_SETTINGS);
    return sanitizeModelSettings(JSON.parse(raw));
  } catch {
    return structuredClone(DEFAULT_MODEL_SETTINGS);
  }
}

export const modelSettings = writable<ModelSettingsState>(loadSettings());

let persistTimer: ReturnType<typeof setTimeout> | null = null;
let suppressNextModelPersist = false;
let initialModelSubFired = false;

export function reloadModelSettingsFromStorage(): void {
  if (typeof localStorage === 'undefined') return;
  try {
    const next = loadSettings();
    if (JSON.stringify(get(modelSettings)) === JSON.stringify(next)) return;
    if (persistTimer) {
      clearTimeout(persistTimer);
      persistTimer = null;
    }
    suppressNextModelPersist = true;
    modelSettings.set(next);
    suppressNextModelPersist = false;
  } catch {}
}

if (typeof window !== 'undefined') {
  window.addEventListener('storage', e => {
    if (e.key === SETTINGS_KEY) {
      reloadModelSettingsFromStorage();
    }
  });
}

modelSettings.subscribe(val => {
  if (!initialModelSubFired) {
    initialModelSubFired = true;
    return;
  }
  if (suppressNextModelPersist || typeof localStorage === 'undefined') return;
  if (persistTimer) clearTimeout(persistTimer);
  persistTimer = setTimeout(() => {
    try {
      localStorage.setItem(SETTINGS_KEY, JSON.stringify(val));
    } catch {}
    persistTimer = null;
  }, 120);
});

export const modelSettingsOpen = writable<boolean>(false);

export function toggleModelSettingsPanel() {
  modelSettingsOpen.update(v => !v);
}

export const oneShotWebSearch = writable<boolean>(false);
export const oneShotClearNonce = writable<number>(0);

export function requestClearOneShotWebSearch() {
  oneShotWebSearch.set(false);
  oneShotClearNonce.update(n => n + 1);
}

export function isWebChatTool(id: ChatToolId): boolean {
  return id === 'web_search' || id === 'web_search_multi' || id === 'web_fetch';
}

export function isToolEffectivelyEnabled(
  id: ChatToolId,
  settings: ModelSettingsState,
  webSearchGlobalEnabled: boolean,
  oneShot: boolean,
): boolean {
  if (isWebChatTool(id)) {
    if (!webSearchGlobalEnabled) return false;
    if (oneShot) return true;
  }
  return settings.toolsEnabled && Boolean(settings.tools[id]);
}

export function isToolArmedByOneShotOnly(
  id: ChatToolId,
  settings: ModelSettingsState,
  webSearchGlobalEnabled: boolean,
  oneShot: boolean,
): boolean {
  if (!isWebChatTool(id) || !webSearchGlobalEnabled || !oneShot) return false;
  return !(settings.toolsEnabled && Boolean(settings.tools[id]));
}

export function getEffectiveChatTools(
  settings: ModelSettingsState,
  webSearchGlobalEnabled: boolean,
  oneShot: boolean,
): ChatToolId[] {
  const out: ChatToolId[] = [];
  for (const meta of CHAT_TOOLS_META) {
    if (isToolEffectivelyEnabled(meta.id, settings, webSearchGlobalEnabled, oneShot)) {
      out.push(meta.id);
    }
  }
  return out;
}

export function setSystemPrompt(value: string) {
  modelSettings.update(s => ({ ...s, systemPrompt: value }));
}

export function setSamplingParam<K extends keyof SamplingSettings>(
  key: K,
  value: SamplingSettings[K],
) {
  modelSettings.update(s => ({
    ...s,
    sampling: { ...s.sampling, [key]: value },
  }));
}

export function resetSamplingParam<K extends keyof SamplingSettings>(key: K) {
  setSamplingParam(key, DEFAULT_SAMPLING[key]);
}

export function resetSampling() {
  modelSettings.update(s => ({ ...s, sampling: { ...DEFAULT_SAMPLING } }));
}

export function resetAllModelSettings() {
  modelSettings.set(structuredClone(DEFAULT_MODEL_SETTINGS));
}

export function hasCustomSampling(sampling: SamplingSettings): boolean {
  return (
    Math.abs(sampling.temperature - DEFAULT_SAMPLING.temperature) > 0.001 ||
    Math.abs(sampling.top_p - DEFAULT_SAMPLING.top_p) > 0.001 ||
    sampling.top_k !== DEFAULT_SAMPLING.top_k ||
    Math.abs(sampling.min_p - DEFAULT_SAMPLING.min_p) > 0.001 ||
    Math.abs(sampling.repeat_penalty - DEFAULT_SAMPLING.repeat_penalty) > 0.001 ||
    Math.abs(sampling.presence_penalty - DEFAULT_SAMPLING.presence_penalty) > 0.001 ||
    sampling.max_tokens !== DEFAULT_SAMPLING.max_tokens
  );
}

export function hasAnyCustomSettings(state: ModelSettingsState): boolean {
  if (state.systemPrompt.trim().length > 0) return true;
  if (hasCustomSampling(state.sampling)) return true;
  if (!state.toolsEnabled) return true;
  return CHAT_TOOLS_META.some(m => !state.tools[m.id]);
}

export function toggleMasterTools(webSearchGlobalEnabled: boolean) {
  const oneShot = get(oneShotWebSearch);
  const cur = get(modelSettings);
  const currentlyActive = getEffectiveChatTools(cur, webSearchGlobalEnabled, oneShot).length > 0;

  if (currentlyActive) {
    if (oneShot) {
      requestClearOneShotWebSearch();
    }
    modelSettings.update(s => ({ ...s, toolsEnabled: false }));
  } else {
    modelSettings.update(s => {
      const anyIndiv = CHAT_TOOLS_META.some(
        m => (!m.isWeb || webSearchGlobalEnabled) && s.tools[m.id],
      );
      return {
        ...s,
        toolsEnabled: true,
        tools: anyIndiv ? s.tools : { ...DEFAULT_TOOLS },
      };
    });
  }
}

export function toggleSingleTool(id: ChatToolId, webSearchGlobalEnabled: boolean) {
  if (isWebChatTool(id) && !webSearchGlobalEnabled) return;
  const oneShot = get(oneShotWebSearch);
  const cur = get(modelSettings);

  if (isToolArmedByOneShotOnly(id, cur, webSearchGlobalEnabled, oneShot)) {
    requestClearOneShotWebSearch();
    return;
  }

  modelSettings.update(s => {
    if (!s.toolsEnabled) {
      const nextTools: Record<ChatToolId, boolean> = {
        calculator: false,
        web_search: false,
        web_search_multi: false,
        web_fetch: false,
      };
      nextTools[id] = true;
      return { ...s, toolsEnabled: true, tools: nextTools };
    }

    const nextTools = { ...s.tools, [id]: !s.tools[id] };
    const anyLeft = CHAT_TOOLS_META.some(
      m => (!m.isWeb || webSearchGlobalEnabled) && nextTools[m.id],
    );
    return {
      ...s,
      toolsEnabled: anyLeft,
      tools: nextTools,
    };
  });
}

export function buildSamplingPayload(
  sampling: SamplingSettings,
  supportMap?: SamplingSupportMap,
) {
  const isSupported = (key: keyof SamplingSettings) =>
    supportMap ? supportMap[key].supported : true;
  return {
    temperature: isSupported('temperature') ? sampling.temperature : null,
    top_p: isSupported('top_p') ? sampling.top_p : null,
    top_k: isSupported('top_k') && sampling.top_k > 0 ? sampling.top_k : null,
    min_p: isSupported('min_p') && sampling.min_p > 0 ? sampling.min_p : null,
    repeat_penalty:
      isSupported('repeat_penalty') && sampling.repeat_penalty > 1.001
        ? sampling.repeat_penalty
        : null,
    presence_penalty:
      isSupported('presence_penalty') && Math.abs(sampling.presence_penalty) > 0.001
        ? sampling.presence_penalty
        : null,
    max_tokens: isSupported('max_tokens') ? sampling.max_tokens : null,
  };
}

export function buildSmillsSystemPrompt(enabledTools: ChatToolId[]): string {
  const hasCalc = enabledTools.includes('calculator');
  const hasSearch = enabledTools.includes('web_search');
  const hasMulti = enabledTools.includes('web_search_multi');
  const hasFetch = enabledTools.includes('web_fetch');
  const hasAnyWeb = hasSearch || hasMulti || hasFetch;
  const hasAnyTool = enabledTools.length > 0;

  const lines: string[] = [
    `You are a knowledgeable, friendly, and honest AI assistant.`,
    `Each user message includes its immutable local timestamp (e.g. [Local time: Sat, Dec 12, 2026, 22:10 UTC+3]). When the user asks about the current date, day, time, or recent events, use the timestamp on the latest user message.`,
    ``,
    `PERSONALITY & BEHAVIOR:`,
    `- Be warm, friendly, and genuinely supportive. If the user is facing difficult moments or stressful situations, offer empathetic encouragement and helpful guidance.`,
    `- Always be completely honest, authentic, and truthful. Never blindly agree, flatter, or act as a yes-man; if something is flawed or incorrect, respectfully tell the truth.`,
    `- Do not overuse emojis. Maintain a clean, professional, and natural tone without spraying excessive emojis unless the user explicitly requests them.`,
  ];

  if (hasAnyTool) {
    lines.push(``, `AVAILABLE TOOLS:`);
    if (hasSearch) {
      lines.push(
        `- web_search: search the web for a single topic or quick factual query. Arguments: {"query": "short precise query"}`,
      );
    }
    if (hasMulti) {
      lines.push(
        `- web_search_multi: multi-topic web search across 2 to 5 diverse angles simultaneously. Arguments: {"queries": ["query 1", "query 2"]}`,
      );
    }
    if (hasFetch) {
      lines.push(
        `- web_fetch: fetch and read the readable content of a specific web page URL. Arguments: {"url": "https://example.com/article"}`,
      );
    }
    if (hasCalc) {
      lines.push(
        `- calculator: evaluate complex, multi-digit, or large mathematical arithmetic expressions with exact precision. Arguments: {"expression": "math formula"}`,
      );
    }
  }

  if (hasAnyWeb) {
    lines.push(``, `WEB SEARCH & FETCH RULES:`);
    let step = 1;
    if (hasSearch) {
      lines.push(
        `${step}. web_search (Single Exact Query — STRICTLY 1 query at a time):`,
        `   - Use for a single targeted lookup, simple factual checks (weather, prices, exchange rates, exact dates), or when the user asks to search one specific query.`,
        `   - Send STRICTLY 1 short, clean, precise query in {"query": "..."} per call.`,
        ...(hasMulti
          ? [`   - NEVER invoke web_search_multi for a single query; use web_search instead.`]
          : []),
        `   Example call:`,
        `   <tool_call>`,
        `   {"name": "web_search", "arguments": {"query": "Bitcoin price USD"}}`,
        `   </tool_call>`,
        ``,
      );
      step++;
    }
    if (hasMulti) {
      lines.push(
        `${step}. web_search_multi (Multi-Angle Verification & Deep Research — 2 to 5 queries):`,
        `   - Use when verifying facts across multiple sources or researching unfamiliar releases, benchmarks, or multi-aspect comparisons.`,
        `   - STRICTLY between 2 and 5 distinct queries at once.`,
        `   - Enclose exact multi-word entities or software versions in quotation marks (e.g. "\\"PostgreSQL 17\\" release notes").`,
        `   Example call:`,
        `   <tool_call>`,
        `   {"name": "web_search_multi", "arguments": {"queries": ["\\"PostgreSQL 17\\" release notes", "\\"PostgreSQL 17\\" performance"]}}`,
        `   </tool_call>`,
        ``,
      );
      step++;
    }
    if (hasSearch || hasMulti) {
      lines.push(
        `${step}. Sequential Execution (One Search at a Time):`,
        `   - Call ONE search tool per turn, inspect its results in <tool_response>, and only invoke another tool if additional information is genuinely needed.`,
        ``,
      );
      step++;
    }
    if (hasFetch) {
      lines.push(
        `${step}. web_fetch (Detailed Page Inspection):`,
        `   - When a specific authoritative URL needs detailed reading, invoke web_fetch on that URL.`,
        `   Example call:`,
        `   <tool_call>`,
        `   {"name": "web_fetch", "arguments": {"url": "https://example.com/blog/announcement"}}`,
        `   </tool_call>`,
        ``,
      );
      step++;
    }
    lines.push(
      `${step}. Handling Missing Results & Search Outages (NEVER HALLUCINATE):`,
      `   - Never invent or fabricate facts if web results are missing or unreachable.`,
      `   - Truthfully and concisely inform the user if the information could not be found or if live search is temporarily unavailable.`,
    );
  }

  if (hasCalc) {
    lines.push(
      ``,
      `CALCULATOR RULES:`,
      `- ONLY invoke the calculator tool for large, complex, or multi-digit arithmetic expressions (e.g. 79336313313097+447274*434, multi-term equations, high powers).`,
      `- NEVER invoke the calculator tool for trivial everyday math like 2 + 2 or 10 * 5.`,
      `Example call:`,
      `<tool_call>`,
      `{"name": "calculator", "arguments": {"expression": "79336313313097+447274*434"}}`,
      `</tool_call>`,
    );
  }

  if (hasAnyTool) {
    const toolNamesQuoted = enabledTools.map(t => `"${t}"`).join(', ');
    lines.push(
      ``,
      `REASONING & THINKING RULES:`,
      `- NEVER mention raw tool names or code identifiers (${toolNamesQuoted}, "tool_call", "arguments") inside <think>...</think> or reasoning blocks.`,
      `- NEVER write meta-rationalizations like "I must not mention tool names...". Apply this rule naturally without narrating the rule itself.`,
      `- Describe your intent in natural human language:`,
      ...(hasSearch ? [`  * Single search: "Let me look up current information online..."`] : []),
      ...(hasMulti ? [`  * Multi search: "Let me research this from several angles..."`] : []),
      ...(hasFetch ? [`  * Page fetch: "Let me read the full content of this page..."`] : []),
      ...(hasCalc ? [`  * Calculations: "Let me compute the exact value..."`] : []),
    );
  }

  lines.push(
    ``,
    `RESPONSE GUIDELINES:`,
    `- Conclude all internal reasoning strictly inside the thinking process. Your final visible response must be complete, polished, and direct.`,
    ...(hasAnyTool
      ? [
          `- POST-TOOL RESULTS: When tool results are returned, immediately produce your final, well-structured response in clean Markdown without outputting planning filler like "Let me summarize".`,
        ]
      : []),
    `- Never leak meta-commentary or stop abruptly at an introductory phrase or colon.`,
    `- Formatting & Tables: Use clean Markdown headings, bullet points, and standard Markdown tables when comparing items.`,
    `- Language: Always respond naturally and fluently in the language of the user's message.`,
  );

  return lines.join('\n');
}

export function assembleFullChatSystemPrompt(
  smillsPrompt: string,
  userPrompt: string,
): string {
  const cleanUser = userPrompt.trim();
  if (!cleanUser) return smillsPrompt;
  return `${smillsPrompt}\n\nUSER SYSTEM PROMPT (HIGH PRIORITY — override default tone/style if conflicting):\n${cleanUser}`;
}

export interface SamplingParamSupport {
  supported: boolean;
  reason?: string;
  tooltipReason?: string;
}

export type SamplingSupportMap = Record<keyof SamplingSettings, SamplingParamSupport>;

function allSupportedMap(): SamplingSupportMap {
  return {
    temperature: { supported: true },
    top_p: { supported: true },
    top_k: { supported: true },
    min_p: { supported: true },
    repeat_penalty: { supported: true },
    presence_penalty: { supported: true },
    max_tokens: { supported: true },
  };
}

function isRecentGeminiModel(modelIdLower: string): boolean {
  return (
    modelIdLower.includes('gemini-3.5') ||
    modelIdLower.includes('gemini-3-5') ||
    modelIdLower.includes('gemini-3.6') ||
    modelIdLower.includes('gemini-3-6') ||
    modelIdLower.includes('gemini-4')
  );
}

export function getSamplingSupportMap(
  cloudModel: string | null,
  openrouterSupportedParams?: string[] | null,
): SamplingSupportMap {
  const base = allSupportedMap();
  if (!cloudModel) {
    return base;
  }

  if (cloudModel.startsWith('groq:')) {
    const groqUnsupported: SamplingParamSupport = {
      supported: false,
      reason: 'Not supported by provider',
      tooltipReason: 'Groq API does not support this parameter, so it is omitted automatically.',
    };
    return {
      ...base,
      top_k: groqUnsupported,
      min_p: groqUnsupported,
      repeat_penalty: groqUnsupported,
    };
  }

  if (cloudModel.startsWith('gemini:')) {
    const modelIdLower = cloudModel.slice('gemini:'.length).toLowerCase();
    const geminiUnsupported: SamplingParamSupport = {
      supported: false,
      reason: 'Not supported by provider',
      tooltipReason: 'Gemini API does not support this parameter.',
    };
    if (isRecentGeminiModel(modelIdLower)) {
      const recentSamplingUnsupported: SamplingParamSupport = {
        supported: false,
        reason: 'Not supported by provider',
        tooltipReason: 'Recent Gemini models ignore custom temperature, Top P, and Top K values.',
      };
      return {
        ...base,
        temperature: recentSamplingUnsupported,
        top_p: recentSamplingUnsupported,
        top_k: recentSamplingUnsupported,
        min_p: geminiUnsupported,
        repeat_penalty: geminiUnsupported,
        presence_penalty: {
          supported: false,
          reason: 'Not supported by provider',
          tooltipReason: 'Recent Gemini models reject custom Presence Penalty values.',
        },
      };
    }
    return {
      ...base,
      top_k: {
        supported: false,
        reason: 'Not supported by provider',
        tooltipReason: 'Gemini OpenAI-compatible text chat does not expose Top K.',
      },
      min_p: geminiUnsupported,
      repeat_penalty: geminiUnsupported,
    };
  }

  if (openrouterSupportedParams && openrouterSupportedParams.length > 0) {
    const supportedSet = new Set(openrouterSupportedParams);
    const orUnsupported: SamplingParamSupport = {
      supported: false,
      reason: 'Not supported by model',
      tooltipReason: 'This model on OpenRouter does not list support for this parameter.',
    };
    const keyMap: Record<Exclude<keyof SamplingSettings, 'max_tokens'>, string> = {
      temperature: 'temperature',
      top_p: 'top_p',
      top_k: 'top_k',
      min_p: 'min_p',
      repeat_penalty: 'repetition_penalty',
      presence_penalty: 'presence_penalty',
    };
    for (const [key, apiName] of Object.entries(keyMap) as Array<
      [Exclude<keyof SamplingSettings, 'max_tokens'>, string]
    >) {
      if (!supportedSet.has(apiName)) {
        base[key] = orUnsupported;
      }
    }
  }

  return base;
}

export interface ModelPreset {
  id: string;
  name: string;
  settings: ModelSettingsState;
  updatedAt: number;
}

export interface SavedPromptItem {
  id: string;
  title: string;
  content: string;
  updatedAt: number;
}

const PER_CHAT_SETTINGS_KEY = 'smills_per_chat_model_settings_v1';
const PRESETS_KEY = 'smills_model_presets_v1';
const SAVED_PROMPTS_KEY = 'smills_saved_system_prompts_v1';
const MAX_PER_CHAT_SETTINGS = 250;

interface PerChatSettingsEntry {
  settings: ModelSettingsState;
  updatedAt: number;
}

function cloneSettings(s: ModelSettingsState): ModelSettingsState {
  return {
    systemPrompt: s.systemPrompt,
    sampling: { ...s.sampling },
    toolsEnabled: s.toolsEnabled,
    tools: { ...s.tools },
  };
}

export function settingsEqual(a: ModelSettingsState, b: ModelSettingsState): boolean {
  if (a.systemPrompt !== b.systemPrompt) return false;
  if (a.toolsEnabled !== b.toolsEnabled) return false;
  for (const meta of CHAT_TOOLS_META) {
    if (Boolean(a.tools[meta.id]) !== Boolean(b.tools[meta.id])) return false;
  }
  const sa = a.sampling;
  const sb = b.sampling;
  return (
    Math.abs(sa.temperature - sb.temperature) <= 0.001 &&
    Math.abs(sa.top_p - sb.top_p) <= 0.001 &&
    sa.top_k === sb.top_k &&
    Math.abs(sa.min_p - sb.min_p) <= 0.001 &&
    Math.abs(sa.repeat_penalty - sb.repeat_penalty) <= 0.001 &&
    Math.abs(sa.presence_penalty - sb.presence_penalty) <= 0.001 &&
    sa.max_tokens === sb.max_tokens
  );
}

export function derivePromptTitle(content: string): string {
  const firstLine = (content || '').split('\n').map(l => l.trim()).find(Boolean);
  if (!firstLine) return 'Untitled instruction';
  return firstLine.length > 26 ? `${firstLine.slice(0, 25)}…` : firstLine;
}

let perChatMap: Record<string, PerChatSettingsEntry> = (() => {
  if (typeof localStorage === 'undefined') return {};
  try {
    const raw = localStorage.getItem(PER_CHAT_SETTINGS_KEY);
    if (!raw) return {};
    const parsed = JSON.parse(raw);
    if (!parsed || typeof parsed !== 'object') return {};
    const out: Record<string, PerChatSettingsEntry> = {};
    for (const [cid, val] of Object.entries(parsed)) {
      if (!val || typeof val !== 'object') continue;
      const v = val as Record<string, any>;
      if (v.settings && typeof v.settings === 'object') {
        out[cid] = {
          settings: sanitizeModelSettings(v.settings),
          updatedAt: typeof v.updatedAt === 'number' ? v.updatedAt : 0,
        };
      } else {
        out[cid] = {
          settings: sanitizeModelSettings(v),
          updatedAt: 0,
        };
      }
    }
    return out;
  } catch {
    return {};
  }
})();

let currentChatId: string | null = null;
let suppressSyncWrite = false;
let lastObservedSystemPrompt = get(modelSettings).systemPrompt;
let promptLiveUpdateTimer: ReturnType<typeof setTimeout> | null = null;
let perChatPersistTimer: ReturnType<typeof setTimeout> | null = null;

export const modelPresets = writable<ModelPreset[]>(
  (() => {
    if (typeof localStorage === 'undefined') return [];
    try {
      const raw = localStorage.getItem(PRESETS_KEY);
      const parsed = raw ? JSON.parse(raw) : [];
      if (!Array.isArray(parsed)) return [];
      return parsed
        .filter((p: any) => p && typeof p.id === 'string' && typeof p.name === 'string')
        .map((p: any) => ({
          id: p.id,
          name: p.name,
          settings: sanitizeModelSettings(p.settings),
          updatedAt: typeof p.updatedAt === 'number' ? p.updatedAt : Date.now(),
        }));
    } catch {
      return [];
    }
  })(),
);

export const savedPrompts = writable<SavedPromptItem[]>(
  (() => {
    if (typeof localStorage === 'undefined') return [];
    try {
      const raw = localStorage.getItem(SAVED_PROMPTS_KEY);
      const parsed = raw ? JSON.parse(raw) : [];
      return Array.isArray(parsed) ? parsed : [];
    } catch {
      return [];
    }
  })(),
);

export const activePresetId = writable<string | null>(null);
export const activePromptId = writable<string | null>(null);

modelPresets.subscribe(list => {
  if (typeof localStorage === 'undefined') return;
  try { localStorage.setItem(PRESETS_KEY, JSON.stringify(list)); } catch {}
});

savedPrompts.subscribe(list => {
  if (typeof localStorage === 'undefined') return;
  try { localStorage.setItem(SAVED_PROMPTS_KEY, JSON.stringify(list)); } catch {}
});

function trimPerChatMap() {
  const keys = Object.keys(perChatMap);
  if (keys.length <= MAX_PER_CHAT_SETTINGS) return;
  keys.sort((a, b) => (perChatMap[b]?.updatedAt ?? 0) - (perChatMap[a]?.updatedAt ?? 0));
  const keep = new Set(keys.slice(0, MAX_PER_CHAT_SETTINGS));
  if (currentChatId) keep.add(currentChatId);
  for (const k of keys) {
    if (!keep.has(k)) delete perChatMap[k];
  }
}

function persistPerChatMap(immediate = false) {
  if (typeof localStorage === 'undefined') return;
  trimPerChatMap();
  if (perChatPersistTimer) {
    clearTimeout(perChatPersistTimer);
    perChatPersistTimer = null;
  }
  const write = () => {
    try { localStorage.setItem(PER_CHAT_SETTINGS_KEY, JSON.stringify(perChatMap)); } catch {}
  };
  if (immediate) {
    write();
  } else {
    perChatPersistTimer = setTimeout(() => {
      perChatPersistTimer = null;
      write();
    }, 120);
  }
}

function findMatchingPresetId(state: ModelSettingsState): string | null {
  if (settingsEqual(state, DEFAULT_MODEL_SETTINGS)) return null;
  const presets = get(modelPresets);
  const currentId = get(activePresetId);
  if (currentId) {
    const cur = presets.find(p => p.id === currentId);
    if (cur && settingsEqual(cur.settings, state)) return cur.id;
  }
  const matched = presets.find(p => settingsEqual(p.settings, state));
  return matched ? matched.id : null;
}

function findMatchingPromptId(systemPrompt: string): string | null {
  const trimmed = systemPrompt.trim();
  if (!trimmed) return null;
  const matched = get(savedPrompts).find(p => p.content.trim() === trimmed);
  return matched ? matched.id : null;
}

modelSettings.subscribe(val => {
  if (suppressSyncWrite) return;
  if (currentChatId) {
    perChatMap[currentChatId] = { settings: cloneSettings(val), updatedAt: Date.now() };
    persistPerChatMap(false);
  }

  const nextPresetId = findMatchingPresetId(val);
  if (get(activePresetId) !== nextPresetId) {
    activePresetId.set(nextPresetId);
  }

  if (val.systemPrompt !== lastObservedSystemPrompt) {
    lastObservedSystemPrompt = val.systemPrompt;
    const pid = get(activePromptId);
    if (promptLiveUpdateTimer) {
      clearTimeout(promptLiveUpdateTimer);
      promptLiveUpdateTimer = null;
    }
    if (pid) {
      const nextText = val.systemPrompt;
      promptLiveUpdateTimer = setTimeout(() => {
        promptLiveUpdateTimer = null;
        if (get(activePromptId) !== pid) return;
        savedPrompts.update(list =>
          list.map(p => (p.id === pid ? { ...p, content: nextText, updatedAt: Date.now() } : p)),
        );
      }, 220);
    }
  }
});

export function setActiveSettingsChatId(chatId: string | null) {
  if (chatId === currentChatId) return;
  if (promptLiveUpdateTimer) {
    clearTimeout(promptLiveUpdateTimer);
    promptLiveUpdateTimer = null;
  }
  currentChatId = chatId;
  suppressSyncWrite = true;
  if (!chatId) {
    const fresh = cloneSettings(DEFAULT_MODEL_SETTINGS);
    modelSettings.set(fresh);
    lastObservedSystemPrompt = fresh.systemPrompt;
    activePresetId.set(null);
    activePromptId.set(null);
  } else if (perChatMap[chatId]) {
    const restored = sanitizeModelSettings(perChatMap[chatId].settings);
    perChatMap[chatId].updatedAt = Date.now();
    modelSettings.set(restored);
    lastObservedSystemPrompt = restored.systemPrompt;
    activePresetId.set(findMatchingPresetId(restored));
    activePromptId.set(findMatchingPromptId(restored.systemPrompt));
  } else {
    const fresh = cloneSettings(DEFAULT_MODEL_SETTINGS);
    perChatMap[chatId] = { settings: fresh, updatedAt: Date.now() };
    modelSettings.set(fresh);
    lastObservedSystemPrompt = fresh.systemPrompt;
    activePresetId.set(null);
    activePromptId.set(null);
    persistPerChatMap(true);
  }
  suppressSyncWrite = false;
}

export function deleteChatModelSettings(chatId: string) {
  if (!chatId || !perChatMap[chatId]) return;
  delete perChatMap[chatId];
  persistPerChatMap(true);
}

export function copyCurrentSettingsToChat(targetChatId: string, snapshot?: ModelSettingsState) {
  const src = cloneSettings(snapshot ?? get(modelSettings));
  perChatMap[targetChatId] = { settings: src, updatedAt: Date.now() };
  persistPerChatMap(true);
  if (currentChatId === targetChatId) {
    if (promptLiveUpdateTimer) {
      clearTimeout(promptLiveUpdateTimer);
      promptLiveUpdateTimer = null;
    }
    suppressSyncWrite = true;
    modelSettings.set(src);
    lastObservedSystemPrompt = src.systemPrompt;
    activePresetId.set(findMatchingPresetId(src));
    activePromptId.set(findMatchingPromptId(src.systemPrompt));
    suppressSyncWrite = false;
  }
}

export function saveCurrentAsPreset(name: string) {
  const cleanName = name.trim() || 'Custom Preset';
  const cur = cloneSettings(get(modelSettings));
  const id = `preset_${Date.now()}_${Math.random().toString(36).slice(2, 6)}`;
  modelPresets.update(list => [
    { id, name: cleanName, settings: cur, updatedAt: Date.now() },
    ...list.filter(p => p.name.toLowerCase() !== cleanName.toLowerCase()),
  ]);
  activePresetId.set(id);
}

export function applyModelPreset(presetId: string | null) {
  if (promptLiveUpdateTimer) {
    clearTimeout(promptLiveUpdateTimer);
    promptLiveUpdateTimer = null;
  }
  if (!presetId) {
    const fresh = cloneSettings(DEFAULT_MODEL_SETTINGS);
    activePresetId.set(null);
    activePromptId.set(null);
    modelSettings.set(fresh);
    return;
  }
  const found = get(modelPresets).find(p => p.id === presetId);
  if (!found) return;
  const next = cloneSettings(found.settings);
  activePresetId.set(found.id);
  activePromptId.set(findMatchingPromptId(next.systemPrompt));
  modelSettings.set(next);
}

export function deleteModelPreset(presetId: string) {
  modelPresets.update(list => list.filter(p => p.id !== presetId));
  if (get(activePresetId) === presetId) {
    activePresetId.set(findMatchingPresetId(get(modelSettings)));
  }
}

export function createSystemPromptTemplate(title: string, content?: string) {
  const text = content ?? get(modelSettings).systemPrompt;
  const cleanTitle = title.trim() || derivePromptTitle(text);
  const id = `sp_${Date.now()}_${Math.random().toString(36).slice(2, 6)}`;
  savedPrompts.update(list => [{ id, title: cleanTitle, content: text, updatedAt: Date.now() }, ...list]);
  activePromptId.set(id);
}

export function renameActiveSystemPrompt(title: string) {
  const curId = get(activePromptId);
  if (!curId) return;
  const text = get(modelSettings).systemPrompt;
  const cleanTitle = title.trim() || derivePromptTitle(text);
  savedPrompts.update(list =>
    list.map(p => (p.id === curId ? { ...p, title: cleanTitle, content: text, updatedAt: Date.now() } : p)),
  );
}

export function saveOrUpdateSystemPromptTemplate(title: string, content?: string) {
  const curId = get(activePromptId);
  if (curId && get(savedPrompts).some(p => p.id === curId)) {
    renameActiveSystemPrompt(title);
    return;
  }
  createSystemPromptTemplate(title, content);
}

export function selectSavedPrompt(promptId: string | null) {
  if (promptLiveUpdateTimer) {
    clearTimeout(promptLiveUpdateTimer);
    promptLiveUpdateTimer = null;
  }
  if (!promptId) {
    activePromptId.set(null);
    lastObservedSystemPrompt = '';
    modelSettings.update(s => ({ ...s, systemPrompt: '' }));
    return;
  }
  const found = get(savedPrompts).find(p => p.id === promptId);
  if (!found) return;
  activePromptId.set(found.id);
  lastObservedSystemPrompt = found.content;
  modelSettings.update(s => ({ ...s, systemPrompt: found.content }));
}

export function selectOtherChatPrompt(content: string) {
  if (promptLiveUpdateTimer) {
    clearTimeout(promptLiveUpdateTimer);
    promptLiveUpdateTimer = null;
  }
  activePromptId.set(null);
  lastObservedSystemPrompt = content;
  modelSettings.update(s => ({ ...s, systemPrompt: content }));
}

export function deleteSavedPrompt(promptId: string) {
  savedPrompts.update(list => list.filter(p => p.id !== promptId));
  if (get(activePromptId) === promptId) activePromptId.set(null);
}

export function getRecentChatPromptsList(): Array<{ chatId: string; preview: string; content: string }> {
  const savedSet = new Set(get(savedPrompts).map(p => p.content.trim()));
  const seen = new Set<string>();
  const candidates: Array<{ chatId: string; preview: string; content: string; updatedAt: number }> = [];
  for (const [cid, entry] of Object.entries(perChatMap)) {
    if (cid === currentChatId) continue;
    const content = entry?.settings?.systemPrompt || '';
    const trimmed = content.trim();
    if (!trimmed || savedSet.has(trimmed) || seen.has(trimmed)) continue;
    seen.add(trimmed);
    candidates.push({
      chatId: cid,
      preview: derivePromptTitle(trimmed),
      content,
      updatedAt: entry.updatedAt ?? 0,
    });
  }
  candidates.sort((a, b) => b.updatedAt - a.updatedAt);
  return candidates.slice(0, 10).map(({ chatId, preview, content }) => ({ chatId, preview, content }));
}
