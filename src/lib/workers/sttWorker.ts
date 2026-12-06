import {
  env,
  AutoTokenizer,
  AutoProcessor,
  WhisperForConditionalGeneration,
  TextStreamer,
  Tensor,
  type PreTrainedTokenizer,
  type Processor,
} from '@huggingface/transformers';

env.allowRemoteModels = true;
env.allowLocalModels = false;
env.useBrowserCache = true;
function configureOrtWasm(ortBaseUrl?: string) {
  if (!env.backends?.onnx?.wasm) return;
  env.backends.onnx.wasm.simd = true;
  if (ortBaseUrl) {
    env.backends.onnx.wasm.wasmPaths = ortBaseUrl.endsWith('/') ? ortBaseUrl : `${ortBaseUrl}/`;
  } else if (typeof self !== 'undefined' && self.location?.origin) {
    env.backends.onnx.wasm.wasmPaths = new URL('/ort/', self.location.origin).href;
  }
  if (typeof self !== 'undefined' && self.crossOriginIsolated === true) {
    const hw = typeof navigator !== 'undefined' ? navigator.hardwareConcurrency || 4 : 4;
    env.backends.onnx.wasm.numThreads = Math.min(4, Math.max(2, Math.floor(hw / 2)));
  }
}
configureOrtWasm();

type WorkerReq =
  | {
      type: 'download';
      modelId: string;
      repoId: string;
      totalHintBytes?: number;
      ortBaseUrl?: string;
    }
  | {
      type: 'cancel-download';
      modelId: string;
    }
  | {
      type: 'load';
      modelId: string;
      repoId: string;
      totalHintBytes?: number;
      ortBaseUrl?: string;
    }
  | {
      type: 'transcribe';
      jobId: string;
      audio: Float32Array;
      isFinal: boolean;
      utteranceId?: number;
    }
  | {
      type: 'session-ended';
    }
  | {
      type: 'unload';
    };

interface LoadedWhisperBundle {
  model: WhisperForConditionalGeneration;
  processor: Processor;
  tokenizer: PreTrainedTokenizer;
  device: 'webgpu' | 'wasm';
}

let model: WhisperForConditionalGeneration | null = null;
let processor: Processor | null = null;
let tokenizer: PreTrainedTokenizer | null = null;
let loadedModelId: string | null = null;
let loadedRepoId: string | null = null;
let loadedDevice: 'webgpu' | 'wasm' = 'wasm';
let idleTimer: ReturnType<typeof setTimeout> | null = null;
let webgpuDisabled = false;
const cancelledDownloads = new Set<string>();
const utteranceLangCache = new Map<number, { lang: string; conf: number }>();

const IDLE_UNLOAD_MS = 90 * 1000;
const WEBGPU_TIMEOUT_MS = 15_000;
const PARTIAL_EMIT_INTERVAL_MS = 60;

async function resolveRuntime(repoId?: string): Promise<{
  device: 'webgpu' | 'wasm';
  dtype: Record<string, string> | string;
}> {
  if (!webgpuDisabled && typeof navigator !== 'undefined' && 'gpu' in navigator && (navigator as any).gpu) {
    try {
      const adapter = await (navigator as any).gpu.requestAdapter();
      if (adapter) {
        const gpuDevice = typeof adapter.requestDevice === 'function' ? await adapter.requestDevice() : null;
        if (gpuDevice || typeof adapter.requestDevice !== 'function') {
          gpuDevice?.destroy?.();
          const isLargeTurbo = Boolean(repoId && repoId.includes('large-v3-turbo'));
          return {
            device: 'webgpu',
            dtype: isLargeTurbo
              ? 'q4f16'
              : { encoder_model: 'fp32', decoder_model_merged: 'q4' },
          };
        }
      }
    } catch {}
  }
  return {
    device: 'wasm',
    dtype: 'q8',
  };
}

let opChain: Promise<void> = Promise.resolve();

function enqueue(fn: () => Promise<void>) {
  opChain = opChain.then(fn, fn);
}

function clearIdleTimer() {
  if (idleTimer !== null) {
    clearTimeout(idleTimer);
    idleTimer = null;
  }
}

async function disposeBundle(target?: WhisperForConditionalGeneration | null) {
  const m = target ?? model;
  if (!target) {
    clearIdleTimer();
    model = null;
    processor = null;
    tokenizer = null;
    loadedModelId = null;
    utteranceLangCache.clear();
  }
  if (m) {
    try {
      await m.dispose();
    } catch {

    }
  }
}

function scheduleIdleUnload() {
  clearIdleTimer();
  idleTimer = setTimeout(() => {
    void disposeBundle().then(() => {
      self.postMessage({ type: 'unloaded' });
    });
  }, IDLE_UNLOAD_MS);
}

const HALLUCINATION_PATTERNS: RegExp[] = [
  /\[(?:BLANK_AUDIO|MUSIC|APPLAUSE|LAUGHTER|SILENCE|NOISE|SOUND)[^\]]*\]/gi,
  /\((?:music|applause|laughter|silence|noise)\)/gi,
  /[♪🎵]+/g,
  /subtitles\s+(?:created|made|synced|added)\s+by[^.!?\n]*[.!?]*/gi,
  /subtitle\s+editor[^.!?\n]*[.!?]*/gi,
  /translation\s+and\s+voiceover[^.!?\n]*[.!?]*/gi,
  /to\s+be\s+continued[.!?]*/gi,
  /thank\s+you\s+for\s+watching[!.]*/gi,
  /subscribe\s+to\s+(?:my\s+|our\s+)?channel[!.]*/gi,
  /leave\s+a\s+like[!.]*/gi,
  /thank\s+you\s+(?:so\s+much\s+)?for\s+watching[!.]*/gi,
  /thanks\s+for\s+watching[!.]*/gi,
  /please\s+subscribe[!.]*/gi,
  /subscribe\s+to\s+(?:my|our)\s+channel[!.]*/gi,
  /subtitles\s+by\s+[^.!?\n]+[.!?]*/gi,
  /untertitel\s+der\s+amara\.org-community[!.]*/gi,
  /mbc\s*뉴스/gi,
  /ご視聴ありがとうございました[。!]*/g,
];

function cleanWhisperText(raw: string): string {
  let text = raw || '';

  text = text.replace(/(.)\1{4,}/gu, '');
  for (const pat of HALLUCINATION_PATTERNS) {
    text = text.replace(pat, ' ');
  }

  text = text.replace(/\b([\p{L}\p{N}_'-]+)(?:\s+\1\b){3,}/giu, '$1');
  text = text.replace(/\s+/g, ' ').trim();

  const nonSpace = text.replace(/\s+/g, '');
  if (nonSpace.length >= 4) {
    const counts = new Map<string, number>();
    let maxCount = 0;
    for (const ch of nonSpace) {
      const next = (counts.get(ch) ?? 0) + 1;
      counts.set(ch, next);
      if (next > maxCount) maxCount = next;
    }
    if (maxCount / nonSpace.length > 0.6) {
      return '';
    }
  }

  return text;
}

function makeProgressTracker(
  totalHintBytes: number,
  onEmit: (percent: number, loaded: number, total: number, speedBps: number) => void,
  isCancelled?: () => boolean,
) {
  const fileProgressMap = new Map<string, { loaded: number; total: number }>();
  const speedWindow: Array<{ ts: number; bytes: number }> = [];
  let lastEmitMs = 0;

  return (info: any) => {
    if (isCancelled?.()) return;
    if (!info || typeof info !== 'object') return;

    const fileKey: string | undefined = info.file;
    if (info.status === 'progress' && fileKey) {
      const loaded = Number(info.loaded) || 0;
      const total = Number(info.total) || 0;
      fileProgressMap.set(fileKey, { loaded, total });
    } else if (info.status === 'done' && fileKey) {
      const prev = fileProgressMap.get(fileKey);
      if (prev && prev.total > 0) {
        fileProgressMap.set(fileKey, { loaded: prev.total, total: prev.total });
      }
    } else if (info.status !== 'initiate' && info.status !== 'download') {
      return;
    }

    const now = Date.now();
    if (info.status === 'progress' && now - lastEmitMs < 120) return;
    lastEmitMs = now;

    let sumLoaded = 0;
    let sumTotal = 0;
    for (const entry of fileProgressMap.values()) {
      sumLoaded += entry.loaded;
      sumTotal += entry.total;
    }
    const effectiveTotal = Math.max(sumTotal, totalHintBytes || 0);
    const clampedLoaded = effectiveTotal > 0 ? Math.min(sumLoaded, effectiveTotal) : sumLoaded;
    const percent =
      effectiveTotal > 0 ? Math.min(99, Math.round((clampedLoaded / effectiveTotal) * 100)) : 0;

    speedWindow.push({ ts: now, bytes: clampedLoaded });
    while (speedWindow.length > 2 && now - speedWindow[0].ts > 1000) {
      speedWindow.shift();
    }
    let speedBps = 0;
    if (speedWindow.length >= 2) {
      const dt = (speedWindow[speedWindow.length - 1].ts - speedWindow[0].ts) / 1000;
      const db = speedWindow[speedWindow.length - 1].bytes - speedWindow[0].bytes;
      if (dt > 0.05 && db >= 0) {
        speedBps = db / dt;
      }
    }

    onEmit(percent, clampedLoaded, effectiveTotal, speedBps);
  };
}

async function createWhisperBundleWithRuntime(
  repoId: string,
  totalHintBytes: number,
  onProgress: (percent: number, loaded: number, total: number, speedBps: number) => void,
  isCancelled?: () => boolean,
): Promise<LoadedWhisperBundle> {
  const runOnce = async (
    device: 'webgpu' | 'wasm',
    dtype: Record<string, string> | string,
    withWebGpuTimeout: boolean,
  ): Promise<LoadedWhisperBundle> => {
    let timedOut = false;
    let timeoutHandle: ReturnType<typeof setTimeout> | null = null;
    let rejectTimeout: ((err: Error) => void) | null = null;

    const resetWatchdog = () => {
      if (!withWebGpuTimeout) return;
      if (timeoutHandle !== null) clearTimeout(timeoutHandle);
      timeoutHandle = setTimeout(() => {
        timedOut = true;
        rejectTimeout?.(new Error('WebGPU model load timed out after 15s'));
      }, WEBGPU_TIMEOUT_MS);
    };

    const tracker = makeProgressTracker(
      totalHintBytes,
      (percent, loaded, total, speedBps) => {
        resetWatchdog();
        onProgress(percent, loaded, total, speedBps);
      },
      isCancelled,
    );

    const progressCallback = (info: any) => {
      resetWatchdog();
      tracker(info);
    };

    const loadPromise = Promise.all([
      AutoTokenizer.from_pretrained(repoId, { progress_callback: progressCallback }),
      AutoProcessor.from_pretrained(repoId, { progress_callback: progressCallback }),
      WhisperForConditionalGeneration.from_pretrained(repoId, {
        device,
        dtype: dtype as any,
        progress_callback: progressCallback,
      }),
    ]).then(([tok, proc, mdl]) => ({
      tokenizer: tok,
      processor: proc,
      model: mdl as WhisperForConditionalGeneration,
      device,
    }));

    if (!withWebGpuTimeout) {
      return await loadPromise;
    }

    resetWatchdog();
    const timeoutPromise = new Promise<never>((_, reject) => {
      rejectTimeout = reject;
    });

    loadPromise.then(
      (lateBundle) => {
        if (timedOut) {
          void disposeBundle(lateBundle.model);
        }
      },
      () => {},
    );

    try {
      return await Promise.race([loadPromise, timeoutPromise]);
    } finally {
      if (timeoutHandle !== null) {
        clearTimeout(timeoutHandle);
        timeoutHandle = null;
      }
    }
  };

  const runtime = await resolveRuntime(repoId);
  if (runtime.device === 'webgpu') {
    try {
      const bundle = await runOnce('webgpu', runtime.dtype, true);
      await warmupBundleStrict(bundle);
      return bundle;
    } catch (err) {
      if (isCancelled?.()) throw err;
      webgpuDisabled = true;
      onProgress(0, 0, totalHintBytes || 0, 0);
      const wasmBundle = await runOnce('wasm', 'q8', false);
      await warmupBundle(wasmBundle);
      return wasmBundle;
    }
  }

  const wasmBundle = await runOnce('wasm', runtime.dtype, false);
  await warmupBundle(wasmBundle);
  return wasmBundle;
}

function disposeGpuTensors(container: unknown) {
  if (!container || typeof container !== 'object') return;
  if (container instanceof Tensor) {
    if ((container as any).location === 'gpu-buffer') {
      container.dispose();
    }
    return;
  }
  for (const val of Object.values(container as Record<string, any>)) {
    if (val instanceof Tensor && (val as any).location === 'gpu-buffer') {
      val.dispose();
    }
  }
}

async function warmupBundleStrict(bundle: LoadedWhisperBundle) {
  let inputFeatures: Tensor | null = null;
  let seq: Tensor | null = null;
  try {
    const features = await bundle.processor(new Float32Array(3200));
    inputFeatures = features.input_features ?? null;
    if (!inputFeatures) return;
    const genCfg = (bundle.model.generation_config ?? {}) as any;
    const isMulti = Boolean(genCfg.is_multilingual && genCfg.lang_to_id);
    const opts: Record<string, any> = {
      input_features: inputFeatures,
      return_timestamps: false,
      max_new_tokens: 1,
      num_beams: 1,
      do_sample: false,
    };
    if (isMulti) {
      opts.language = 'en';
      opts.task = 'transcribe';
    }
    seq = (await bundle.model.generate(opts as any)) as Tensor;
  } catch (err) {
    await disposeBundle(bundle.model);
    throw err;
  } finally {
    disposeGpuTensors(inputFeatures);
    disposeGpuTensors(seq);
  }
}

async function warmupBundle(bundle: LoadedWhisperBundle) {
  try {
    await warmupBundleStrict(bundle);
  } catch {}
}

async function detectLanguageAndNoSpeech(
  activeModel: WhisperForConditionalGeneration,
  activeTokenizer: PreTrainedTokenizer,
  encoderOutputs: Tensor,
): Promise<{ lang: string; conf: number; noSpeechProb: number }> {
  const genConfig = (activeModel.generation_config ?? {}) as any;
  const langToId = genConfig.lang_to_id as Record<string, number> | null | undefined;
  if (!genConfig.is_multilingual || !langToId || Object.keys(langToId).length === 0) {
    return { lang: 'en', conf: 1.0, noSpeechProb: 0 };
  }

  const sotId = Number(
    (activeModel.config as any)?.decoder_start_token_id ?? genConfig.decoder_start_token_id ?? 50258,
  );
  const decoderInputIds = new Tensor('int64', BigInt64Array.from([BigInt(sotId)]), [1, 1]);

  let decoderOutputs: Record<string, any> | null = null;
  let logitsF32: Tensor | null = null;
  try {
    decoderOutputs = await activeModel.forward({
      encoder_outputs: encoderOutputs,
      decoder_input_ids: decoderInputIds,
    } as any);
    logitsF32 = decoderOutputs?.logits?.to('float32') ?? null;
    if (!logitsF32) {
      return { lang: 'en', conf: 0, noSpeechProb: 0 };
    }
    const logitsData = logitsF32.data as Float32Array;
    const entries = Object.entries(langToId);

    let bestToken = '<|en|>';
    let bestLangLogit = -Infinity;
    for (const [token, id] of entries) {
      const val = logitsData[id];
      if (val !== undefined && val > bestLangLogit) {
        bestLangLogit = val;
        bestToken = token;
      }
    }

    let sumExpLang = 0;
    for (const [, id] of entries) {
      const val = logitsData[id];
      if (val !== undefined) {
        sumExpLang += Math.exp(val - bestLangLogit);
      }
    }
    const conf = sumExpLang > 0 ? 1 / sumExpLang : 0;

    const rawNoSpeechId =
      typeof genConfig.no_speech_id === 'number'
        ? genConfig.no_speech_id
        : (activeTokenizer as any)._tokenizer?.token_to_id?.('<|nospeech|>');
    let noSpeechProb = 0;
    if (typeof rawNoSpeechId === 'number' && rawNoSpeechId >= 0) {
      const nsLogit = logitsData[rawNoSpeechId];
      if (nsLogit !== undefined) {
        const maxAll = Math.max(bestLangLogit, nsLogit);
        const expNs = Math.exp(nsLogit - maxAll);
        const denom = expNs + sumExpLang * Math.exp(bestLangLogit - maxAll);
        noSpeechProb = denom > 0 ? expNs / denom : 0;
      }
    }

    const lang = bestToken.replace(/^<\||\|>$/g, '');
    return { lang, conf, noSpeechProb };
  } finally {
    disposeGpuTensors(logitsF32);
    disposeGpuTensors(decoderOutputs);
  }
}

async function handleDownload(msg: Extract<WorkerReq, { type: 'download' }>) {
  clearIdleTimer();
  cancelledDownloads.delete(msg.modelId);

  try {
    const bundle = await createWhisperBundleWithRuntime(
      msg.repoId,
      msg.totalHintBytes || 0,
      (percent, loaded, total, speedBps) => {
        if (cancelledDownloads.has(msg.modelId)) return;
        self.postMessage({
          type: 'download-progress',
          modelId: msg.modelId,
          loaded,
          total,
          percent,
          speedBps,
        });
      },
      () => cancelledDownloads.has(msg.modelId),
    );

    if (cancelledDownloads.has(msg.modelId)) {
      cancelledDownloads.delete(msg.modelId);
      await disposeBundle(bundle.model);
      return;
    }

    await disposeBundle();
    model = bundle.model;
    processor = bundle.processor;
    tokenizer = bundle.tokenizer;
    loadedModelId = msg.modelId;
    loadedRepoId = msg.repoId;
    loadedDevice = bundle.device;
    scheduleIdleUnload();

    self.postMessage({
      type: 'download-done',
      modelId: msg.modelId,
    });
  } catch (err: any) {
    if (cancelledDownloads.has(msg.modelId)) {
      cancelledDownloads.delete(msg.modelId);
      return;
    }
    self.postMessage({
      type: 'download-error',
      modelId: msg.modelId,
      error: err?.message || String(err) || 'Download failed',
    });
  }
}

async function handleLoad(msg: Extract<WorkerReq, { type: 'load' }>) {
  clearIdleTimer();

  if (loadedModelId === msg.modelId && model && processor && tokenizer) {
    self.postMessage({ type: 'loaded', modelId: msg.modelId });
    return;
  }

  try {
    await disposeBundle();
    const bundle = await createWhisperBundleWithRuntime(
      msg.repoId,
      msg.totalHintBytes || 0,
      (percent) => {
        self.postMessage({
          type: 'load-progress',
          modelId: msg.modelId,
          percent,
        });
      },
    );

    model = bundle.model;
    processor = bundle.processor;
    tokenizer = bundle.tokenizer;
    loadedModelId = msg.modelId;
    loadedRepoId = msg.repoId;
    loadedDevice = bundle.device;
    self.postMessage({ type: 'loaded', modelId: msg.modelId });
  } catch (err: any) {
    await disposeBundle();
    self.postMessage({
      type: 'load-error',
      modelId: msg.modelId,
      error: err?.message || String(err) || 'Failed to load model',
    });
  }
}

async function handleTranscribe(msg: Extract<WorkerReq, { type: 'transcribe' }>, allowWasmRetry = true) {
  clearIdleTimer();
  const activeModel = model;
  const activeProcessor = processor;
  const activeTokenizer = tokenizer;
  if (!activeModel || !activeProcessor || !activeTokenizer) {
    self.postMessage({
      type: 'result',
      jobId: msg.jobId,
      text: '',
      isFinal: msg.isFinal,
      error: 'STT model is not loaded',
    });
    return;
  }

  let inputFeatures: Tensor | null = null;
  let encoderOutputs: Tensor | null = null;
  let sequences: Tensor | null = null;

  try {
    const audio = msg.audio;
    if (!audio || audio.length < 1600) {
      self.postMessage({ type: 'result', jobId: msg.jobId, text: '', isFinal: msg.isFinal });
      return;
    }

    let sumSq = 0;
    let maxAbs = 0;
    for (let i = 0; i < audio.length; i++) {
      const v = audio[i];
      sumSq += v * v;
      const a = v < 0 ? -v : v;
      if (a > maxAbs) maxAbs = a;
    }

    const rms = Math.sqrt(sumSq / audio.length);
    if (!Number.isFinite(rms) || !Number.isFinite(maxAbs) || rms < 0.0045 || maxAbs < 0.005) {
      self.postMessage({ type: 'result', jobId: msg.jobId, text: '', isFinal: msg.isFinal });
      return;
    }

    const gain = maxAbs < 0.5 ? Math.min(3.0, 0.7 / maxAbs) : 1.0;
    let normalizedAudio = audio;
    if (gain > 1.05) {
      normalizedAudio = new Float32Array(audio.length);
      for (let i = 0; i < audio.length; i++) {
        normalizedAudio[i] = audio[i] * gain;
      }
    }

    const PAD_SAMPLES = 2560;
    const paddedAudio = new Float32Array(normalizedAudio.length + PAD_SAMPLES * 2);
    paddedAudio.set(normalizedAudio, PAD_SAMPLES);

    const t0 = performance.now();
    const audioSecs = audio.length / 16000;

    const features = await activeProcessor(paddedAudio);
    inputFeatures = features.input_features ?? null;
    if (!inputFeatures) {
      self.postMessage({ type: 'result', jobId: msg.jobId, text: '', isFinal: msg.isFinal });
      return;
    }

    const encPrepared = await (activeModel as any)._prepare_encoder_decoder_kwargs_for_generation({
      inputs_tensor: inputFeatures,
      model_inputs: { input_features: inputFeatures },
      model_input_name: 'input_features',
      generation_config: activeModel.generation_config ?? {},
    });
    encoderOutputs = encPrepared.encoder_outputs ?? null;

    const genConfig = (activeModel.generation_config ?? {}) as any;
    const isMultilingual = Boolean(genConfig.is_multilingual && genConfig.lang_to_id);

    let detectedLang = 'en';
    let conf = 1.0;

    const utteranceId = msg.utteranceId;
    const cachedLang =
      utteranceId != null && audioSecs >= 1.5 ? utteranceLangCache.get(utteranceId) : undefined;

    if (cachedLang) {
      detectedLang = cachedLang.lang;
      conf = cachedLang.conf;
    } else if (isMultilingual && encoderOutputs) {
      const detected = await detectLanguageAndNoSpeech(
        activeModel,
        activeTokenizer,
        encoderOutputs,
      );
      if (detected.noSpeechProb > 0.78 && rms < 0.012) {
        self.postMessage({
          type: 'result',
          jobId: msg.jobId,
          text: '',
          language: detected.lang,
          isFinal: msg.isFinal,
        });
        return;
      }
      detectedLang = detected.lang;
      conf = detected.conf;

      if (audioSecs < 2.2 && conf < 0.52 && !msg.isFinal) {
        self.postMessage({
          type: 'result',
          jobId: msg.jobId,
          text: '',
          language: detectedLang,
          skipped: true,
          isFinal: msg.isFinal,
        });
        return;
      }

      if (utteranceId != null && audioSecs >= 1.5 && conf >= 0.65) {
        if (utteranceLangCache.size > 32) {
          utteranceLangCache.clear();
        }
        utteranceLangCache.set(utteranceId, { lang: detectedLang, conf });
      }
    }

    const maxNewTokens = Math.min(256, Math.max(40, Math.ceil(audioSecs * 22)));
    let streamedRaw = '';
    let lastPartialAt = 0;

    const streamer = new TextStreamer(activeTokenizer, {
      skip_prompt: true,
      skip_special_tokens: true,
      callback_function: (piece: string) => {
        streamedRaw += piece;
        const now = performance.now();
        if (now - lastPartialAt >= PARTIAL_EMIT_INTERVAL_MS) {
          lastPartialAt = now;
          const partialClean = cleanWhisperText(streamedRaw);
          if (partialClean) {
            self.postMessage({
              type: 'partial',
              jobId: msg.jobId,
              text: partialClean,
              language: detectedLang,
              isFinal: msg.isFinal,
            });
          }
        }
      },
    });

    const generateOpts: Record<string, any> = {
      input_features: inputFeatures,
      return_timestamps: false,
      max_new_tokens: maxNewTokens,
      num_beams: 1,
      do_sample: false,
      no_repeat_ngram_size: 6,
      streamer,
    };
    if (encoderOutputs) {
      generateOpts.encoder_outputs = encoderOutputs;
    }
    if (isMultilingual) {
      generateOpts.language = detectedLang;
      generateOpts.task = 'transcribe';
    }

    sequences = (await activeModel.generate(generateOpts as any)) as Tensor;

    const decodedList = activeTokenizer.batch_decode(sequences, { skip_special_tokens: true });
    const rawText = (Array.isArray(decodedList) ? decodedList[0] : '') || streamedRaw;
    const clean = cleanWhisperText(rawText);
    const ms = Math.round(performance.now() - t0);

    console.info(
      `[STT] device=${loadedDevice} lang=${detectedLang} conf=${conf.toFixed(2)} audio=${audioSecs.toFixed(1)}s ms=${ms} text="${clean}"`,
    );

    self.postMessage({
      type: 'result',
      jobId: msg.jobId,
      text: clean,
      language: detectedLang,
      isFinal: msg.isFinal,
    });
  } catch (err: any) {
    if (allowWasmRetry && loadedDevice === 'webgpu' && loadedRepoId && loadedModelId) {
      const retryModelId = loadedModelId;
      const retryRepoId = loadedRepoId;
      webgpuDisabled = true;
      try {
        await disposeBundle();
        const wasmBundle = await createWhisperBundleWithRuntime(retryRepoId, 0, () => {});
        model = wasmBundle.model;
        processor = wasmBundle.processor;
        tokenizer = wasmBundle.tokenizer;
        loadedModelId = retryModelId;
        loadedRepoId = retryRepoId;
        loadedDevice = wasmBundle.device;
        await handleTranscribe(msg, false);
        return;
      } catch {}
    }
    self.postMessage({
      type: 'result',
      jobId: msg.jobId,
      text: '',
      isFinal: msg.isFinal,
      error: err?.message || String(err) || 'Transcription failed',
    });
  } finally {
    disposeGpuTensors(sequences);
    disposeGpuTensors(encoderOutputs);
    disposeGpuTensors(inputFeatures);
  }
}

self.onmessage = (e: MessageEvent<WorkerReq>) => {
  const msg = e.data;
  if (!msg) return;

  if (msg.type === 'cancel-download') {
    cancelledDownloads.add(msg.modelId);
    return;
  }

  enqueue(async () => {
    if ('ortBaseUrl' in msg && msg.ortBaseUrl) {
      configureOrtWasm(msg.ortBaseUrl);
    }
    if (msg.type === 'download') {
      await handleDownload(msg);
    } else if (msg.type === 'load') {
      await handleLoad(msg);
    } else if (msg.type === 'transcribe') {
      await handleTranscribe(msg);
    } else if (msg.type === 'session-ended') {
      utteranceLangCache.clear();
      scheduleIdleUnload();
    } else if (msg.type === 'unload') {
      await disposeBundle();
      self.postMessage({ type: 'unloaded' });
    }
  });
};
