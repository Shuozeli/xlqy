// 记住登录状态: the remembered login (account, last character and the
// server-issued resume token; never the password), encoded by the facade.
// Storage can be unavailable; that is not an error.
const KEY = 'xlqy.remembered-login';

export interface LoginStore {
  load(): string | null;
  /** `null` deletes the remembered login. */
  save(stored: string | null): void;
}

export function browserLoginStore(storage: () => Storage = () => localStorage): LoginStore {
  return {
    load() {
      try {
        return storage().getItem(KEY);
      } catch {
        return null;
      }
    },
    save(stored) {
      try {
        if (stored) storage().setItem(KEY, stored);
        else storage().removeItem(KEY);
      } catch {
        /* private mode or blocked storage */
      }
    },
  };
}
