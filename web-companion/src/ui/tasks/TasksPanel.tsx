// 任务 tab: the task log (unfinished first; current step, NPCs, objectives
// with progress, rewards) and 任务查询 (who offers which task). Everything
// is the server's task state, already in the session language.
import { Badge, Card, SegmentedControl, Stack, Table, Text } from '@mantine/core';
import { useState } from 'react';
import type { Task, Tasks } from '../../app/play_model';
import { t, tf } from '../../app/i18n';

function TaskCard({ task }: { readonly task: Task }) {
  return (
    <Card withBorder radius="md" padding="sm" data-task-finished={task.finished || undefined}>
      <Text fw={600}>
        {task.title}{' '}
        <Badge size="xs" variant="light" color={task.finished ? 'gray' : 'teal'}>
          {task.status}
        </Badge>
      </Text>
      {task.category !== '' && (
        <Text size="xs" c="dimmed">
          {task.category}
        </Text>
      )}
      {task.step !== '' && <Text size="sm">{task.step}</Text>}
      {task.npcs !== '' && (
        <Text size="xs" c="dimmed">
          {tf('相关人物：${npcs}', [task.npcs])}
        </Text>
      )}
      {task.objectives.map((line) => (
        <Text key={line} size="sm" data-objective>
          {line}
        </Text>
      ))}
      {task.reward !== '' && (
        <Text size="xs" c="dimmed">
          {tf('奖励：${reward}', [task.reward])}
        </Text>
      )}
      {task.description !== '' && (
        <Text size="xs" mt={4}>
          {task.description}
        </Text>
      )}
    </Card>
  );
}

function TaskLog({ tasks }: { readonly tasks: Tasks }) {
  if (tasks.list.length === 0) return <Text c="dimmed">{t('还没有任务')}</Text>;
  return (
    <Stack gap="xs" aria-label={t('任务')}>
      <Text size="sm" c="dimmed">
        {tf('完成任务：${done}/${total}', [tasks.done, tasks.list.length])}
      </Text>
      {tasks.list.map((task) => (
        <TaskCard key={task.title} task={task} />
      ))}
    </Stack>
  );
}

function TaskQuery({ tasks }: { readonly tasks: Tasks }) {
  if (tasks.query.length === 0) return <Text c="dimmed">{t('没有可查询的任务')}</Text>;
  return (
    <Table striped withRowBorders={false} verticalSpacing={4} aria-label={t('任务查询')}>
      <Table.Thead>
        <Table.Tr>
          <Table.Th>{t('人物')}</Table.Th>
          <Table.Th>{t('任务')}</Table.Th>
          <Table.Th>{t('等级')}</Table.Th>
        </Table.Tr>
      </Table.Thead>
      <Table.Tbody>
        {tasks.query.map((row) => (
          <Table.Tr key={`${row.npc}/${row.task}`} data-taken={row.taken || undefined}>
            <Table.Td>{row.npc}</Table.Td>
            <Table.Td>
              {row.task}
              {row.taken && (
                <Text span size="xs" c="dimmed">
                  {' '}
                  {t('（已接）')}
                </Text>
              )}
            </Table.Td>
            <Table.Td>{row.level}</Table.Td>
          </Table.Tr>
        ))}
      </Table.Tbody>
    </Table>
  );
}

export function TasksPanel({ tasks }: { readonly tasks: Tasks }) {
  const [section, setSection] = useState<'log' | 'query'>('log');
  return (
    <Stack>
      <SegmentedControl
        fullWidth
        value={section}
        onChange={(value) => setSection(value === 'query' ? 'query' : 'log')}
        data={[
          { value: 'log', label: t('任务日志') },
          { value: 'query', label: t('任务查询') },
        ]}
      />
      {section === 'log' ? <TaskLog tasks={tasks} /> : <TaskQuery tasks={tasks} />}
    </Stack>
  );
}
