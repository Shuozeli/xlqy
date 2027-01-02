/** A HUD tap with nothing to act on: answer locally, as the source HUD does (shown by `Toasts`). */
export function localNotice(text: string): void {
  window.dispatchEvent(new CustomEvent('xlqy-notice', { detail: text }));
}
