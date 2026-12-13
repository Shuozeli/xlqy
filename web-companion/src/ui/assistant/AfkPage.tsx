// 挂机 page of the 助手 tab: today's 每日任务 and 离线挂机 (rate, allowance,
// last settlement). The server runs everything; the 活动大使 NPC in 杭州城
// shows the same data. (任务挂机 was removed on 2026-11-23.)
import { Badge, Card, Group, Loader, Stack, Switch, Text, Title } from '@mantine/core';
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

function OfflineCard({ afk }: { readonly afk: Afk }) {
  const driver = useDriver();
  const report = afk.report;
  return (
    <Card withBorder radius="md" padding="sm">
      <Group justify="space-between" wrap="nowrap">
        <Title order={4}>{t('离线挂机')}</Title>
        <Switch
          label={t("下线后继续挂机")}
          checked={afk.offlineEnabled}
          disabled={afk.pending}
          onChange={(event) => driver.afkSetOffline(event.currentTarget.checked)}
        />
      </Group>
      <Text size="sm" mt="xs">
        {tf('按在线挂机效率的${afk.percent}%结算（近${afk.sampleDays}天中位数）：', [afk.percent, afk.sampleDays])}
      </Text>
      <ul className="xl-welfare-sources" aria-label={t("挂机效率")}>
        {afk.rateLines.map((line) => (
          <li key={line}>{line}</li>
        ))}
      </ul>
      <Text size="sm" mt="xs">
        {tf('今日免费时间剩余${afk.freeLeft}，可用托管时间${afk.extraAvailable}', [afk.freeLeft, afk.extraAvailable])}
      </Text>
      {report && (
        <div aria-label={t("上次离线结算")}>
          <Text fw={600} size="sm" mt="xs">
            {tf('上次结算（${time}）', [new Date(report.at * 1000).toLocaleString()])}
          </Text>
          <Text size="sm">
            {tf('离线${report.offline}，结算${report.settled}（免费${report.free}，托管${report.extra}）', [report.offline, report.settled, report.free, report.extra])}
          </Text>
          <Text size="sm">
            {tf('元神+${report.numen}，仙币+${report.gold}', [report.numen, report.gold])}
            {report.items.length > 0 ? `，${report.items.join('、')}` : ''}
          </Text>
        </div>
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
      <OfflineCard afk={afk} />
    </Stack>
  );
}
