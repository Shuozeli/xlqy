import { describe, expect, it } from 'vitest';
import { GameDriver } from '../src/app/driver';
import { toPlay } from '../src/app/play_model';
import type { PlayView } from '../src/generated/facade/xlqy_web_facade.js';
import type { AccountStore } from '../src/platform/remembered_account';
import { FakeFacade, FakeSocket, fakePlay, freeable } from './support/fakes';

const accounts: AccountStore = { load: () => null, save: () => {} };

function setup(loadAsset?: (path: string) => Promise<Uint8Array>) {
  const facade = new FakeFacade();
  const driver = new GameDriver({
    facade,
    url: 'ws://example.test/ws',
    createSocket: (url) => new FakeSocket(url),
    accounts,
    now: () => 0,
    loadAsset,
  });
  return { facade, driver };
}

describe('gameplay events', () => {
  it('forwards every in-world intent to the facade unchanged', () => {
    // Arrange
    const { facade, driver } = setup();

    // Act
    driver.travelToMapNpc(2, true);
    driver.talkToNearby(1);
    driver.travelToPortal(0);
    driver.stopTravel();
    driver.useItem(3);
    driver.equipItem(4);
    driver.unequipItem(7);
    driver.discardItem(5, '18', 'drop');
    driver.depositItem(6);
    driver.withdrawItem(8);
    driver.buyItem(1, 2);
    driver.sellItem(9, 3);
    driver.closePanel();
    driver.dialogueSay(1);
    driver.dialogueInput('张三');
    driver.dialogueCancel();
    driver.dialogueClose();
    driver.assistantStart();
    driver.assistantStop();
    driver.sendChat(5, '在吗', '好友');

    // Assert
    expect(facade.calls).toEqual([
      'travel-npc:2:true',
      'talk:1',
      'portal:0',
      'stop',
      'use:3',
      'equip:4',
      'unequip:7',
      'drop:5:18',
      'deposit:6',
      'withdraw:8',
      'buy:1:2',
      'sell:9:3',
      'close-panel',
      'say:1',
      'input:张三',
      'dialogue-cancel',
      'dialogue-close',
      'assistant-start',
      'assistant-stop',
      'chat:5:在吗:好友',
    ]);
  });

  it('loads the wanted map frame once and hands the bytes to the facade', async () => {
    // Arrange
    const requested: string[] = [];
    const { facade, driver } = setup(async (path) => {
      requested.push(path);
      return new Uint8Array([1, 2, 3]);
    });
    facade.view_fields = { screen: 4, play: undefined };

    // Act
    facade.view_fields = { screen: 4, get play() { return fakePlay({ map_asset: 'nav/0123456789abcdef.fbs' }); } };
    driver.stopTravel();
    driver.stopTravel();
    await Promise.resolve();
    await Promise.resolve();

    // Assert
    expect(requested).toEqual(['nav/0123456789abcdef.fbs']);
    expect(facade.calls).toContain('map:3');
  });

  it('backs off a failed map load and allows explicit retry', async () => {
    // Arrange
    let attempts = 0;
    const { facade, driver } = setup(async () => {
      attempts += 1;
      throw new Error('offline');
    });
    facade.view_fields = { screen: 4, get play() { return fakePlay({ map_asset: 'nav/0123456789abcdef.fbs' }); } };

    // Act
    driver.stopTravel();
    await Promise.resolve();
    await Promise.resolve();
    driver.stopTravel();

    // Assert
    expect(attempts).toBe(1);
    driver.retryMap();
    expect(attempts).toBe(2);
  });
});

describe('toPlay', () => {
  it('copies navigation, dialogue and shop views and frees them', () => {
    // Arrange
    const npc = freeable({ name: '药店老板', where_text: '10,15', mark: '!' });
    const row = freeable({ name: '金创药', price: '50金', icon_id: '', available: true, max_quantity: 10000 });
    const shop = freeable({ title: '药店老板的商店', rows: [row], balance: '' });
    const dialogue = freeable({
      speaker: '药店老板',
      text: '客官要买点什么？',
      choices: ['买东西', '告辞'],
      awaiting_reply: true,
      wants_input: false,
      can_cancel: false,
    });
    const view = fakePlay({ dialogue, shop, warehouse_open: true, notices: ['已到达 药店老板'] }) as {
      navigation: { nearby: unknown[] };
    };
    view.navigation.nearby = [npc];

    // Act
    const play = toPlay(view as unknown as PlayView);

    // Assert
    expect(play.navigation.nearby).toEqual([{ name: '药店老板', where: '10,15', mark: '!' }]);
    expect(play.dialogue?.choices).toEqual(['买东西', '告辞']);
    expect(play.shop?.rows[0]).toEqual({
      name: '金创药',
      price: '50金',
      iconId: '',
      available: true,
      maxQuantity: 10000,
    });
    expect(play.shop?.balance).toBe('');
    expect(play.warehouseOpen).toBe(true);
    expect(play.notices).toEqual(['已到达 药店老板']);
    expect([npc.freed, row.freed, shop.freed, dialogue.freed]).toEqual([true, true, true, true]);
  });
});

describe('map asset requests', () => {
  it('fetches a map file again once an earlier request was answered', async () => {
    // Arrange
    const loads: string[] = [];
    const { facade, driver } = setup(async (path) => {
      loads.push(path);
      return new Uint8Array([1]);
    });
    const want = (asset: string) => {
      facade.view_fields = { ...facade.view_fields, screen: 4, play: fakePlay({ map_asset: asset }) };
    };
    want('nav/a.fbs');
    driver.stopTravel();
    await Promise.resolve();
    want('');
    driver.stopTravel();

    // Act
    want('nav/a.fbs');
    driver.stopTravel();

    // Assert
    expect(loads).toEqual(['nav/a.fbs', 'nav/a.fbs']);
  });
});

it('limits retries of a delivered but undecodable map and publishes a retry action', async () => {
  let clock = 0;
  let requests = 0;
  const facade = new FakeFacade();
  const driver = new GameDriver({
    facade, accounts, now: () => clock, url: 'ws://example.test/ws',
    createSocket: (url) => new FakeSocket(url),
    loadAsset: async () => { requests++; return new Uint8Array([0]); },
  });
  const tick = async (time: number) => {
    clock = time;
    facade.publish({ screen: 4, play: fakePlay({ map_asset: 'nav/a.fbs' }) });
    driver.tick();
    await Promise.resolve();
  };
  await tick(0);
  await tick(100);
  expect(requests).toBe(1);
  await tick(1000);
  await tick(3000);
  await tick(8000);
  expect(requests).toBe(3);
  expect(driver.mapFailed).toBe(true);
  driver.retryMap();
  expect(requests).toBe(4);
});

it('ignores a late response after leaving and returning to the same map', async () => {
  const pending: Array<(data: Uint8Array) => void> = [];
  const { facade, driver } = setup(() => new Promise<Uint8Array>((resolve) => pending.push(resolve)));
  for (const map_asset of ['nav/a.fbs', 'nav/b.fbs', 'nav/a.fbs']) {
    facade.publish({ screen: 4, play: fakePlay({ map_asset }) });
    driver.tick();
  }
  expect(pending).toHaveLength(3);
  pending[0](new Uint8Array(1));
  pending[1](new Uint8Array(2));
  pending[2](new Uint8Array(3));
  await Promise.resolve();
  expect(facade.calls.filter((call) => call.startsWith('map:'))).toEqual(['map:3']);
});
