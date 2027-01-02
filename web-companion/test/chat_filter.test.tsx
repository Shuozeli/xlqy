// @vitest-environment happy-dom
import { notifications, notificationsStore } from '@mantine/notifications';
import { cleanup, fireEvent, screen, within } from '@testing-library/react';
import { afterEach, expect, it } from 'vitest';
import { Screen, toSnapshot } from '../src/app/view_model';
import { toastsFor } from '../src/ui/feedback/game_toasts';
import { fakePlay, fakeView } from './support/fakes';
import { renderWorld } from './support/world';

afterEach(() => {
  cleanup();
  notifications.clean();
});

const sample = () => fakePlay({
  chat: ['滤装说明', '回收甲', '回收乙', '提示', '喜报', '公告', '私聊内容'],
  chat_kinds: [1, 6, 7, 4, 5, 1, 2],
  chat_summaries: ['', '', '回收总额', '', '', '', ''],
  chat_sequence: 7,
});

it('filters notifications by typed kind and emits one toast for a gain run', () => {
  const before = toSnapshot(fakeView({ screen: Screen.InWorld, play: fakePlay() }));
  const after = toSnapshot(fakeView({ screen: Screen.InWorld, play: sample() }));
  expect(toastsFor(before, after).map(row => row.message)).toEqual(['滤装说明', '回收总额', '提示', '喜报', '公告', '私聊内容']);
  expect(toastsFor(before, after, 'compact').map(row => row.message)).toEqual(['滤装说明', '提示', '公告', '私聊内容']);
  expect(toastsFor(before, after, 'important').map(row => row.message)).toEqual(['滤装说明', '公告', '私聊内容']);
});

it('expands full receipts and keeps the chosen filter across tabs', async () => {
  const { user } = renderWorld({ play: sample() });
  const tab = (name: RegExp) => screen.getAllByRole('button', { name })[0];
  await user.click(tab(/聊天/));
  const log = () => within(screen.getByLabelText('聊天记录'));
  await user.click(log().getByText('回收总额'));
  expect(log().getByText('回收甲')).toBeTruthy();
  expect(log().getByText('回收乙')).toBeTruthy();
  fireEvent.change(screen.getByLabelText('系统'), { target: { value: 'important' } });
  expect(log().queryByText('回收总额')).toBeNull();
  expect(log().queryByText('提示')).toBeNull();
  expect(log().getByText('公告')).toBeTruthy();
  expect(log().getByText('私聊内容')).toBeTruthy();
  await user.click(tab(/背包/));
  await user.click(tab(/聊天/));
  expect(log().queryByText('回收乙')).toBeNull();
  fireEvent.change(screen.getByLabelText('系统'), { target: { value: 'all' } });
  expect(log().getByText('回收总额')).toBeTruthy();
});

it('updates a previously displayed gain when the next snapshot extends the run', () => {
  const view = (fields: Record<string, unknown>) => toSnapshot(fakeView({
    screen: Screen.InWorld, play: fakePlay(fields),
  }));
  const first = view({ chat: ['甲'], chat_kinds: [7], chat_sequence: 1 });
  const second = view({ chat: ['甲', '乙'], chat_kinds: [6, 7], chat_summaries: ['', '总额'], chat_sequence: 2 });
  const previous = toastsFor(view({}), first)[0];
  const next = toastsFor(first, second);
  expect(previous.id).toBeTruthy();
  expect(next).toEqual([{ message: '总额', tone: 'system', id: previous.id }]);
});

it('does not raise unread badges for hidden receipts', async () => {
  const { publish, user } = renderWorld({ play: fakePlay({ chat: ['公告'], chat_kinds: [1], chat_sequence: 1 }) });
  const tab = (name: RegExp) => screen.getAllByRole('button', { name })[0];
  await user.click(tab(/聊天/));
  fireEvent.change(screen.getByLabelText('系统'), { target: { value: 'important' } });
  await user.click(tab(/背包/));
  publish({ play: fakePlay({ chat: ['公告', '回收'], chat_kinds: [1, 7], chat_sequence: 2 }) });
  expect(within(tab(/聊天/)).queryByLabelText('有新内容')).toBeNull();
  publish({ play: fakePlay({ chat: ['公告', '回收', '公告'], chat_kinds: [1, 7, 1], chat_sequence: 3 }) });
  expect(within(tab(/聊天/)).getByLabelText('有新内容')).toBeTruthy();
});

it('keeps one expiring gain toast as the 40-row log rolls, preserving whispers and announcements', () => {
  const { publish } = renderWorld();
  const chat = (sequence: number) => fakePlay({
    chat: Array.from({length: 40}, (_, i) => String(sequence - 39 + i)),
    chat_kinds: [...Array(39).fill(6), 7],
    chat_summaries: [...Array(39).fill(''), '总额' + sequence],
    chat_sequence: sequence,
  });
  publish({ play: chat(40) });
  publish({ play: chat(41) });
  publish({ play: chat(42) });
  publish({ play: fakePlay({ chat: ['公告', '私聊内容'], chat_kinds: [1, 2], chat_sequence: 44 }) });
  const state = notificationsStore.getState();
  const items = [...state.notifications, ...state.queue];
  expect(items.map(item => item.message)).toEqual(['总额42', '公告', '私聊内容']);
  expect(items[0].autoClose).toBe(3500);
});
