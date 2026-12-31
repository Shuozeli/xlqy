// @vitest-environment happy-dom
import { screen, within } from '@testing-library/react';
import { describe, expect, it } from 'vitest';
import { fakeAssistantConfig, fakePlay, fakeSocial, freeable } from './support/fakes';
import { renderWorld } from './support/world';

function team(fields: Partial<Record<string, unknown>>) {
  return freeable({ in_team: false, is_leader: false, members: [], invitations: [], applications: [], ...fields });
}

describe('invitation pop-up', () => {
  it('accepts a team invitation from the modal', async () => {
    // Arrange
    const social = fakeSocial({ team: team({ invitations: ['社交甲'] }) });
    const { facade, user } = renderWorld({ play: fakePlay({ social }) });
    const modal = screen.getByRole('dialog', { name: '组队邀请' });

    // Act
    await user.click(within(modal).getByRole('button', { name: '同意' }));

    // Assert
    expect(within(modal).getByText('社交甲 邀请你加入队伍')).toBeTruthy();
    expect(facade.calls).toContain('team_decision:社交甲:true');
  });
});

describe('two requests at the same time', () => {
  it('shows one after the other and answers the one that is shown', async () => {
    // Arrange
    const social = fakeSocial({ team: team({ in_team: true, is_leader: true, applications: ['社交甲', '社交乙'] }) });
    const { facade, user } = renderWorld({ play: fakePlay({ social }) });
    await user.click(within(screen.getByRole('dialog', { name: '入队申请' })).getByRole('button', { name: '稍后' }));

    // Act
    const modal = screen.getByRole('dialog', { name: '入队申请' });
    const message = within(modal).getByText('社交乙 申请加入队伍');
    await user.click(within(modal).getByRole('button', { name: '同意' }));

    // Assert
    expect(message).toBeTruthy();
    expect(facade.calls).toContain('team_application_decision:社交乙:true');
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

describe('an offline member', () => {
  it('is grey, says 离线 and can be removed by the leader', async () => {
    // Arrange
    const away = freeable({ name: '社交丙', level: 12, presence: '离线', note: '' });
    const here = freeable({ name: '社交乙', level: 12, presence: '客户端在线', note: '' });
    const social = fakeSocial({ team: team({ in_team: true, is_leader: true, members: [away, here] }) });
    const { facade, user } = renderWorld({ play: fakePlay({ social }) });
    await user.click(screen.getAllByRole('button', { name: /社交/ })[0]);
    await user.click(screen.getByText('队伍'));

    // Act
    const [awayLine, hereLine] = ['社交丙 12级：离线', '社交乙 12级：客户端在线'].map((text) => screen.getByText(text));
    await user.click(screen.getAllByRole('button', { name: '请离' })[0]);
    await user.click(within(screen.getByRole('dialog', { name: '请离' })).getByRole('button', { name: '请离' }));

    // Assert
    expect(awayLine.style.color).toContain('dimmed');
    expect(hereLine.style.color).toBe('');
    expect(facade.calls).toContain('team_kick:0');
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
