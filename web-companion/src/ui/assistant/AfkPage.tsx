// 挂机 page of the 助手 tab: today's 每日任务. The server runs everything; the 活动大使 NPC in 杭州城
// shows the same data. (任务挂机 was removed on 2026-11-23.)
import { Badge, Card, Loader, Stack, Text, Title } from '@mantine/core';
import { useEffect } from 'react';
import { AFK_COMMISSION_ACCEPTED, AFK_COMMISSION_DONE, type Afk } from '../../app/afk_model';
import { useDriver } from '../store/driver_context';
import { t, tf } from '../../app/i18n';

function CommissionCard({ afk }: { readonly afk: Afk }) {
  return (
    <Card withBorder radius="md" padding="sm">
      <Title order={4}>{t('每日任务')}</Title>
      <Text size="xs" c="dimmed">
        {t('在杭州城活动大使处选择和交付。')}
      </Text>
      {afk.commissions.length === 0 ? (
        <Text size="sm" mt="xs">
          {t('今天没有任务')}
        </Text>
      ) : (
        <ul className="xl-welfare-chests" aria-label={t("每日任务")}>
          {afk.commissions.map((row) => (
            <li key={row.title}>
              <div className="xl-row-main">
                <Text fw={600}>{row.title}</Text>
                <Text size="xs" c="dimmed">
                  {tf('${row.progress}/${row.required} · 奖励：${row.reward}', [row.progress, row.required, row.reward])}
                </Text>
              </div>
              <Badge
                variant="light"
                color={row.state === AFK_COMMISSION_DONE ? 'green' : row.state === AFK_COMMISSION_ACCEPTED ? 'blue' : 'gray'}
              >
                {row.stateLabel}
              </Badge>
            </li>
          ))}
        </ul>
      )}
    </Card>
  );
}

export function AfkPage({ afk }: { readonly afk: Afk }) {
  const driver = useDriver();
  useEffect(() => {
    driver.afkOpen();
  }, [driver]);
  if (!afk.loaded) {
    return <Loader size="sm" aria-label={t("正在读取挂机状态")} />;
  }
  return (
    <Stack gap="sm">
      {afk.message !== '' && (
        <Text size="sm" role="status" c={afk.refused ? 'red' : undefined}>
          {afk.message}
        </Text>
      )}
      <CommissionCard afk={afk} />
    </Stack>
  );
}
