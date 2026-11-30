// @vitest-environment happy-dom
import { screen, within } from '@testing-library/react';
import { describe, expect, it } from 'vitest';
import { fakeAssistantConfig, fakePlay, fakeSocial, freeable } from './support/fakes';
import { renderWorld } from './support/world';

function team(fields: Partial<Record<string, unknown>>) {
  return freeable({ in_team: false, is_leader: false, members: [], invitation: '', application: '', ...fields });
}

describe('invitation pop-up', () => {
  it('accepts a team invitation from the modal', async () => {
    // Arrange
    const social = fakeSocial({ team: team({ invitation: '社交甲' }) });
    const { facade, user } = renderWorld({ play: fakePlay({ social }) });
    const modal = screen.getByRole('dialog', { name: '组队邀请' });

    // Act
    await user.click(within(modal).getByRole('button', { name: '同意' }));

    // Assert
    expect(within(modal).getByText('社交甲 邀请你加入队伍')).toBeTruthy();
    expect(facade.calls).toContain('team_decision:true');
  });
});

describe('leave team confirmation', () => {
  it('leaves only after the confirmation', async () => {
    // Arrange
    const member = freeable({ name: '社交乙', level: 12, presence: '网页端在线', note: '' });
    const social = fakeSocial({ team: team({ in_team: true, members: [member] }) });
    const { facade, user } = renderWorld({ play: fakePlay({ social }) });
    await user.click(screen.getAllByRole('button', { name: /社交/ })[0]);
    await user.click(screen.getByText('队伍'));
    expect(screen.getByText('社交乙 12级：网页端在线')).toBeTruthy();
    await user.click(screen.getByRole('button', { name: '离开队伍' }));
    expect(facade.calls).not.toContain('team_leave');

    // Act
    await user.click(within(screen.getByRole('dialog', { name: '离开队伍' })).getByRole('button', { name: '离开队伍' }));

    // Assert
    expect(facade.calls).toContain('team_leave');
  });
});

describe('挂机设置 discard', () => {
  it('asks before 放弃更改 reverts a dirty draft', async () => {
    // Arrange
    const config = fakeAssistantConfig({ synchronized: true, editable: true, dirty: true, problem: '' });
    const assistant = freeable({ synchronized: true, running: false, status: '空闲', statistics: [], config });
    const { facade, user } = renderWorld({ play: fakePlay({ assistant }) });
    await user.click(screen.getAllByRole('button', { name: /助手/ })[0]);
    await user.click(screen.getByRole('button', { name: '放弃更改' }));
    expect(facade.calls).not.toContain('assistant_revert');

    // Act
    await user.click(within(screen.getByRole('dialog', { name: '放弃更改' })).getByRole('button', { name: '放弃更改' }));

    // Assert
    expect(facade.calls).toContain('assistant_revert');
  });
});
