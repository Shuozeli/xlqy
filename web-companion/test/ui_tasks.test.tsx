// @vitest-environment happy-dom
import { screen, within } from '@testing-library/react';
import { describe, expect, it } from 'vitest';
import type { PlayView } from '../src/generated/facade/xlqy_web_facade.js';
import { toPlay } from '../src/app/play_model';
import { fakePlay, fakeTasks } from './support/fakes';
import { renderWorld } from './support/world';

async function openTasks(user: ReturnType<typeof renderWorld>['user']) {
  await user.click(screen.getAllByRole('button', { name: /任务/ })[0]);
}

describe('任务 tab', () => {
  it('copies the flat task view into rows', () => {
    // Arrange
    const view = fakePlay({ tasks: fakeTasks() }) as PlayView;

    // Act
    const tasks = toPlay(view).tasks;

    // Assert
    expect(tasks.done).toBe(1);
    expect(tasks.list.map((task) => [task.title, task.finished])).toEqual([
      ['寻人', false],
      ['除妖', true],
    ]);
    expect(tasks.list[0]?.objectives).toEqual(['击败 野狼 3/10']);
    expect(tasks.list[1]?.objectives).toEqual([]);
    expect(tasks.query).toEqual([{ npc: '陈老汉', task: '除妖', level: 5, taken: true }]);
  });

  it('shows the current step, NPCs, objectives and rewards of each task', async () => {
    // Arrange
    const { user } = renderWorld();

    // Act
    await openTasks(user);

    // Assert
    const log = screen.getByLabelText('任务', { selector: 'div' });
    expect(within(log).getByText('完成任务：1/2')).toBeTruthy();
    expect(within(log).getByText('去杭州找韩闯')).toBeTruthy();
    expect(within(log).getByText('相关人物：陈老汉')).toBeTruthy();
    expect(within(log).getByText('击败 野狼 3/10')).toBeTruthy();
    expect(within(log).getByText('奖励：经验：100')).toBeTruthy();
  });

  it('lists who offers which task in 任务查询', async () => {
    // Arrange
    const { user } = renderWorld();
    await openTasks(user);

    // Act
    await user.click(screen.getByText('任务查询'));

    // Assert
    const table = screen.getByRole('table', { name: '任务查询' });
    const row = within(table).getAllByRole('row')[1];
    expect(row?.textContent).toBe('陈老汉除妖 （已接）5');
  });
});
