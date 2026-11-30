// @vitest-environment happy-dom
import { screen, within } from '@testing-library/react';
import { describe, expect, it } from 'vitest';
import type { PlayView } from '../src/generated/facade/xlqy_web_facade.js';
import { toPlay } from '../src/app/play_model';
import { logTime } from '../src/ui/log/log_time';
import { fakeLog, fakeLogEntry, fakePlay } from './support/fakes';
import { renderWorld } from './support/world';

async function openLog(user: ReturnType<typeof renderWorld>['user']) {
  await user.click(screen.getAllByRole('button', { name: /日志/ })[0]);
}

function withLog(fields: Partial<Record<string, unknown>>) {
  return { play: fakePlay({ log: fakeLog(fields) }) };
}

describe('日志 tab', () => {
  it('asks the facade for the newest page when opened', async () => {
    // Arrange
    const { facade, user } = renderWorld();

    // Act
    await openLog(user);

    // Assert
    expect(facade.calls).toContain('log_open');
  });

  it('lists entries newest first with time, category and item icon', async () => {
    // Arrange
    const entries = [
      fakeLogEntry({ seq: 2, text: '拾取了金创药×2', category: '掉落', icon_id: '00112233445566aa' }),
      fakeLogEntry({ seq: 1 }),
    ];
    const { user } = renderWorld(withLog({ entries }));

    // Act
    await openLog(user);

    // Assert
    const rows = within(screen.getByRole('list', { name: '日志' })).getAllByRole('listitem');
    expect(rows.map((row) => row.textContent)).toEqual([
      `拾取了金创药×2${logTime(1_790_000_000)} · 掉落`,
      `击败了野猪，经验+20${logTime(1_790_000_000)} · 战斗`,
    ]);
    expect(within(rows[0]).getByRole('img').getAttribute('src')).toBe('/icons/i/00112233445566aa.png');
  });

  it('filters by category through the chips', async () => {
    // Arrange
    const { facade, user } = renderWorld();
    await openLog(user);

    // Act
    await user.click(within(screen.getByRole('group', { name: '日志分类' })).getByRole('button', { name: '强化' }));

    // Assert
    expect(facade.calls).toContain('log_filter:4');
  });

  it('loads older entries with 加载更多 and says when none are left', async () => {
    // Arrange
    const { facade, user, publish } = renderWorld(withLog({ entries: [fakeLogEntry()], has_more: true }));
    await openLog(user);

    // Act
    await user.click(screen.getByRole('button', { name: '加载更多' }));
    publish(withLog({ entries: [fakeLogEntry()], has_more: false }));

    // Assert
    expect(facade.calls).toContain('log_more');
    expect(screen.queryByRole('button', { name: '加载更多' })).toBeNull();
    expect(screen.getByText('没有更早的日志了（只保留最近1000条）')).toBeTruthy();
  });

  it('shows an empty state once the first page is empty', async () => {
    // Arrange
    const { user } = renderWorld(withLog({ entries: [], has_more: false }));

    // Act
    await openLog(user);

    // Assert
    expect(screen.getByText('还没有日志')).toBeTruthy();
  });
});

describe('toPlay 日志', () => {
  it('copies the log view and frees every row', () => {
    // Arrange
    const row = fakeLogEntry({ seq: 7, at_secs: 12, icon_id: 'aa' }) as { freed: boolean };
    const log = fakeLog({ filter: 3, entries: [row], has_more: false, loading: true }) as { freed: boolean };
    const view = fakePlay({ log });

    // Act
    const play = toPlay(view as unknown as PlayView);

    // Assert
    expect(play.log).toEqual({
      filter: 3,
      filters: ['全部', '战斗', '掉落', '物品', '强化', '交易', '任务', '升级', '死亡', '金钱', '系统'],
      entries: [{ seq: 7, at: 12, category: '战斗', text: '击败了野猪，经验+20', iconId: 'aa' }],
      hasMore: false,
      loading: true,
    });
    expect([row.freed, log.freed]).toEqual([true, true]);
  });
});
