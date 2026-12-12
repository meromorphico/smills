

export type ViewName = 'chat' | 'code' | 'hub' | 'api' | 'settings';

export interface ThinkingBlock {
  id: string;
  content: string;
  startedAt: number;
  durationMs?: number;
  isStreaming?: boolean;
}

export type AttachmentKind = 'image' | 'video' | 'audio' | 'pdf' | 'text';

export interface ChatAttachmentChunk {
  id: number;
  source: string;
  content: string;
  start_char: number;
  end_char: number;
}

export interface ChatAttachment {
  id: string;
  name: string;
  ext: string;
  mime: string;
  kind: AttachmentKind;
  sizeBytes: number;
  sizeLabel: string;
  storagePath?: string;
  previewUrl?: string;
  textContent?: string;
  lineCount?: number;
  chunks?: ChatAttachmentChunk[];
}

export interface ChatMessage {
  id: string;
  role: 'user' | 'assistant' | 'system';
  content: string;

  attachments?: ChatAttachment[];

  searchRanges?: Array<{ start: number; end: number }>;

  reasoning?: string;

  thinkingBlocks?: ThinkingBlock[];
  timestamp: number;
  stats?: RealStats;
  isStreaming?: boolean;

  wasStopped?: boolean;

  sources?: string[];

  webSearches?: WebSearchRun[];

  webFetches?: WebFetchRun[];

  fileWrites?: FileWriteRun[];

  calculators?: CalculatorRun[];

  reasoning_details?: any[];

  attempts?: Array<{ content: string; reasoning?: string; thinkingBlocks?: ThinkingBlock[]; reasoning_details?: any[]; webSearches?: WebSearchRun[]; webFetches?: WebFetchRun[]; fileWrites?: FileWriteRun[]; calculators?: CalculatorRun[]; stats?: RealStats; timestamp: number; wasStopped?: boolean }>;
  attemptIndex?: number;

  userVersions?: Array<{ content: string; attachments?: ChatAttachment[]; timestamp: number; attempt: number }>;
  userVersionIndex?: number;
}


export interface WebSource {
  title: string;
  url: string;
  snippet: string;
  date?: string | null;
}


export interface WebSearchSubResult {
  query: string;
  results: WebSource[];
  count: number;
}


export interface WebSearchRun {
  id: string;
  query: string;
  queries?: string[];
  subResults?: WebSearchSubResult[];
  results: WebSource[];
  status: 'searching' | 'done' | 'error';
  error?: string;
  startedAt: number;
  finishedAt?: number;
  textBefore?: string;
}


export interface WebFetchRun {
  id: string;
  url: string;
  displayUrl: string;
  status: 'fetching' | 'done' | 'error';
  content?: string;
  error?: string;
  startedAt: number;
  finishedAt?: number;
  textBefore?: string;
}


export interface FileWriteRun {
  id: string;
  path: string;
  fileName: string;
  status: 'writing' | 'done' | 'error';
  content?: string;
  linesAdded?: number;
  error?: string;
  startedAt: number;
  finishedAt?: number;
  textBefore?: string;
}


export interface CalculatorRun {
  id: string;
  expression: string;
  result?: string;
  status: 'calculating' | 'done' | 'error';
  error?: string;
  startedAt: number;
  finishedAt?: number;
  textBefore?: string;
}


export interface RealStats {
  model_name: string;
  total_time_ms: number;
  prompt_tokens: number;
  completion_tokens: number;
  tokens_per_sec: number;
  ttft_ms?: number;
  generation_ms?: number;
  reasoning_tokens?: number;
  total_tokens?: number;
  cached_tokens?: number;
  cache_write_tokens?: number;
  cost_usd?: number | null;
  last_round_prompt_tokens?: number;
  last_round_cached_tokens?: number;
  last_round_tool_output_tokens?: number;
}

export interface GpuDeviceInfo {
  index: number;
  name: string;
  vram_mb: number;
  backend: string;
  compute_cap?: number | null;
  cuda_driver_version?: number | null;
  is_integrated: boolean;
}

export interface HardwareInfo {
  cpu_name: string;
  cpu_cores: number;
  cpu_frequency_mhz: number;
  cpu_arch?: string;
  cpu_features?: string[];
  total_ram_mb: number;
  used_ram_mb: number;
  available_ram_mb: number;
  os_name: string;
  os_version: string;
  gpu_name: string;
  gpu_vram_mb: number;
  gpu_backend?: string;
  has_usable_gpu?: boolean;
  compute_cap?: number | null;
  cuda_driver_version?: number | null;
  gpus?: GpuDeviceInfo[];
  total_gpu_vram_mb?: number;
  disk_total_gb?: number;
  disk_used_gb?: number;
  disk_free_gb?: number;
  disk_mount?: string;
}


export type ModelHubProvider = 'huggingface' | 'modelscope';
export type ModelScopeBaseUrl = 'https://www.modelscope.ai' | 'https://modelscope.cn';

export interface HfModel {
  id: string;
  author: string;

  avatar_url: string | null;
  likes: number;
  downloads: number;
  last_modified: string;

  params_total: number | null;
  source?: ModelHubProvider;
  is_official?: boolean;
  default_branch?: string;
  web_url?: string;
}


export interface HfModelDetails {
  id: string;
  author: string;
  params_total: number | null;
  architecture: string | null;
  context_length: number | null;
  downloads: number;
  likes: number;
  source?: ModelHubProvider;
  default_branch?: string;
  web_url?: string;
  avatar_url?: string | null;
}


export interface HfQuant {
  label: string;
  size: number;
  parts: string[];
  revision?: string | null;
  part_hashes?: Record<string, string>;
  part_sizes?: Record<string, number>;
  incomplete?: boolean;
}


export type CodeStepKind =
  | 'reasoning'
  | 'read'
  | 'write'
  | 'edit'
  | 'command'
  | 'terminal_group'
  | 'activity'
  | 'list_dir'
  | 'search'
  | 'commentary'
  | 'question'
  | 'subagent'
  | 'flock';

export interface DiffEntry {
  kind: 'context' | 'del' | 'add';
  old_line?: number | null;
  new_line?: number | null;
  text: string;
}

export interface TodoItem {
  id: string;
  content: string;
  status: 'pending' | 'in_progress' | 'paused' | 'completed' | 'skipped';
}

export interface CodeStep {
  id: string;
  kind: CodeStepKind;
  title: string;
  description?: string;
  fileName?: string;
  fileDir?: string;
  linesDelta?: number;
  liveLines?: number;
  linesAdded?: number;
  linesRemoved?: number;
  startLine?: number;
  diffEntries?: DiffEntry[];
  todos?: TodoItem[];
  query?: string;
  detail?: string;
  content?: string;
  fileContent?: string;
  commandCount?: number;
  subCommands?: Array<{
    id: string;
    command: string;
    content: string;
    status: 'running' | 'done' | 'error';
    durationMs?: number;
  }>;
  status: 'running' | 'done' | 'error';
  error?: string;
  durationMs?: number;
  timestamp: number;
  questionText?: string;
  answerText?: string;
  questionSkipped?: boolean;
  subagentId?: string;
  subagentName?: string;
  subagentSlug?: string;
  subagentAction?: 'spawn' | 'message' | 'close';
  subagentStatus?: 'running' | 'idle' | 'completed' | 'error';
}

export type SubagentAccess = 'read_only' | 'full';
export type SubagentStatus = 'running' | 'idle' | 'completed' | 'error';

export interface SubagentSummary {
  id: string;
  name: string;
  slug: string;
  role?: string | null;
  access: SubagentAccess;
  status: SubagentStatus;
  created_at: number;
  updated_at: number;
  last_response_preview?: string | null;
}

export interface SubagentMessage {
  id: string;
  role: 'parent' | 'user' | 'assistant';
  content: string;
  reasoning?: string;
  steps?: CodeStep[];
  durationSecs?: number;
  stats?: RealStats;
  wasStopped?: boolean;
  timestamp: number;
}

export interface SubagentRecord {
  id: string;
  name: string;
  slug: string;
  role?: string | null;
  access: SubagentAccess;
  status: SubagentStatus;
  createdAt: number;
  updatedAt: number;
  messages: SubagentMessage[];
  isGenerating: boolean;
  activeTurnId: string | null;
  timerSecs: number;
  draftTarget: string;
  draftDisplayed: string;
  isDrafting: boolean;
  isSendingDraft: boolean;
}

export interface AskUserOption {
  label: string;
  description?: string;
}

export interface AskUserRequest {
  id: string;
  request_id: string;
  question: string;
  options: AskUserOption[];
  allow_custom: boolean;
}

export type UserMessageSegment =
  | { type: 'text'; text: string }
  | { type: 'mention'; path: string; name: string }
  | { type: 'quote'; id: string; text: string }
  | { type: 'slash'; id: string; name: string };

export interface CodeMessage {
  id: string;
  role: 'user' | 'assistant';
  content: string;
  segments?: UserMessageSegment[];
  images?: string[];
  attachments?: ChatAttachment[];
  mentionedFiles?: Array<{ path: string; name: string }>;
  quotedExcerpts?: Array<{ id: string; text: string; msgId?: string }>;
  reasoning?: string;
  steps?: CodeStep[];
  todos?: TodoItem[];
  durationSecs?: number;
  stats?: RealStats;
  wasStopped?: boolean;
  timestamp: number;
}

export interface DownloadItem {
  id: number;
  model_id: string;
  file_name: string;
  total: number;
  downloaded: number;
  status: 'running' | 'paused' | 'done' | 'error' | 'cancelled';
  error: string | null;

  speedBps: number;
}

export interface EngineInfo {
  binary_found: boolean;
  binary_path: string | null;
  running: boolean;
  running_model: string | null;
  port: number | null;
  ctx?: number;
}

export interface GgufModel {
  file_name: string;
  size_mb: number;
  modified: string;
  quant: string | null;
  has_mmproj?: boolean;
  author_avatar?: string | null;
  parts_count?: number | null;
}


export interface VramEstimate {
  file_name: string;
  file_mb: number;
  weights_mb: number;
  kv_cache_mb: number;
  overhead_mb: number;
  total_mb: number;
  ctx: number;
  batch: number;
  n_layers: number | null;
  n_embd: number | null;
  heads: string | null;
  metadata_ok: boolean;

  context_length: number | null;
}


export interface LoadOptions {
  ctx: number;
  batch: number;
  gpu_layers: number;
  threads?: number;
  temp?: number;
}


export interface EngineLoadingEvent {
  model: string;
  elapsed_ms: number;
}


export interface StreamTokenEvent {
  delta: string;
  kind: 'content' | 'reasoning';
}


export interface StreamStats {
  id: number;
  model_name: string;
  ttft_ms: number;
  total_time_ms: number;
  prompt_tokens: number;
  completion_tokens: number;
  tokens_per_sec: number;
}

export interface InitReport {
  engine: EngineInfo;
  models: GgufModel[];
  models_dir: string;
  hardware: HardwareInfo;
}

export interface DependencyReport {
  installed: boolean;
  current_version?: string;
  current_build?: number;
  latest_version: string;
  latest_build: number;
  needs_update: boolean;
  recommended_backend: string;
  gpu_name?: string;
  vram_mb: number;
  bin_dir: string;
  release_title?: string;
  release_notes?: string;
  release_date?: string;
  release_url?: string;
}

export interface Conversation {
  id: string;
  title: string;
  messages: ChatMessage[];
  created_at: number;
  updated_at: number;
  pinned?: boolean;
  projectId?: string | null;
}

export interface AppConfig {
  crt_enabled: boolean;
  auto_generate_titles: boolean;
  model_hub_provider?: ModelHubProvider;
  modelscope_base_url?: ModelScopeBaseUrl;
}

export type WebSearchProvider = 'duckduckgo' | 'searxng' | 'tavily' | 'exa' | 'serper' | 'jina';

export interface WebSearchPublicConfig {
  enabled: boolean;
  provider: WebSearchProvider;
  searxng_url: string;
  searxng_has_token: boolean;
  searxng_token_hint: string | null;
  key_hints: Record<string, string>;
}

export interface WebSearchTestResult {
  ok: boolean;
  provider: string;
  count: number;
  latency_ms: number;
  error: string | null;
}
