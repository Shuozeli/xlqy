import { readFileSync } from 'node:fs';
import { beforeAll, describe, expect, it } from 'vitest';
import { GameDriver } from '../src/app/driver';
import { TransportOpen } from '../src/app/facade_port';
import { Screen, toSnapshot } from '../src/app/view_model';
import { initSync, WebFacade } from '../src/generated/facade/xlqy_web_facade.js';
import { FakeFacade, FakeSocket } from './support/fakes';

beforeAll(() => {
  const url = new URL('../src/generated/facade/xlqy_web_facade_bg.wasm', import.meta.url);
  initSync({ module: readFileSync(url) });
});

function driverWith(facade: FakeFacade) {
  const sockets: FakeSocket[] = [];
  const driver = new GameDriver({
    facade,
    register: async () => new Response("ok=1"),
    url: 'ws://example.test/ws',
    createSocket: (url) => {
      const socket = new FakeSocket(url);
      sockets.push(socket);
      return socket;
    },
    accounts: { load: () => null, save: () => {} },
  });
  return { driver, sockets };
}

describe('注册 and 创建角色 (driver)', () => {
  it('registration waits for the account service before opening the game socket', async () => {
    // Arrange
    const facade = new FakeFacade();
    const { driver, sockets } = driverWith(facade);

    // Act
    const pending = driver.submitRegistration('12345', 'secret');
    expect(sockets).toHaveLength(0);
    await pending;

    // Assert
    expect(facade.calls).toEqual(['register', 'registered', 'submit']);
    expect(sockets).toHaveLength(1);
  });

  it('forwards the create-character intents to the facade', () => {
    // Arrange
    const facade = new FakeFacade();
    const { driver } = driverWith(facade);

    // Act
    driver.openCharacterCreate();
    driver.chooseProfession(2);
    driver.chooseGender(1);
    driver.editCharacterName('网页道士');
    driver.submitCharacterCreate();
    driver.backToCharacterSelect();
    driver.assistantConfig.chat(true, 4, 90, '收徒');
    driver.assistantConfig.filterLines(4, '山贼');

    // Assert
    expect(facade.calls).toEqual([
      'open-create',
      'profession:2',
      'gender:1',
      'character-name:网页道士',
      'create',
      'back-to-select',
      'assistant_set_chat:true:4:90:收徒',
      'assistant_set_filter_lines:4:山贼',
    ]);
  });
});

describe('注册 and 创建角色 (wasm)', () => {
  it('checks the registration form and decodes the official response before login', () => {
    const facade = new WebFacade(null);
    facade.edit_account('newweb');
    expect(() => facade.registration_form('12345', '')).toThrow();
    facade.edit_password('secret');
    expect(facade.registration_form('12345', 'secret')).toBe('account=newweb&password=secret&qq=12345');
    expect(facade.next_transport()).toBeUndefined();
    expect(() => facade.registration_answer(400, 'ok=0&message=refused')).toThrow();
    facade.registration_answer(200, 'ok=1');
    facade.submit_login();
    expect(facade.next_transport()).toBe(TransportOpen);
    expect(toSnapshot(facade.view()).screen).toBe(Screen.Connecting);
    facade.free();
  });

  it('the create screen is not shown before the character list', () => {
    // Arrange
    const facade = new WebFacade(null);

    // Act
    const snapshot = toSnapshot(facade.view());

    // Assert
    expect(snapshot.create).toBeNull();
    expect(snapshot.canCreateCharacter).toBe(true);
    facade.free();
  });
});
