// @vitest-environment happy-dom
import { screen, within } from '@testing-library/react';
import { describe, expect, it } from 'vitest';
import { fakePlay, freeable } from './support/fakes';
import { fakeSheet, renderWorld } from './support/world';

async function openBagItem(user: ReturnType<typeof renderWorld>['user']) {
  await user.click(screen.getAllByRole('button', { name: /背包/ })[0]);
  await user.click(screen.getByRole('listitem', { name: /馒头/ }));
  await user.click(screen.getByRole('button', { name: '丢弃' }));
}

describe('bag capacity', () => {
  it('counts ordinary slots separately from stack quantities and Treasure Bag equipment', async () => {
    const { user, publish, facade } = renderWorld();
    await user.click(screen.getAllByRole('button', { name: /背包/ })[0]);
    expect(screen.getByText('百宝囊物品不占普通背包格')).toBeTruthy();

    for (const count of [0, 25]) {
      publish({ sheet: fakeSheet({ vault_equipment_count: count }) });
      expect(screen.getByRole('heading', { name: '普通背包 · 1/1000' })).toBeTruthy();
      expect(screen.getByText(`百宝囊不占普通背包格 · 装备 ${count} 件`)).toBeTruthy();
    }
    await user.click(screen.getByText('仓库（0）'));
    expect(screen.getByRole('heading', { name: '仓库 · 0/2000' })).toBeTruthy();
    expect(screen.queryByText(/百宝囊/)).toBeNull();
    await user.click(screen.getByText('背包（1）'));
    expect(facade.calls.filter((call) => call === 'guide')).toHaveLength(1);
  });
});

describe('item drop confirmation', () => {
  it('confirms the entire stack and passes its original guard through the menu destroy path', async () => {
    const { facade, user } = renderWorld();
    await user.click(screen.getAllByRole('button', { name: /背包/ })[0]);
    await user.click(screen.getByRole('listitem', { name: /馒头/ }));
    await user.click(screen.getByRole('button', { name: '销毁' }));
    const dialog = within(screen.getByRole('dialog', { name: '销毁物品' }));
    expect(dialog.getByText(/销毁 馒头×3.*整组永久删除/)).toBeTruthy();
    expect(facade.calls.some((call) => call.startsWith('destroy:'))).toBe(false);
    await user.click(dialog.getByRole('button', { name: '销毁' }));
    expect(facade.calls).toContain('destroy:3:18446744073709551615');
  });

  it('does not drop when the confirmation is cancelled', async () => {
    // Arrange
    const { facade, user } = renderWorld();
    await openBagItem(user);

    // Act
    await user.click(within(screen.getByRole('dialog', { name: '丢弃物品' })).getByRole('button', { name: '取消' }));

    // Assert
    expect(facade.calls).not.toContain('drop:3:18446744073709551615');
  });

  it('drops only after 丢弃 is confirmed in the modal', async () => {
    // Arrange
    const { facade, user } = renderWorld();
    await openBagItem(user);
    const dialog = screen.getByRole('dialog', { name: '丢弃物品' });
    expect(within(dialog).getByText('丢弃 馒头×3？整组永久删除，不会落地。')).toBeTruthy();
    expect(facade.calls).not.toContain('drop:3:18446744073709551615');

    // Act
    await user.click(within(dialog).getByRole('button', { name: '丢弃' }));

    // Assert
    expect(facade.calls).toContain('drop:3:18446744073709551615');
  });
});

describe('status bar', () => {
  it('shows the new 生命, 金钱 and map when the facade publishes them', () => {
    // Arrange
    const { publish } = renderWorld();
    const sheet = fakeSheet({
      attributes: [
        freeable({ label: '生命', value: '35/100' }),
        freeable({ label: '内力', value: '50/50' }),
        freeable({ label: '金钱', value: '7777' }),
      ],
    });

    // Act
    publish({ sheet, play: fakePlay({ navigation: { ...navigation(), map: '洛阳城' } }) });

    // Assert
    const bar = screen.getByRole('region', { name: '状态栏' });
    expect(within(bar).getByText('35/100')).toBeTruthy();
    expect(within(bar).getByText('7777')).toBeTruthy();
    expect(within(bar).getByText('洛阳城')).toBeTruthy();
    expect(within(bar).getByText('网页端在线')).toBeTruthy();
  });
});

describe('tab navigation', () => {
  it('switches the main panel when a bottom tab is pressed', async () => {
    // Arrange
    const { user } = renderWorld();

    // Act
    await user.click(screen.getAllByRole('button', { name: /导航/ })[0]);

    // Assert
    expect(screen.getByRole('heading', { name: '导航 · 杭州城' })).toBeTruthy();
    expect(screen.getAllByRole('button', { name: /导航/ })[0].getAttribute('aria-current')).toBe('page');
  });
});

describe('NPC task marks', () => {
  it('shows the task mark next to a marked NPC in the 导航 lists', async () => {
    // Arrange
    const npc = freeable({ name: '新手指导员', where_text: '57,121', mark: '!' });
    const plain = freeable({ name: '药店老板', where_text: '10,15', mark: '' });
    const { user } = renderWorld({
      play: fakePlay({ navigation: { ...navigation(), nearby: [npc, plain] } }),
    });

    // Act
    await user.click(screen.getAllByRole('button', { name: /导航/ })[0]);

    // Assert
    const marks = screen.getAllByLabelText('任务标志');
    expect(marks.map((mark) => mark.textContent)).toEqual(['!']);
  });
});

describe('NPC dialogue modal', () => {
  it('sends the chosen reply to the facade', async () => {
    // Arrange
    const dialogue = freeable({
      speaker: '药店老板',
      text: '客官要买点什么？',
      choices: ['买药', '离开'],
      awaiting_reply: true,
      wants_input: false,
      can_cancel: false,
    });
    const { facade, user } = renderWorld({ play: fakePlay({ dialogue }) });
    const modal = screen.getByRole('dialog', { name: '对话 · 药店老板' });

    // Act
    await user.click(within(modal).getByRole('button', { name: '离开' }));

    // Assert
    expect(within(modal).getByText('客官要买点什么？')).toBeTruthy();
    expect(facade.calls).toContain('say:1');
  });
});

describe('NPC dialogue close', () => {
  it('sends 结束对话 to the facade and closes when the projection drops the node', async () => {
    // Arrange
    const dialogue = freeable({
      speaker: '酒楼伙计',
      text: '客官要点什么？',
      choices: [],
      awaiting_reply: true,
      wants_input: false,
      can_cancel: false,
    });
    const { facade, user, publish } = renderWorld({ play: fakePlay({ dialogue }) });

    // Act
    await user.click(screen.getByRole('button', { name: '结束对话' }));
    const openUntilAnswered = screen.queryByRole('dialog', { name: '对话 · 酒楼伙计' });
    publish({ play: fakePlay({ dialogue: undefined }) });

    // Assert
    expect(facade.calls).toContain('dialogue-close');
    expect(openUntilAnswered).toBeTruthy();
    expect(screen.queryByRole('dialog', { name: '对话 · 酒楼伙计' })).toBeNull();
    expect(screen.queryByRole('button', { name: '打开对话' })).toBeNull();
  });
});

function navigation() {
  return freeable({
    status: '',
    active: false,
    map: '杭州城',
    map_loaded: false,
    map_npcs: [],
    nearby: [],
    guide: [],
    portals: [],
    maps: [],
    browse_map: '',
    browse_loaded: false,
    browse_npcs: [],
    route: [],
  });
}

it('keeps an active NPC search editable when the list gets shorter', async () => {
  const play = (count: number) => fakePlay({ navigation: {
    ...navigation(),
    nearby: Array.from({ length: count }, (_, i) => freeable({ name: '商人' + i, where_text: '10,15', mark: '' })),
  } });
  const { user, publish } = renderWorld({ play: play(11) });
  await user.click(screen.getAllByRole('button', { name: /导航/ })[0]);
  await user.type(screen.getByLabelText('搜索名字'), '商人10');
  publish({ play: play(2) });
  await user.clear(screen.getByLabelText('搜索名字'));
  expect(screen.getByText('商人0')).toBeTruthy();
});

it('uses a stable guide destination after filtering and never offers a restricted teleport', async () => {
  const guide = [
    freeable({ name: '秘境', label: '秘境', track: 3, range: '5万–6万', status: 3, selectable: false }),
    freeable({ name: '五行山东', label: '五行山东', track: 1, range: '2万3千–2万7千', status: 1, selectable: true }),
  ];
  const { facade, user } = renderWorld({ play: fakePlay({ navigation: { ...navigation(), guide } }) });
  await user.click(screen.getAllByRole('button', { name: /导航/ })[0]);
  await user.click(screen.getByRole('button', { name: /战力找图/ }));
  expect(facade.calls).toContain('guide');
  expect(screen.getByText('不可直传')).toBeTruthy();
  expect(screen.getAllByRole('button', { name: '传送' })).toHaveLength(1);
  await user.selectOptions(screen.getByLabelText('地图分类'), '华东挂机');
  expect(screen.queryByText('不可直传')).toBeNull();
  await user.type(screen.getByLabelText('搜索地图'), '五行');
  await user.click(screen.getByRole('button', { name: '传送' }));
  expect(facade.calls).toContain('land:五行山东');
});
