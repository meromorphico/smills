import { LiveDictationSession } from './liveDictation';
import { sttStore } from '../stores/sttStore.svelte';
import type { DictationVisualPhase } from '../components/VoiceDictationOverlay.svelte';

export type DictationState = 'idle' | 'loading' | 'listening' | 'processing';

export interface DictationWord {
  id: number;
  text: string;
  fresh: boolean;
}

export interface DictationControllerOptions {
  getInputText: () => string;
  setInputText: (next: string) => void;
  onTextUpdated?: () => void;
  onError?: (message: string) => void;
}

function joinBaseAndWords(baseText: string, words: DictationWord[]): string {
  const spoken = words.map(w => w.text).join(' ');
  if (!baseText) return spoken;
  if (!spoken) return baseText;
  const needsSpace = !/\s$/.test(baseText);
  return needsSpace ? `${baseText} ${spoken}` : `${baseText}${spoken}`;
}

export class DictationController {
  state = $state<DictationState>('idle');
  visualPhase = $state<DictationVisualPhase>('idle');
  elapsedSecs = $state(0);
  baseText = $state('');
  words = $state<DictationWord[]>([]);
  newWordsTick = $state(0);
  pendingWordIds = $state<number[]>([]);
  popoverOpen = $state(false);

  private options: DictationControllerOptions;
  private session: LiveDictationSession | null = null;
  private elapsedTimer: ReturnType<typeof setInterval> | null = null;
  private freshTimers = new Set<ReturnType<typeof setTimeout>>();
  private wordSeq = 0;
  private destroyed = false;
  private loadRunId = 0;
  private levelVal = 0;

  constructor(options: DictationControllerOptions) {
    this.options = options;
  }

  get isDictating(): boolean {
    return this.state !== 'idle';
  }

  get isOverlayActive(): boolean {
    return this.visualPhase !== 'idle';
  }

  getLevel = (): number => {
    return this.levelVal;
  };

  getSpectrum = (out: Uint8Array): void => {
    this.session?.getSpectrum(out);
  };

  closePopover = (): void => {
    this.popoverOpen = false;
  };

  handleMicContextMenu = (e: MouseEvent): void => {
    e.preventDefault();
    e.stopPropagation();
    this.popoverOpen = !this.popoverOpen;
  };

  handleMicClick = (isGenerating: boolean): void => {
    if (isGenerating) return;
    if (this.state === 'idle') {
      if (!sttStore.hasInstalledModel || !sttStore.activeModel) {
        this.popoverOpen = !this.popoverOpen;
        return;
      }
      this.popoverOpen = false;
      void this.startDictation();
    } else if (this.state === 'loading') {
      this.abortAndFlush();
    } else if (this.state === 'listening') {
      void this.stopAndFinalize();
    }
  };

  async startDictation(): Promise<void> {
    if (this.destroyed || this.state !== 'idle') return;
    const model = sttStore.activeModel;
    if (!model) {
      this.popoverOpen = true;
      return;
    }

    this.options.onError?.('');
    this.loadRunId += 1;
    const runId = this.loadRunId;

    this.baseText = this.options.getInputText();
    this.words = [];
    this.pendingWordIds = [];
    this.elapsedSecs = 0;
    this.state = 'loading';
    this.visualPhase = 'loading';

    const session = new LiveDictationSession({
      onTranscript: (fullTranscript) => {
        if (this.destroyed || this.loadRunId !== runId) return;
        const tokens = fullTranscript.trim().split(/\s+/).filter(Boolean);
        this.words = tokens.map((text, idx) => ({
          id: idx + 1,
          text,
          fresh: false,
        }));
        this.pendingWordIds = [];
        this.newWordsTick += 1;

        this.options.setInputText(joinBaseAndWords(this.baseText, this.words));
        this.options.onTextUpdated?.();
      },
      onAudioEnded: () => {
        if (this.destroyed || this.loadRunId !== runId) return;
        if (this.state === 'listening') {
          void this.stopAndFinalize();
        }
      },
      onLevel: (amp) => {
        if (this.destroyed || this.loadRunId !== runId) return;
        this.levelVal = amp;
      },
      onError: (msg) => {
        if (this.destroyed || this.loadRunId !== runId) return;
        this.options.onError?.(msg);
      },
    });
    this.session = session;

    try {
      await Promise.all([
        sttStore.ensureModelLoaded(model),
        session.startMicrophone(),
      ]);
      if (sttStore.loadedModelId !== model.id) {
        throw new Error('Speech model failed to load.');
      }
    } catch (err: any) {
      if (this.loadRunId === runId && !this.destroyed) {
        this.options.onError?.(err?.message || 'Failed to load speech model.');
        this.abortAndFlush();
      } else {
        session.abort();
        sttStore.notifySessionEnded();
      }
      return;
    }

    if (this.destroyed || this.loadRunId !== runId || this.state !== 'loading') {
      session.abort();
      sttStore.notifySessionEnded();
      return;
    }

    this.state = 'listening';
    this.visualPhase = 'listening';
    this.elapsedSecs = 0;
    if (this.elapsedTimer) clearInterval(this.elapsedTimer);
    this.elapsedTimer = setInterval(() => {
      this.elapsedSecs += 1;
    }, 1000);
  }

  async stopAndFinalize(): Promise<void> {
    if (this.destroyed || this.state !== 'listening') return;
    const activeSession = this.session;
    const runId = this.loadRunId;

    this.state = 'processing';
    this.visualPhase = 'processing';
    if (this.elapsedTimer) {
      clearInterval(this.elapsedTimer);
      this.elapsedTimer = null;
    }

    if (activeSession) {
      await activeSession.stopAndFinalize().catch(() => {});
    }

    sttStore.notifySessionEnded();
    if (this.destroyed || this.loadRunId !== runId) return;
    this.session = null;
    this.levelVal = 0;
    this.state = 'idle';
    this.visualPhase = 'settling';
    this.pendingWordIds = [];
    this.options.onTextUpdated?.();
  }

  abortAndFlush(): void {
    this.loadRunId += 1;
    if (this.elapsedTimer) {
      clearInterval(this.elapsedTimer);
      this.elapsedTimer = null;
    }
    if (this.session) {
      this.session.abort();
      this.session = null;
    }
    sttStore.notifySessionEnded();
    this.levelVal = 0;
    this.state = 'idle';
    this.visualPhase = 'idle';
    this.words = [];
    this.pendingWordIds = [];
    this.options.onTextUpdated?.();
  }

  onOverlaySettled = (): void => {
    if (this.visualPhase === 'settling') {
      this.visualPhase = 'idle';
      this.words = [];
      this.pendingWordIds = [];
      this.options.onTextUpdated?.();
    }
  };

  destroy(): void {
    this.destroyed = true;
    this.loadRunId += 1;
    if (this.elapsedTimer) {
      clearInterval(this.elapsedTimer);
      this.elapsedTimer = null;
    }
    this.freshTimers.forEach(clearTimeout);
    this.freshTimers.clear();
    if (this.session) {
      this.session.abort();
      this.session = null;
    }
    sttStore.notifySessionEnded();
    this.state = 'idle';
    this.visualPhase = 'idle';
  }
}
