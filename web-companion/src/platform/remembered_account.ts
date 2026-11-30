// 记住账号: like the desktop client, only the account name is remembered
// (never the password). Storage can be unavailable; that is not an error.
const KEY = 'xlqy.remembered-account';

export interface AccountStore {
  load(): string | null;
  save(account: string | null): void;
}

export function browserAccountStore(storage: () => Storage = () => localStorage): AccountStore {
  return {
    load() {
      try {
        return storage().getItem(KEY);
      } catch {
        return null;
      }
    },
    save(account) {
      try {
        if (account) storage().setItem(KEY, account);
        else storage().removeItem(KEY);
      } catch {
        /* private mode or blocked storage */
      }
    },
  };
}
