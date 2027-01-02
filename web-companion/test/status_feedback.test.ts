import { describe, expect, it } from 'vitest';
import { toPages } from '../src/app/assistant_pages';
import { freshLines } from '../src/app/fresh_lines';
import { LinkMonitor } from '../src/app/link_monitor';
import { statusLine } from '../src/app/status_line';
import { emptySnapshot, Screen, toSnapshot } from '../src/app/view_model';
import { toastsFor } from '../src/ui/feedback/game_toasts';
import { fakePlay, fakeView, freeable } from './support/fakes';

describe('freshLines', () => {
  it('returns only lines added after the capped log shifted', () => {
    // Arrange
    const previous = ['a', 'b', 'c'];
    const next = ['b', 'c', 'd', 'e'];

    // Act
    const fresh = freshLines(previous, next);

    // Assert
    expect(fresh).toEqual(['d', 'e']);
  });
});

describe('statusLine', () => {
  it('reads 生命, 内力 and 金钱 from the sheet rows', () => {
    // Arrange
    const rows = [
      { label: '生命', value: '80/100' },
      { label: '内力', value: '20/50' },
      { label: '金钱', value: '5000' },
    ];

    // Act
    const line = statusLine(rows);

    // Assert
    expect(line).toEqual({ life: { current: 80, max: 100 }, mana: { current: 20, max: 50 }, gold: '5000' });
  });
});

describe('LinkMonitor', () => {
  it('times a sent frame until the next received frame and smooths later samples', () => {
    // Arrange
    const link = new LinkMonitor();
    link.opened();
    link.sent(1000);
    link.received(1100);
    link.sent(2000);

    // Act
    link.received(2200);

    // Assert
    expect(link.state).toEqual({ connected: true, latencyMs: 130 });
  });

  it('clears the latency when the socket closes', () => {
    // Arrange
    const link = new LinkMonitor();
    link.opened();
    link.sent(0);
    link.received(50);

    // Act
    link.closed();

    // Assert
    expect(link.state).toEqual({ connected: false, latencyMs: null });
  });
});

describe('toastsFor', () => {
  function world(play: unknown) {
    return toSnapshot(fakeView({ screen: Screen.InWorld, play }));
  }

  it('toasts new notices and whispers from others, not my own whisper', () => {
    // Arrange
    const before = world(fakePlay({ notices: ['旧消息'], chat: [] }));
    const after = world(fakePlay({ notices: ['旧消息', '获得 馒头×1'], chat: ['【私】你对乙说：嗨', '【私】乙：你好'] }));

    // Act
    const toasts = toastsFor(before, after);

    // Assert
    expect(toasts.map((t) => t.message)).toEqual(['获得 馒头×1', '【私】乙：你好']);
  });

  it('reports a kick when the world is left with a reason', () => {
    // Arrange
    const before = world(fakePlay());
    const after = { ...emptySnapshot, screen: Screen.Login, status: '您的帐号已在别处登录' };

    // Act
    const toasts = toastsFor(before, after);

    // Assert
    expect(toasts).toEqual([{ message: '您的帐号已在别处登录', tone: 'bad', title: '已离开游戏' }]);
  });
});

describe('toPages', () => {
  it('copies the 挂机设置 pages and frees the views', () => {
    // Arrange
    const filter = freeable({ activity: 4, title: '打怪过滤', caption: '只打这些怪', enabled: true, lines: '野狼\n山贼' });
    const pages = freeable({
      filters: [filter],
      legacy_filters: [],
      attack_grades: [freeable({ key: '0', label: '白怪', on: false, note: '' })],
      meditation: [freeable({ label: '生命', enabled: true, threshold: 30 })],
      escape: [freeable({ key: '0', label: '遇绿怪逃跑', on: false, note: '' })],
      efficiency_enabled: true,
      efficiency_interval: 60,
      efficiency_intervals: new Int32Array([30, 60]),
      chat_enabled: false,
      chat_channel: 2,
      chat_channels: ['世界', '区域', '附近'],
      chat_interval: 30,
      chat_lines: '收购材料',
    });

    // Act
    const copy = toPages(pages as never);

    // Assert
    expect(copy.filters).toEqual([{ activity: 4, title: '打怪过滤', caption: '只打这些怪', enabled: true, lines: '野狼\n山贼' }]);
    expect(copy.attackGrades).toEqual([{ key: '0', label: '白怪', on: false, note: '' }]);
    expect(copy.efficiencyIntervals).toEqual([30, 60]);
    expect([filter.freed, pages.freed]).toEqual([true, true]);
  });
});

it('uses the channel and sequence when localized text repeats', () => {
  const view = (sequence: number) => toSnapshot(fakeView({
    screen: Screen.InWorld, play: fakePlay({
      chat: ['[SYS] hello'], chat_kinds: [1], chat_sequence: sequence,
      notices: sequence === 2 ? ['No route to town.'] : [],
    }),
  }));
  expect(toastsFor(view(1), view(2)).map((row) => row.message)).toEqual(['No route to town.', '[SYS] hello']);
});
