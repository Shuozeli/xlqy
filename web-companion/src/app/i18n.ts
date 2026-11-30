// Page text i18n (docs/design/i18n-english.md §3.3). The Chinese literal is
// the key; the tables live in the facade WASM (`t`, `tf`), never in the JS
// bundle. Until the driver installs the facade, and for Chinese, the source
// text is returned unchanged.

export interface Translator {
  t(source: string): string;
  tf(source: string, values: string[]): string;
}

let active: Translator | null = null;

/** Called by the driver once the facade exists (and by tests). */
export function installTranslator(translator: Translator | null): void {
  active = translator;
}

/** `t('背包')`: page text in the chosen language. */
export function t(source: string): string {
  return active ? active.t(source) : source;
}

/**
 * `tf('本周活跃 ${points}', [points])`: a template whose `${...}` parts are
 * filled with `values` in order. The key is the template text as written.
 */
export function tf(source: string, values: readonly unknown[]): string {
  const strings = values.map((value) => String(value));
  if (active) return active.tf(source, strings);
  let index = 0;
  return source.replace(/\$\{[^}]*\}/g, () => strings[index++] ?? '');
}
