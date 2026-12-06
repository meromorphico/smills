
export const gridFxState = {

  promptActive: false,
  promptStartMs: 0,
  promptBrightness: 0,

  tokenImpulse: 0,
  tokenSmooth: 0,
  lastTokenMs: 0,
};

export function notifyGridPromptSent(): void {
  gridFxState.promptActive = true;
  gridFxState.promptStartMs = typeof performance !== 'undefined' ? performance.now() : Date.now();
}

export function notifyGridToken(): void {
  const now = typeof performance !== 'undefined' ? performance.now() : Date.now();
  if (now - gridFxState.lastTokenMs < 35) return;
  gridFxState.lastTokenMs = now;
  gridFxState.tokenImpulse = Math.min(0.28, gridFxState.tokenImpulse + 0.13);
}
