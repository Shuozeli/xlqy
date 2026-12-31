// @vitest-environment happy-dom
import { screen, within } from '@testing-library/react';
import { describe, expect, it } from 'vitest';
import type { PlayView } from '../src/generated/facade/xlqy_web_facade.js';
import { afkDuration } from '../src/app/afk_model';
import { toPlay } from '../src/app/play_model';
import { fakeAfk, fakePlay } from './support/fakes';
import { renderWorld } from './support/world';

async function openAfk(user: ReturnType<typeof renderWorld>['user']) {
  await user.click(screen.getAllByRole('button', { name: /助手/ })[0]);
  await user.click(screen.getByRole('tab', { name: '挂机' }));
}

function withAfk(fields: Partial<Record<string, unknown>>) {
  return { play: fakePlay({ afk: fakeAfk(fields) }) };
}

describe('助手 挂机 page', () => {
  it('asks the facade for the status when opened', async () => {
    // Arrange
    const { facade, user } = renderWorld();

    // Act
    await openAfk(user);

    // Assert
    expect(facade.calls).toContain('afk_open');
  });

  it('has no 任务挂机 controls any more', async () => {
    // Arrange
    const { user } = renderWorld();

    // Act
    await openAfk(user);

    // Assert
    expect(screen.queryByRole('button', { name: '开始任务挂机' })).toBeNull();
    expect(screen.queryByRole('checkbox', { name: '循环任务' })).toBeNull();
    expect(screen.queryByRole('table', { name: '任务挂机状态' })).toBeNull();
  });

  it('lists today\'s 每日任务 with progress, state and reward', async () => {
    // Arrange
    const { user } = renderWorld();

    // Act
    await openAfk(user);

    // Assert
    const rows = within(screen.getByRole('list', { name: '每日任务' })).getAllByRole('listitem');
    expect(rows).toHaveLength(2);
    expect(within(rows[0]).getByText('杭州城郊击败野猪×20')).toBeTruthy();
    expect(within(rows[0]).getByText('进行中')).toBeTruthy();
    expect(within(rows[0]).getByText('7/20 · 奖励：钱×2000')).toBeTruthy();
    expect(within(rows[1]).getByText('天台山采集人参×5')).toBeTruthy();
    expect(within(rows[1]).getByText('已完成')).toBeTruthy();
  });

  it('shows a refusal message from the server', async () => {
    // Arrange
    const { user } = renderWorld(withAfk({ result: 2, message: '任务挂机已移除，请使用仙侣助手挂机' }));

    // Act
    await openAfk(user);

    // Assert
    expect(screen.getByRole('status').textContent).toBe('任务挂机已移除，请使用仙侣助手挂机');
  });
});

describe('toAfk', () => {
  it('copies the afk view through toPlay and frees it', () => {
    // Arrange
    const afk = fakeAfk({ has_report: false }) as { freed: boolean };
    const view = fakePlay({ afk });

    // Act
    const play = toPlay(view as unknown as PlayView);

    // Assert
    expect(play.afk.commissions.map((row) => row.stateLabel)).toEqual(['进行中', '已完成']);
    expect(play.afk.report).toBeNull();
    expect(afk.freed).toBe(true);
  });

  it('formats durations in hours and minutes', () => {
    // Arrange
    const seconds = [0, 59 * 60, 3600, 3725];

    // Act
    const labels = seconds.map(afkDuration);

    // Assert
    expect(labels).toEqual(['0分', '59分', '1小时', '1小时2分']);
  });
});
