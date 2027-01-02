// @vitest-environment happy-dom
import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, expect, it } from 'vitest';
import { GameDriver } from '../src/app/driver';
import { toAssistantConfig } from '../src/app/social_model';
import type { AssistantConfigView } from '../src/generated/facade/xlqy_web_facade.js';
import { Providers } from '../src/ui/Root';
import { FilterPage } from '../src/ui/assistant/pages/FilterPage';
import { ActivitiesPage } from '../src/ui/assistant/pages/TogglePages';
import { FakeFacade, FakeSocket, fakeAssistantConfig } from './support/fakes';

// Mantine's autosizing textarea listens for font loads, absent in happy-dom.
Object.defineProperty(document, 'fonts', { value: new EventTarget(), configurable: true });
afterEach(cleanup);

function setup(combat: boolean, compact = false) {
  const facade = new FakeFacade();
  const driver = new GameDriver({
    facade,
    url: 'ws://example.test/ws',
    createSocket: (url) => new FakeSocket(url),
    accounts: { load: () => null, save: () => {} },
  });
  const base = toAssistantConfig(fakeAssistantConfig({ editable: true }) as AssistantConfigView);
  const config = {
    ...base,
    activities: [{ key: '4', label: '自动打怪', on: combat, note: '' }],
    pages: {
      ...base.pages,
      attackGrades: ['白', '绿', '蓝', '紫', '金'].map((label, i) => ({ label, key: String(i), on: false, note: '' })),
      filters: [{ activity: 4, title: '打怪过滤', caption: '完整怪名', enabled: true, lines: '  ' }],
    },
  };
  const Page = compact ? ActivitiesPage : FilterPage;
  render(<Providers driver={driver} env="test"><Page config={config} /></Providers>);
  return facade;
}

it.each([true, false])('shows a one-command recovery on either page, compact=%s', (compact) => {
  const facade = setup(true, compact);
  expect(screen.getByText(/未选品质/)).toBeTruthy();
  expect(screen.getByText(/名单为空/)).toBeTruthy();
  fireEvent.click(screen.getByRole('button', { name: '恢复全选' }));
  expect(facade.calls.filter((call) => call.startsWith('assistant_'))).toEqual(['assistant_select_all_grades']);
});

it('stays quiet about disabled combat and checks an empty list as the user types', () => {
  setup(false);
  expect(screen.queryByText(/未选品质/)).toBeNull();
  expect(screen.getByText(/名单为空/)).toBeTruthy();
  fireEvent.change(screen.getByRole('textbox'), { target: { value: '锦鸡' } });
  expect(screen.queryByText(/名单为空/)).toBeNull();
});
