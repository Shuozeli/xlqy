// @vitest-environment happy-dom
import { screen } from '@testing-library/react';
import { describe, expect, it } from 'vitest';
import { fakeSheet, renderWorld } from './support/world';

async function openCharacter(user: ReturnType<typeof renderWorld>['user']) {
  await user.click(screen.getAllByRole('button', { name: /人物/ })[0]);
}

describe('PK 模式', () => {
  it('sends the chosen mode through the facade', async () => {
    // Arrange
    const { facade, user } = renderWorld();
    await openCharacter(user);

    // Act
    await user.click(screen.getByRole('button', { name: '切磋' }));

    // Assert
    expect(facade.calls).toContain('pk:1');
  });

  it('shows the current mode and the PK value tier', async () => {
    // Arrange
    const { user } = renderWorld({
      sheet: fakeSheet({ pk_mode: 2, pk_mode_label: '仇杀', pk_value: 12, pk_tier: '红名' }),
    });

    // Act
    await openCharacter(user);

    // Assert
    expect(screen.getByText('当前：仇杀 · PK值 12（红名）')).toBeTruthy();
  });

  it('shows a pending exit countdown that can be cancelled', async () => {
    // Arrange
    const { facade, user } = renderWorld({ sheet: fakeSheet({ logout_countdown: 4 }) });
    await openCharacter(user);
    expect(screen.getByText('4秒后退出游戏……')).toBeTruthy();

    // Act
    await user.click(screen.getByRole('button', { name: '取消退出' }));

    // Assert
    expect(facade.calls).toContain('cancel-logout');
  });
});
