import { describe, expect, it } from 'vitest';
import { GameDriver } from '../src/app/driver';
import type { AccountStore } from '../src/platform/remembered_account';
import { FakeFacade, FakeSocket } from './support/fakes';

function setup() {
  const facade = new FakeFacade();
  const sockets: FakeSocket[] = [];
  const saved: Array<string | null> = [];
  const accounts: AccountStore = { load: () => null, save: (account) => saved.push(account) };
  const driver = new GameDriver({
    facade,
    url: 'ws://example.test/ws',
    createSocket: (url, protocol) => {
      const socket = new FakeSocket(url, protocol);
      sockets.push(socket);
      return socket;
    },
    accounts,
    now: () => 1234,
  });
  return { facade, sockets, saved, driver };
}

describe('GameDriver', () => {
  it('opens the socket when the facade asks and sends the login frame on open', () => {
    // Arrange
    const { facade, sockets, driver } = setup();

    // Act
    driver.submitLogin();
    sockets[0].serverOpens();

    // Assert
    expect(sockets).toHaveLength(1);
    expect(sockets[0].binaryType).toBe('arraybuffer');
    expect(facade.calls).toEqual(['submit', 'open']);
    expect(sockets[0].sent).toHaveLength(1);
  });

  it('offers the engine subprotocol and tells the facade what the server agreed to', () => {
    // Arrange
    const { facade, sockets, driver } = setup();

    // Act
    driver.submitLogin();
    sockets[0].serverOpens('eng1');

    // Assert
    expect(sockets[0].offered).toBe('eng1');
    expect(facade.socket_protocols).toEqual(['eng1']);
    expect(facade.calls).toEqual(['submit', 'open']);
  });

  it('forwards binary messages as bytes and refuses text frames', () => {
    // Arrange
    const { facade, sockets, driver } = setup();
    driver.submitLogin();
    sockets[0].serverOpens();

    // Act
    sockets[0].onmessage?.({ data: new Uint8Array([1, 2, 3]).buffer });
    sockets[0].onmessage?.({ data: '{"json":true}' });

    // Assert
    expect(facade.calls).toContain('message:3');
    expect(sockets[0].closed).toEqual([1003]);
  });

  it('reports a server close to the facade and closes the socket on logout', () => {
    // Arrange
    const { facade, sockets, driver } = setup();
    driver.submitLogin();
    sockets[0].serverOpens();

    // Act
    driver.logout();
    driver.submitLogin();
    sockets[1].serverCloses();

    // Assert
    expect(sockets[0].closed).toEqual([1000]);
    expect(facade.calls.at(-1)).toBe('close');
  });

  it('publishes a new snapshot only when the facade revision changes', () => {
    // Arrange
    const { driver } = setup();
    const seen: string[] = [];
    driver.subscribe((snapshot) => seen.push(snapshot.account));

    // Act
    driver.editAccount('webplayer');
    driver.tick();

    // Assert
    expect(seen).toEqual(['webplayer']);
  });

  it('remembers only the account name, and only when 记住账号 is on', () => {
    // Arrange
    const { driver, saved } = setup();
    driver.editAccount('webplayer');
    driver.submitLogin();

    // Act
    driver.toggleRemember();
    driver.submitLogin();

    // Assert
    expect(saved).toEqual([null, 'webplayer']);
  });

  it('passes the clock to the facade on tick', () => {
    // Arrange
    const { facade, driver } = setup();

    // Act
    driver.tick();

    // Assert
    expect(facade.calls).toEqual(['tick:1234']);
  });
});
