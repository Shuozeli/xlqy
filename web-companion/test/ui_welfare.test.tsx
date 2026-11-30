// @vitest-environment happy-dom
import { screen, within } from '@testing-library/react';
import { describe, expect, it } from 'vitest';
import type { PlayView } from '../src/generated/facade/xlqy_web_facade.js';
import { toPlay } from '../src/app/play_model';
import { fakePlay, fakeWelfare } from './support/fakes';
import { renderWorld } from './support/world';

async function openWelfare(user: ReturnType<typeof renderWorld>['user']) {
  await user.click(screen.getAllByRole('button', { name: /福利/ })[0]);
}

function withWelfare(fields: Partial<Record<string, unknown>>) {
  return { play: fakePlay({ welfare: fakeWelfare(fields) }) };
}

describe('福利 tab', () => {
  it('asks the facade for the status when opened', async () => {
    // Arrange
    const { facade, user } = renderWorld();

    // Act
    await openWelfare(user);

    // Assert
    expect(facade.calls).toContain('welfare_open');
  });

  it('shows the points and claims a claimable chest', async () => {
    // Arrange
    const { facade, user } = renderWorld();
    await openWelfare(user);

    // Act
    await user.click(screen.getByRole('button', { name: '领取40点宝箱' }));

    // Assert
    expect(screen.getByLabelText('活跃度').textContent).toBe('45/100');
    expect(facade.calls).toContain('welfare_claim:1');
    const chests = within(screen.getByRole('list', { name: '活跃宝箱' })).getAllByRole('listitem');
    expect(chests).toHaveLength(5);
    expect(within(chests[0]).getByText('已领取')).toBeTruthy();
    expect((screen.getByRole('button', { name: '领取60点宝箱' }) as HTMLButtonElement).disabled).toBe(true);
  });

  it('signs in from the calendar once', async () => {
    // Arrange
    const { facade, user, publish } = renderWorld();
    await openWelfare(user);

    // Act
    await user.click(screen.getByRole('button', { name: '今日签到' }));
    publish(withWelfare({ signed_today: true }));

    // Assert
    expect(facade.calls).toContain('welfare_sign_in');
    expect((screen.getByRole('button', { name: '今日已签到' }) as HTMLButtonElement).disabled).toBe(true);
    expect(within(screen.getByRole('grid', { name: '签到日历' })).getAllByRole('gridcell')).toHaveLength(30);
  });

  it('shows the weekly 元宝 progress', async () => {
    // Arrange
    const { user } = renderWorld(withWelfare({ week_item_gold: 120 }));

    // Act
    await openWelfare(user);

    // Assert
    expect(screen.getByText('120/500')).toBeTruthy();
  });

  it('claims a claimable 周活跃 chest', async () => {
    // Arrange
    const { facade, user } = renderWorld();
    await openWelfare(user);

    // Act
    await user.click(screen.getByRole('button', { name: '领取500点周活跃宝箱' }));

    // Assert
    expect(facade.calls).toContain('welfare_weekly:1');
    expect(screen.getByLabelText('本周活跃').textContent).toBe('本周活跃 520');
    const chests = within(screen.getByRole('list', { name: '周活跃宝箱' })).getAllByRole('listitem');
    expect(within(chests[0]).getByText('已领')).toBeTruthy();
    expect(within(chests[2]).getByText('未达到')).toBeTruthy();
  });

  it('claims one 赛季 level and shows the season dates', async () => {
    // Arrange
    const { facade, user } = renderWorld();
    await openWelfare(user);

    // Act
    await user.click(screen.getByRole('button', { name: '领取赛季10级奖励' }));

    // Assert
    expect(facade.calls).toContain('welfare_season:10');
    expect(screen.getByText(/11月16日–12月13日/)).toBeTruthy();
    expect(screen.getByLabelText('赛季等级').textContent).toBe('10/50');
    expect(screen.getByText('距下一级 50/100')).toBeTruthy();
  });

  it('claims every 赛季 level with 全部领取', async () => {
    // Arrange
    const { facade, user } = renderWorld();
    await openWelfare(user);

    // Act
    await user.click(screen.getByRole('button', { name: '全部领取' }));

    // Assert
    expect(facade.calls).toContain('welfare_season:0');
  });

  it('says there is no season between seasons', async () => {
    // Arrange
    const { user } = renderWorld(withWelfare({ season_active: false }));

    // Act
    await openWelfare(user);

    // Assert
    expect(screen.getByText('当前没有进行中的赛季')).toBeTruthy();
    expect(screen.queryByRole('button', { name: '全部领取' })).toBeNull();
  });

  it('claims an achieved 成就 by id', async () => {
    // Arrange
    const { facade, user } = renderWorld();
    await openWelfare(user);

    // Act
    await user.click(screen.getByRole('button', { name: '领取成就初窥门径' }));

    // Assert
    expect(facade.calls).toContain('welfare_achievement:level_30');
    const combat = within(screen.getByRole('list', { name: '成就·战斗' })).getAllByRole('listitem');
    expect(within(combat[0]).getByText('进行中')).toBeTruthy();
    expect(within(combat[0]).getByText('42/100')).toBeTruthy();
  });
});

describe('toPlay 福利', () => {
  it('copies the welfare view and frees it', () => {
    // Arrange
    const welfare = fakeWelfare() as { freed: boolean };
    const view = fakePlay({ welfare });

    // Act
    const play = toPlay(view as unknown as PlayView);

    // Assert
    expect(play.welfare.points).toBe(45);
    expect(play.welfare.chests.map((chest) => chest.claimable)).toEqual([false, true, false, false, false]);
    expect(play.welfare.days).toHaveLength(30);
    expect(welfare.freed).toBe(true);
  });

  it('builds the 赛季 progress and the achievement rows', () => {
    // Arrange
    const view = fakePlay({ welfare: fakeWelfare() });

    // Act
    const play = toPlay(view as unknown as PlayView);

    // Assert
    expect(play.welfare.season.dateRange).toBe('11月16日–12月13日');
    expect([play.welfare.season.nextProgress, play.welfare.season.nextNeeded]).toEqual([50, 100]);
    expect(play.welfare.season.levels.map((level) => level.major)).toEqual([false, true, false]);
    expect(play.welfare.season.anyClaimable).toBe(true);
    expect(play.welfare.achievements.map((a) => [a.id, a.claimable])).toEqual([
      ['level_30', true],
      ['kill_100', false],
    ]);
  });
});
