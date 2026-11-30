// @vitest-environment happy-dom
import { screen, within } from '@testing-library/react';
import { describe, expect, it } from 'vitest';
import { renderWorld } from './support/world';

describe('header 活动 shortcuts', () => {
  it('shows the six 活动大使 shortcuts in the header', () => {
    // Arrange
    renderWorld();

    // Act
    const bar = screen.getByRole('navigation', { name: '活动快捷' });

    // Assert
    const labels = within(bar)
      .getAllByRole('button')
      .map((button) => button.textContent);
    expect(labels).toEqual(['活动', '每日', '福利', '周常', '副本', '日历']);
  });

  it('opens the 活动大使 main menu from 活动', async () => {
    // Arrange
    const { facade, user } = renderWorld();

    // Act
    await user.click(screen.getByRole('button', { name: '活动大使' }));

    // Assert
    expect(facade.calls).toContain('welfare_ambassador:main');
  });

  it('opens the welfare page from 福利 without leaving the current tab', async () => {
    // Arrange
    const { facade, user } = renderWorld();

    // Act
    await user.click(screen.getByRole('button', { name: '活动大使·活跃宝箱与签到' }));

    // Assert
    expect(facade.calls).toContain('welfare_ambassador:welfare');
    expect(facade.calls).not.toContain('welfare_open');
  });

  it('sends the server page id of every shortcut', async () => {
    // Arrange
    const { facade, user } = renderWorld();
    const bar = screen.getByRole('navigation', { name: '活动快捷' });

    // Act
    for (const button of within(bar).getAllByRole('button')) await user.click(button);

    // Assert
    expect(facade.calls.filter((call) => call.startsWith('welfare_ambassador:'))).toEqual([
      'welfare_ambassador:main',
      'welfare_ambassador:daily',
      'welfare_ambassador:welfare',
      'welfare_ambassador:weekly',
      'welfare_ambassador:tower',
      'welfare_ambassador:calendar',
    ]);
  });
});
