// 语言 / Language: the display language chosen on the login page or in game,
// remembered per browser. Nothing stored means the browser language (Chinese
// for zh-*, English otherwise); the choice is sent with the login, and at once
// in game. Storage can be unavailable; that is not an error.
const KEY = 'xlqy.locale';

export interface LocaleStore {
  load(): string | null;
  save(code: string): void;
}

export function browserLocaleStore(storage: () => Storage = () => localStorage): LocaleStore {
  return {
    load() {
      try {
        return storage().getItem(KEY);
      } catch {
        return null;
      }
    },
    save(code) {
      try {
        storage().setItem(KEY, code);
      } catch {
        /* private mode or blocked storage */
      }
    },
  };
}

/** The first-run default for a browser language tag (`navigator.language`). */
export function systemLocale(language: string | undefined): 'zh' | 'en' {
  return /^zh/i.test(language ?? '') ? 'zh' : 'en';
}
