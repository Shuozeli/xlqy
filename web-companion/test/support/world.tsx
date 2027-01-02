// Render helpers for component tests: a GameDriver over FakeFacade inside the
// real providers (Mantine env "test": no transitions, no portals).
import { render } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { act } from 'react';
import { GameDriver } from '../../src/app/driver';
import { App } from '../../src/ui/App';
import { Providers } from '../../src/ui/Root';
import { FakeFacade, FakeSocket, fakePlay, freeable } from './fakes';

export function fakeItem(fields: Partial<Record<string, unknown>> = {}) {
  return freeable({
    slot: 3,
    slot_label: '第4格',
    discard_guard: '18446744073709551615',
    name: '馒头',
    icon_id: '',
    quantity: 3,
    quality: 0,
    usable: true,
    equippable: false,
    detail: ['恢复生命 100'],
    ...fields,
  });
}

export function fakeSheet(fields: Partial<Record<string, unknown>> = {}) {
  return freeable({
    name: '网页角色',
    level: 30,
    profession: '道家',
    map: '杭州城',
    presence: '网页端在线',
    attributes: [
      freeable({ label: '生命', value: '80/100' }),
      freeable({ label: '内力', value: '20/50' }),
      freeable({ label: '金钱', value: '5000' }),
    ],
    equipment: [],
    bag: [fakeItem()],
    warehouse: [],
    friends: [],
    pk_mode: 0,
    pk_mode_label: '和平',
    pk_value: 0,
    pk_tier: '白名',
    logout_countdown: 0,
    ...fields,
  });
}

export function renderWorld(fields: Partial<Record<string, unknown>> = {}) {
  const facade = new FakeFacade();
  facade.view_fields = { screen: 4, sheet: fakeSheet(), play: fakePlay(), ...fields };
  facade.rev = 1;
  const driver = new GameDriver({
    facade,
    url: 'ws://example.test/ws',
    createSocket: (url) => new FakeSocket(url),
    accounts: { load: () => null, save: () => {} },
    now: () => 0,
  });
  const user = userEvent.setup();
  const screen = render(
    <Providers driver={driver} env="test">
      <App />
    </Providers>,
  );
  /** Apply new facade fields and let the driver publish them. */
  const publish = (next: Partial<Record<string, unknown>>) =>
    act(() => {
      facade.publish(next);
      driver.tick();
    });
  return { facade, driver, user, screen, publish };
}
