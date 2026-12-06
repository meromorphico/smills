
export function fixStuckAlt(): () => void {
  const onKeydown = (e: KeyboardEvent) => {
    if (e.isComposing || e.ctrlKey || e.metaKey || e.getModifierState('AltGraph')) return;
    if (e.code === 'Space') return;
    if (!e.altKey || e.key.length !== 1) return;
    if (e.code.startsWith('Numpad')) return;
    const el = document.activeElement;
    if (!(el instanceof HTMLTextAreaElement) && !(el instanceof HTMLInputElement)) return;
    if (el.readOnly) return;
    e.preventDefault();
    const start = el.selectionStart ?? el.value.length;
    const end = el.selectionEnd ?? start;
    el.value = el.value.slice(0, start) + e.key + el.value.slice(end);
    try {
      el.setSelectionRange(start + 1, start + 1);
    } catch {

    }
    el.dispatchEvent(new Event('input', { bubbles: true }));
  };

  window.addEventListener('keydown', onKeydown, true);
  return () => window.removeEventListener('keydown', onKeydown, true);
}
