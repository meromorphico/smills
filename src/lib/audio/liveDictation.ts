import { sttStore } from '../stores/sttStore.svelte';

const TARGET_SAMPLE_RATE = 16000;
const PRE_ROLL_SAMPLES = Math.round(TARGET_SAMPLE_RATE * 0.3);
const MAX_SEGMENT_SAMPLES = TARGET_SAMPLE_RATE * 25;
const SPLIT_AT_SAMPLES = TARGET_SAMPLE_RATE * 22;
const FIRST_PASS_MIN_SAMPLES = Math.round(TARGET_SAMPLE_RATE * 1.15);
const MIN_PROCESS_SAMPLES = Math.round(TARGET_SAMPLE_RATE * 0.45);
const MIN_NEW_AUDIO_SAMPLES = Math.round(TARGET_SAMPLE_RATE * 0.5);
const MIN_PASS_INTERVAL_MS = 700;
const SILENCE_SPLIT_MS = 1800;
const POLL_INTERVAL_MS = 250;

export interface LiveDictationCallbacks {
  onTranscript?: (fullTranscript: string) => void;
  onLevel?: (rms: number) => void;
  onAudioEnded?: () => void;
  onError?: (msg: string) => void;
}

function tokenizeWords(text: string): string[] {
  return text
    .trim()
    .split(/\s+/)
    .filter(Boolean);
}

function normWord(w: string): string {
  return w.toLowerCase().replace(/^[^\p{L}\p{N}]+|[^\p{L}\p{N}]+$/gu, '');
}

function canExtendFromPartial(current: string, partial: string): boolean {
  const cur = tokenizeWords(current);
  const part = tokenizeWords(partial);
  if (part.length === 0) return false;
  if (cur.length === 0) return true;
  if (part.length < cur.length) return false;

  for (let i = 0; i < cur.length - 1; i++) {
    if (normWord(cur[i]) !== normWord(part[i])) return false;
  }
  const lastCur = normWord(cur[cur.length - 1]);
  const lastPart = normWord(part[cur.length - 1]);
  if (lastCur && !lastPart.startsWith(lastCur)) return false;

  return part.length > cur.length || partial.length > current.length;
}

function joinTranscript(prev: string, next: string): string {
  const a = tokenizeWords(prev);
  const b = tokenizeWords(next);
  if (a.length === 0) return b.join(' ');
  if (b.length === 0) return a.join(' ');

  const maxOverlap = Math.min(4, a.length, b.length);
  let overlap = 0;
  for (let k = maxOverlap; k >= 1; k--) {
    let match = true;
    for (let i = 0; i < k; i++) {
      const wa = normWord(a[a.length - k + i]);
      const wb = normWord(b[i]);
      if (!wa || !wb || wa !== wb) {
        match = false;
        break;
      }
    }
    if (match) {
      overlap = k;
      break;
    }
  }

  return [...a, ...b.slice(overlap)].join(' ');
}

function resampleLinear(input: Float32Array, inRate: number, outRate: number): Float32Array {

  if (inRate === outRate) return new Float32Array(input);
  const ratio = inRate / outRate;
  const outLen = Math.max(1, Math.round(input.length / ratio));
  const out = new Float32Array(outLen);
  for (let i = 0; i < outLen; i++) {
    const srcIdx = i * ratio;
    const i0 = Math.floor(srcIdx);
    const i1 = Math.min(input.length - 1, i0 + 1);
    const frac = srcIdx - i0;
    out[i] = input[i0] * (1 - frac) + input[i1] * frac;
  }
  return out;
}

export class LiveDictationSession {
  private callbacks: LiveDictationCallbacks;
  private audioCtx: AudioContext | null = null;
  private highPass: BiquadFilterNode | null = null;
  private lowPass: BiquadFilterNode | null = null;
  private analyser: AnalyserNode | null = null;
  private captureNode: ScriptProcessorNode | null = null;
  private silentGain: GainNode | null = null;

  private micStream: MediaStream | null = null;
  private micSource: MediaStreamAudioSourceNode | null = null;

  private preRoll = new Float32Array(0);
  private segmentChunks: Float32Array[] = [];
  private segmentLen = 0;
  private inSpeech = false;
  private noiseFloor = 0.005;
  private lastSpeechMs = 0;
  private lastProcessedLen = 0;

  private committedText = '';
  private liveSegmentText = '';
  private hasFirstResultInSegment = false;
  private lastPassStartMs = 0;

  private pollTimer: ReturnType<typeof setInterval> | null = null;
  private transcribeInFlight = false;
  private pendingJobChain: Promise<void> = Promise.resolve();
  private aborted = false;
  private stopped = false;
  private jobSeq = 0;
  private utteranceId = 1;

  micAvailable = false;

  constructor(callbacks: LiveDictationCallbacks = {}) {
    this.callbacks = callbacks;
  }

  private ensureAudioGraph(): AudioContext {
    if (this.audioCtx && this.highPass && this.analyser && this.captureNode) {
      if (this.audioCtx.state === 'suspended') {
        void this.audioCtx.resume();
      }
      return this.audioCtx;
    }

    const AC =
      window.AudioContext ||
      (window as unknown as { webkitAudioContext: typeof AudioContext }).webkitAudioContext;
    let ctx: AudioContext;
    try {
      ctx = new AC({ sampleRate: TARGET_SAMPLE_RATE });
    } catch {
      ctx = new AC();
    }
    if (ctx.state === 'suspended') {
      void ctx.resume();
    }

    const highPass = ctx.createBiquadFilter();
    highPass.type = 'highpass';
    highPass.frequency.value = 80;
    highPass.Q.value = 0.707;

    let lowPass: BiquadFilterNode | null = null;
    if (ctx.sampleRate > TARGET_SAMPLE_RATE) {
      lowPass = ctx.createBiquadFilter();
      lowPass.type = 'lowpass';
      lowPass.frequency.value = 7400;
      lowPass.Q.value = 0.707;
    }

    const analyser = ctx.createAnalyser();
    analyser.fftSize = 256;
    analyser.smoothingTimeConstant = 0.76;

    const captureNode = ctx.createScriptProcessor(1024, 1, 1);
    const silentGain = ctx.createGain();
    silentGain.gain.value = 0;

    captureNode.onaudioprocess = (ev: AudioProcessingEvent) => {
      if (this.aborted || this.stopped) return;
      const mono = ev.inputBuffer.getChannelData(0);
      if (!mono || mono.length === 0) return;
      const resampled = resampleLinear(mono, ctx.sampleRate, TARGET_SAMPLE_RATE);
      this.ingest16kChunk(resampled);
    };

    if (lowPass) {
      highPass.connect(lowPass);
      lowPass.connect(analyser);
    } else {
      highPass.connect(analyser);
    }
    analyser.connect(captureNode);
    captureNode.connect(silentGain);
    silentGain.connect(ctx.destination);

    this.audioCtx = ctx;
    this.highPass = highPass;
    this.lowPass = lowPass;
    this.analyser = analyser;
    this.captureNode = captureNode;
    this.silentGain = silentGain;

    return ctx;
  }

  private ingest16kChunk(chunk: Float32Array) {
    const safeChunk = new Float32Array(chunk);
    let sumSq = 0;
    for (let i = 0; i < safeChunk.length; i++) {
      const v = safeChunk[i];
      sumSq += v * v;
    }
    const rms = Math.sqrt(sumSq / safeChunk.length);
    const amp = Math.min(1, Math.max(0, Math.sqrt(rms) * 2.4 - 0.12));
    this.callbacks.onLevel?.(amp);

    const now = performance.now();
    if (!this.inSpeech && rms < 0.025) {
      this.noiseFloor = this.noiseFloor * 0.96 + rms * 0.04;
    }
    const speechThresh = Math.max(0.0035, Math.min(0.018, this.noiseFloor * 2.2));

    if (rms >= speechThresh) {
      this.lastSpeechMs = now;
      if (!this.inSpeech) {
        this.inSpeech = true;
        if (this.segmentLen === 0 && this.preRoll.length > 0) {
          this.segmentChunks.push(this.preRoll);
          this.segmentLen += this.preRoll.length;
          this.preRoll = new Float32Array(0);
        }
      }
      this.segmentChunks.push(safeChunk);
      this.segmentLen += safeChunk.length;
    } else if (this.inSpeech) {
      this.segmentChunks.push(safeChunk);
      this.segmentLen += safeChunk.length;
    } else {

      const combined = new Float32Array(
        Math.min(PRE_ROLL_SAMPLES, this.preRoll.length + safeChunk.length),
      );
      if (this.preRoll.length + safeChunk.length <= PRE_ROLL_SAMPLES) {
        combined.set(this.preRoll, 0);
        combined.set(safeChunk, this.preRoll.length);
      } else {
        const keepFromPrev = Math.max(0, PRE_ROLL_SAMPLES - safeChunk.length);
        if (keepFromPrev > 0) {
          combined.set(this.preRoll.slice(this.preRoll.length - keepFromPrev), 0);
        }
        const chunkTake = Math.min(safeChunk.length, PRE_ROLL_SAMPLES);
        combined.set(safeChunk.slice(safeChunk.length - chunkTake), keepFromPrev);
      }
      this.preRoll = combined;
    }

    if (this.segmentLen > TARGET_SAMPLE_RATE * 20) {
      this.trimSegmentTo(MAX_SEGMENT_SAMPLES);
    }
  }

  private trimSegmentTo(maxSamples: number) {
    const merged = this.concatSegment(maxSamples);
    this.segmentChunks = merged.length > 0 ? [merged] : [];
    this.segmentLen = merged.length;
  }

  private concatSegment(maxSamples = MAX_SEGMENT_SAMPLES): Float32Array {
    if (this.segmentLen === 0) return new Float32Array(0);
    const total = Math.min(this.segmentLen, maxSamples);
    const out = new Float32Array(total);
    let skip = Math.max(0, this.segmentLen - total);
    let offset = 0;

    for (const c of this.segmentChunks) {
      if (skip >= c.length) {
        skip -= c.length;
        continue;
      }
      const slice = skip > 0 ? c.subarray(skip) : c;
      skip = 0;
      const take = Math.min(slice.length, total - offset);
      out.set(slice.subarray(0, take), offset);
      offset += take;
      if (offset >= total) break;
    }
    return out;
  }

  private emitTranscript() {
    if (this.aborted) return;
    const full = joinTranscript(this.committedText, this.liveSegmentText);
    this.callbacks.onTranscript?.(full);
  }

  private resetSegmentState() {
    this.segmentChunks = [];
    this.segmentLen = 0;
    this.inSpeech = false;
    this.lastProcessedLen = 0;
    this.hasFirstResultInSegment = false;
    this.utteranceId += 1;
  }

  private startPolling() {
    if (this.pollTimer !== null) clearInterval(this.pollTimer);
    this.pollTimer = setInterval(() => {
      if (this.aborted || this.stopped || this.transcribeInFlight) return;
      if (!this.inSpeech) return;

      const now = performance.now();
      const silenceMs = now - this.lastSpeechMs;
      const shouldCommitSegment =
        this.segmentLen >= MIN_PROCESS_SAMPLES &&
        (silenceMs >= SILENCE_SPLIT_MS || this.segmentLen >= SPLIT_AT_SAMPLES);

      if (!shouldCommitSegment) {
        if (!this.hasFirstResultInSegment) {
          if (this.segmentLen < FIRST_PASS_MIN_SAMPLES) return;
        } else {
          const newSamples = this.segmentLen - this.lastProcessedLen;
          if (newSamples < 1600) return;
          if (now - this.lastPassStartMs < MIN_PASS_INTERVAL_MS && newSamples < MIN_NEW_AUDIO_SAMPLES) {
            return;
          }
        }
      }

      const pcm = this.concatSegment(MAX_SEGMENT_SAMPLES);
      this.lastProcessedLen = this.segmentLen;
      this.lastPassStartMs = now;

      if (shouldCommitSegment) {
        const prevUtteranceId = this.utteranceId;
        this.resetSegmentState();
        this.runStreamPass(pcm, true, prevUtteranceId);
      } else {
        this.runStreamPass(pcm, false);
      }
    }, POLL_INTERVAL_MS);
  }

  private runStreamPass(
    pcm: Float32Array,
    commitTail: boolean,
    overrideUtteranceId?: number,
  ) {
    if (this.aborted || pcm.length < MIN_PROCESS_SAMPLES) return;
    this.transcribeInFlight = true;
    const jobId = `stt_${++this.jobSeq}`;
    const passUtteranceId = overrideUtteranceId ?? this.utteranceId;

    const job = sttStore
      .transcribe(jobId, pcm, commitTail, passUtteranceId, (partialText) => {
        if (this.aborted) return;
        const cleanPartial = partialText.trim();
        if (!cleanPartial) return;
        if (!commitTail && passUtteranceId !== this.utteranceId) return;
        if (commitTail && (this.inSpeech || this.segmentLen > 0)) return;

        if (!canExtendFromPartial(this.liveSegmentText, cleanPartial)) return;
        this.liveSegmentText = cleanPartial;
        this.emitTranscript();
      })
      .then((text) => {
        if (this.aborted) return;
        const cleanFinal = text.trim();

        if (commitTail) {
          const segmentToCommit = cleanFinal || this.liveSegmentText;
          if (segmentToCommit) {
            this.committedText = joinTranscript(this.committedText, segmentToCommit);
          }
          if (!this.inSpeech && this.segmentLen === 0) {
            this.liveSegmentText = '';
          }
          this.emitTranscript();
          return;
        }

        if (passUtteranceId !== this.utteranceId) return;
        if (cleanFinal) {
          this.hasFirstResultInSegment = true;
          this.liveSegmentText = cleanFinal;
          this.emitTranscript();
        }
      })
      .catch((err) => {
        if (!this.aborted) {
          this.callbacks.onError?.(err?.message || 'Speech recognition error');
        }
      })
      .finally(() => {
        this.transcribeInFlight = false;
      });

    this.pendingJobChain = this.pendingJobChain.then(() => job, () => job);
  }

  async startMicrophone(): Promise<void> {
    this.aborted = false;
    this.stopped = false;
    this.utteranceId += 1;
    this.ensureAudioGraph();
    this.startPolling();

    try {
      if (!navigator.mediaDevices?.getUserMedia) {
        this.micAvailable = false;
        return;
      }
      const stream = await navigator.mediaDevices.getUserMedia({
        audio: {
          echoCancellation: true,
          noiseSuppression: true,
          autoGainControl: true,
        },
      });
      if (this.aborted || this.stopped) {
        stream.getTracks().forEach(t => t.stop());
        return;
      }
      this.micStream = stream;
      this.micSource = this.audioCtx!.createMediaStreamSource(stream);
      this.micSource.connect(this.highPass!);
      this.micAvailable = true;
    } catch {
      this.micAvailable = false;
    }
  }

  private stopMicSource() {
    try {
      this.micSource?.disconnect();
    } catch {

    }
    this.micSource = null;
    try {
      this.micStream?.getTracks().forEach(t => t.stop());
    } catch {

    }
    this.micStream = null;
    this.micAvailable = false;
  }

  getSpectrum(out: Uint8Array): void {
    if (!this.analyser) {
      out.fill(0);
      return;
    }
    this.analyser.getByteFrequencyData(out);
  }

  async stopAndFinalize(): Promise<string> {
    if (this.aborted) return joinTranscript(this.committedText, this.liveSegmentText);
    this.stopped = true;
    if (this.pollTimer !== null) {
      clearInterval(this.pollTimer);
      this.pollTimer = null;
    }

    this.stopMicSource();

    await this.pendingJobChain;
    if (this.aborted) return joinTranscript(this.committedText, this.liveSegmentText);

    const tailPcm = this.concatSegment(MAX_SEGMENT_SAMPLES);
    const tailUtteranceId = this.utteranceId;
    this.resetSegmentState();

    if (tailPcm.length >= 2400) {
      try {
        const text = await sttStore.transcribe(
          `stt_final_${++this.jobSeq}`,
          tailPcm,
          true,
          tailUtteranceId,
          (partialText) => {
            if (this.aborted) return;
            const cleanPartial = partialText.trim();
            if (!cleanPartial) return;
            this.liveSegmentText = cleanPartial;
            this.emitTranscript();
          },
        );
        if (!this.aborted) {
          const cleanFinal = text.trim() || this.liveSegmentText;
          if (cleanFinal) {
            this.committedText = joinTranscript(this.committedText, cleanFinal);
          }
          this.liveSegmentText = '';
          this.emitTranscript();
        }
      } catch {

      }
    } else if (this.liveSegmentText && !this.aborted) {
      this.committedText = joinTranscript(this.committedText, this.liveSegmentText);
      this.liveSegmentText = '';
      this.emitTranscript();
    }

    this.teardownAudioGraph();
    return this.committedText;
  }

  abort(): void {
    this.aborted = true;
    this.stopped = true;
    if (this.pollTimer !== null) {
      clearInterval(this.pollTimer);
      this.pollTimer = null;
    }
    this.stopMicSource();
    this.resetSegmentState();
    this.committedText = '';
    this.liveSegmentText = '';
    this.preRoll = new Float32Array(0);
    this.teardownAudioGraph();
  }

  private teardownAudioGraph() {
    try {
      this.captureNode?.disconnect();
    } catch {

    }
    if (this.captureNode) {
      this.captureNode.onaudioprocess = null;
      this.captureNode = null;
    }
    try {
      this.analyser?.disconnect();
    } catch {

    }
    this.analyser = null;
    try {
      this.highPass?.disconnect();
    } catch {

    }
    this.highPass = null;
    try {
      this.lowPass?.disconnect();
    } catch {

    }
    this.lowPass = null;
    try {
      this.silentGain?.disconnect();
    } catch {

    }
    this.silentGain = null;
    if (this.audioCtx) {
      const ctx = this.audioCtx;
      this.audioCtx = null;
      void ctx.close().catch(() => {});
    }
  }
}
