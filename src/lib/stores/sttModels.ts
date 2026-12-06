export interface SttModelDef {
  id: string;
  repoId: string;
  name: string;
  tag?: string;
  description: string;

  sizeBytes: number;
  sizeLabel: string;

  quality: number;
  speed: number;
  languages: string;
  compute: string;
  dtype: 'int8' | 'q8' | 'q4f16' | Record<string, string>;
}

export const STT_MODELS: SttModelDef[] = [
  {
    id: 'whisper-tiny',
    repoId: 'onnx-community/whisper-tiny',
    name: 'Whisper Tiny',
    tag: 'Fastest',
    description: 'Ultra-fast lightweight multilingual model for quick dictation on any device.',
    sizeBytes: 110 * 1024 * 1024,
    sizeLabel: '110 MB',
    quality: 2,
    speed: 5,
    languages: '99',
    compute: 'WebGPU / CPU',
    dtype: { encoder_model: 'fp32', decoder_model_merged: 'q4' },
  },
  {
    id: 'whisper-base',
    repoId: 'onnx-community/whisper-base',
    name: 'Whisper Base',
    tag: 'Balanced',
    description: 'Fast everyday multilingual speech model balancing low memory and clear accuracy.',
    sizeBytes: 209 * 1024 * 1024,
    sizeLabel: '209 MB',
    quality: 3,
    speed: 5,
    languages: '99',
    compute: 'WebGPU / CPU',
    dtype: { encoder_model: 'fp32', decoder_model_merged: 'q4' },
  },
  {
    id: 'whisper-small',
    repoId: 'onnx-community/whisper-small',
    name: 'Whisper Small',
    tag: 'Recommended',
    description: 'High-accuracy multilingual speech model built for everyday and technical dictation.',
    sizeBytes: 552 * 1024 * 1024,
    sizeLabel: '552 MB',
    quality: 4,
    speed: 4,
    languages: '99',
    compute: 'WebGPU / CPU',
    dtype: { encoder_model: 'fp32', decoder_model_merged: 'q4' },
  },
  {
    id: 'whisper-large-v3-turbo',
    repoId: 'onnx-community/whisper-large-v3-turbo',
    name: 'Whisper Large v3 Turbo',
    tag: 'Best Quality',
    description: 'Flagship multilingual model with a fast decoder for top transcription accuracy.',
    sizeBytes: 560 * 1024 * 1024,
    sizeLabel: '560 MB',
    quality: 5,
    speed: 4,
    languages: '99',
    compute: 'WebGPU / CPU',
    dtype: 'q4f16',
  },
];
