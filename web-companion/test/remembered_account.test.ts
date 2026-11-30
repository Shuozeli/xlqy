import { describe, expect, it } from 'vitest';
import { browserAccountStore } from '../src/platform/remembered_account';

function memoryStorage(): Storage {
  const data = new Map<string, string>();
  return {
    get length() {
      return data.size;
    },
    clear: () => data.clear(),
    getItem: (key) => data.get(key) ?? null,
    key: () => null,
    removeItem: (key) => void data.delete(key),
    setItem: (key, value) => void data.set(key, value),
  };
}

describe('browserAccountStore', () => {
  it('saves, loads and forgets the account name', () => {
    // Arrange
    const storage = memoryStorage();
    const store = browserAccountStore(() => storage);

    // Act
    store.save('webplayer');
    const loaded = store.load();
    store.save(null);

    // Assert
    expect(loaded).toBe('webplayer');
    expect(store.load()).toBeNull();
  });

  it('treats unavailable storage as nothing remembered', () => {
    // Arrange
    const store = browserAccountStore(() => {
      throw new Error('blocked');
    });

    // Act
    store.save('webplayer');

    // Assert
    expect(store.load()).toBeNull();
  });
});
