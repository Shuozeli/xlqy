// 助手 tab: 仙侣助手 status, 开始/停止挂机, statistics, and the 挂机设置 pages
// with a save bar (保存 / 放弃更改, confirmed). The draft and its checks live in Rust.
// A second section, 挂机, holds the server-run 每日任务 and 离线挂机.
import { Alert, Badge, Button, Card, Group, Paper, Stack, Table, Text, Title } from '@mantine/core';
import { IconPlayerPlay, IconPlayerStop } from '@tabler/icons-react';
import { useState } from 'react';
import type { Afk } from '../../app/afk_model';
import type { Assistant } from '../../app/play_model';
import type { AssistantConfig } from '../../app/social_model';
import { useDialogs } from '../feedback/dialogs';
import { useDriver } from '../store/driver_context';
import { AfkPage } from './AfkPage';
import { ChatPage } from './pages/ChatPage';
import { FilterPage } from './pages/FilterPage';
import { MedicinePage } from './pages/MedicinePage';
import { ProtectionPage } from './pages/ProtectionPage';
import { SkillsPage } from './pages/SkillsPage';
import { ActivitiesPage, BasicsPage } from './pages/TogglePages';
import { t, tf } from '../../app/i18n';

const PAGES = [
  { id: 'activities', label: '挂机内容', Page: ActivitiesPage },
  { id: 'basics', label: '基本', Page: BasicsPage },
  { id: 'medicine', label: '吃药', Page: MedicinePage },
  { id: 'skills', label: '技能', Page: SkillsPage },
  { id: 'filters', label: '目标过滤', Page: FilterPage },
  { id: 'protection', label: '打坐·逃跑·效率', Page: ProtectionPage },
  { id: 'chat', label: '自动聊天', Page: ChatPage },
] as const;

type PageId = (typeof PAGES)[number]['id'];

function SaveBar({ config }: { readonly config: AssistantConfig }) {
  const actions = useDriver().assistantConfig;
  const dialogs = useDialogs();
  return (
    <Paper withBorder p="xs" radius="md" className="xl-sticky-bottom">
      <Group justify="space-between" gap="xs">
        <Text size="sm" c={config.dirty ? undefined : 'dimmed'}>
          {config.saving ? t('正在保存…') : config.dirty ? (config.problem || t('有未保存的更改')) : t('设置已同步')}
        </Text>
        <Group gap="xs">
          <Button
            size="xs"
            variant="default"
            disabled={config.saving}
            onClick={async () => {
              if (config.dirty) {
                const ok = await dialogs.confirm({
                  title: t('放弃更改'),
                  message: t('放弃未保存的挂机设置，重新载入服务器上的设置？'),
                  confirmLabel: t('放弃更改'),
                  danger: true,
                });
                if (!ok) return;
              }
              actions.revert();
            }}
          >
            {config.dirty ? t('放弃更改') : t('重新载入')}
          </Button>
          <Button size="xs" disabled={!config.canSave} onClick={() => actions.save()}>
            {t('保存设置')}
          </Button>
        </Group>
      </Group>
    </Paper>
  );
}

function Settings({ config }: { readonly config: AssistantConfig }) {
  const [page, setPage] = useState<PageId>('activities');
  if (!config.synchronized) {
    return (
      <Text size="sm" c="dimmed">
        {config.feedback || t('正在同步挂机设置…')}
      </Text>
    );
  }
  const current = PAGES.find((entry) => entry.id === page) ?? PAGES[0];
  return (
    <Stack gap="sm">
      <Group gap="xs" wrap="nowrap" className="xl-scroll-x" role="tablist" aria-label={t("挂机设置")}>
        {PAGES.map((entry) => (
          <Button
            key={entry.id}
            size="compact-sm"
            role="tab"
            aria-selected={entry.id === page}
            variant={entry.id === page ? 'filled' : 'light'}
            onClick={() => setPage(entry.id)}
          >
            {t(entry.label)}
          </Button>
        ))}
      </Group>
      {!config.editable && (
        <Alert variant="light" color="yellow">
          {t('挂机运行中或正在保存时不能修改设置。')}
        </Alert>
      )}
      <current.Page config={config} />
      <SaveBar config={config} />
    </Stack>
  );
}

const SECTIONS = [
  { id: 'assistant', label: '仙侣助手' },
  { id: 'afk', label: '挂机' },
] as const;

type SectionId = (typeof SECTIONS)[number]['id'];

export function AssistantPanel({ assistant, afk }: { readonly assistant: Assistant; readonly afk: Afk }) {
  const [section, setSection] = useState<SectionId>('assistant');
  return (
    <Stack>
      <Group gap="xs" role="tablist" aria-label={t("助手页面")}>
        {SECTIONS.map((entry) => (
          <Button
            key={entry.id}
            size="compact-sm"
            role="tab"
            aria-selected={entry.id === section}
            variant={entry.id === section ? 'filled' : 'light'}
            onClick={() => setSection(entry.id)}
          >
            {t(entry.label)}
          </Button>
        ))}
      </Group>
      {section === 'afk' ? <AfkPage afk={afk} /> : <AssistantSection assistant={assistant} />}
    </Stack>
  );
}

function AssistantSection({ assistant }: { readonly assistant: Assistant }) {
  const driver = useDriver();
  return (
    <Stack>
      <Card withBorder radius="md" padding="sm">
        <Group justify="space-between" wrap="nowrap">
          <div className="xl-row-main">
            <Title order={4}>{t('仙侣助手')}</Title>
            <Text size="sm" role="status">
              {tf('状态：${assistant.status}', [assistant.status])}
            </Text>
          </div>
          {assistant.running ? (
            <Button color="red" leftSection={<IconPlayerStop size={16} />} disabled={!assistant.synchronized} onClick={() => driver.assistantStop()}>
              {t('停止挂机')}
            </Button>
          ) : (
            <Button leftSection={<IconPlayerPlay size={16} />} disabled={!assistant.synchronized || assistant.config.dirty || assistant.config.saving} onClick={() => driver.assistantStart()}>
              {t('开始挂机')}
            </Button>
          )}
        </Group>
        {assistant.statistics.length > 0 && (
          <Table withRowBorders={false} verticalSpacing={2} mt="xs" aria-label={t("挂机统计")}>
            <Table.Tbody>
              {assistant.statistics.map((row) => (
                <Table.Tr key={row.label}>
                  <Table.Th fw={400} c="dimmed">
                    {row.label}
                  </Table.Th>
                  <Table.Td>{row.value}</Table.Td>
                </Table.Tr>
              ))}
            </Table.Tbody>
          </Table>
        )}
      </Card>
      <Group gap="xs">
        <Title order={5}>{t('挂机设置')}</Title>
        {assistant.config.dirty && (
          <Badge color="orange" variant="light">
            {t('未保存')}
          </Badge>
        )}
      </Group>
      <Settings config={assistant.config} />
    </Stack>
  );
}
