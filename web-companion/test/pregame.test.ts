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
  it('registration opens the socket like a login', () => {
    // Arrange
    const facade = new FakeFacade();
    const { driver, sockets } = driverWith(facade);

    // Act
    driver.submitRegistration();

    // Assert
    expect(facade.calls).toEqual(['register']);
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
  it('registers over a new socket and refuses an empty password', () => {
    // Arrange
    const facade = new WebFacade(null);
    facade.edit_account('newweb');

    // Act
    facade.submit_registration();
    const refused = toSnapshot(facade.view()).status;
    facade.edit_password('secret');
    facade.submit_registration();
    const action = facade.next_transport();

    // Assert
    expect(refused).toBe('请输入游戏账号和密码');
    expect(action).toBe(TransportOpen);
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
