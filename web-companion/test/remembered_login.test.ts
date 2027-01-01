import { describe, expect, it } from 'vitest';
import { GameDriver } from '../src/app/driver';
import { browserLoginStore, type LoginStore } from '../src/platform/remembered_login';
import { FakeFacade, FakeSocket } from './support/fakes';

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

function setup(stored: string | null) {
  const facade = new FakeFacade();
  const sockets: FakeSocket[] = [];
  const saved: Array<string | null> = [];
  const logins: LoginStore = { load: () => stored, save: (value) => saved.push(value) };
  const driver = new GameDriver({
    facade,
    url: 'ws://example.test/ws',
    createSocket: (url, protocol) => {
      const socket = new FakeSocket(url, protocol);
      sockets.push(socket);
      return socket;
    },
    accounts: { load: () => null, save: () => {} },
    logins,
    now: () => 1234,
  });
  return { facade, sockets, saved, driver };
}

describe('记住登录状态', () => {
  it('keeps and deletes the stored login text', () => {
    // Arrange
    const store = browserLoginStore(memoryStorage);
    const storage = memoryStorage();
    const kept = browserLoginStore(() => storage);

    // Act
    kept.save('xlqy-login-v1\nplayer\n少侠\ntoken');
    const loaded = kept.load();
    kept.save(null);

    // Assert
    expect(loaded).toBe('xlqy-login-v1\nplayer\n少侠\ntoken');
    expect(kept.load()).toBeNull();
    expect(store.load()).toBeNull();
  });

  it('reopening the page resumes the stored login without the login screen', () => {
    // Arrange / Act
    const { facade, sockets } = setup('stored-login');

    // Assert
    expect(facade.restored).toEqual(['stored-login']);
    expect(sockets).toHaveLength(1);
  });

  it('an unusable stored login is deleted', () => {
    // Arrange / Act
    const { saved, sockets } = setup('bad');

    // Assert
    expect(saved).toEqual([null]);
    expect(sockets).toHaveLength(0);
  });

  it('stores what the facade remembers and revokes on a socket of its own', () => {
    // Arrange
    const { facade, sockets, saved, driver } = setup(null);
    facade.login_store.push('remembered', '');
    facade.revoke_frames.push(new Uint8Array([9]));

    // Act
    driver.toggleRememberLogin();
    expect(sockets[0].offered).toBe('rk1');
    sockets[0].serverOpens('rk1');

    // Assert
    expect(saved).toEqual(['remembered', null]);
    expect(sockets[0].sent).toEqual([new Uint8Array([9])]);
    expect(sockets[0].closed).toEqual([1000]);
  });
});
