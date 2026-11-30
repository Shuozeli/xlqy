// Always-visible status bar: who, level, 生命/内力, 金钱, map, 网页端在线,
// 挂机 state and the connection.
import { Badge, Group, Progress, Text } from '@mantine/core';
import { IconCoin, IconMapPin, IconWifi, IconWifiOff } from '@tabler/icons-react';
import { percent, statusLine, type Gauge } from '../../app/status_line';
import type { Play } from '../../app/play_model';
import type { Sheet } from '../../app/view_model';
import { useLink } from '../store/driver_context';
import { t, tf } from '../../app/i18n';

function GaugeBar({ label, value, color }: { readonly label: string; readonly value: Gauge | null; readonly color: string }) {
  const text = value ? `${value.current}/${value.max}` : '—';
  return (
    <div>
      <Group justify="space-between" gap={4} wrap="nowrap">
        <Text size="xs" c="dimmed">
          {label}
        </Text>
        <Text size="xs" fw={500} data-gauge={label}>
          {text}
        </Text>
      </Group>
      <Progress value={percent(value)} color={color} size="sm" aria-label={`${label} ${text}`} />
    </div>
  );
}

function LinkIndicator() {
  const link = useLink();
  if (!link.connected) {
    return (
      <Badge color="red" variant="light" leftSection={<IconWifiOff size={12} />} data-link="offline">
        {t('未连接')}
      </Badge>
    );
  }
  const slow = link.latencyMs !== null && link.latencyMs > 400;
  return (
    <Badge color={slow ? 'yellow' : 'teal'} variant="light" tt="none" leftSection={<IconWifi size={12} />} data-link="online">
      {link.latencyMs === null ? t('已连接') : `${link.latencyMs}ms`}
    </Badge>
  );
}

export function StatusBar({ sheet, play }: { readonly sheet: Sheet; readonly play: Play | null }) {
  const line = statusLine(sheet.attributes);
  const assistant = play?.assistant;
  return (
    <div aria-label={t("状态栏")} role="region">
      <Group justify="space-between" gap="xs" wrap="nowrap">
        <Group gap={6} wrap="nowrap" miw={0}>
          <Text fw={700} truncate>
            {sheet.name}
          </Text>
          <Badge variant="outline" size="sm">
            {tf('${sheet.level}级', [sheet.level])}
          </Badge>
          <Badge color="green" variant="dot" size="sm" data-presence>
            {sheet.presence}
          </Badge>
        </Group>
        <LinkIndicator />
      </Group>
      <div className="xl-gauges">
        <GaugeBar label={t("生命")} value={line.life} color="red" />
        <GaugeBar label={t("内力")} value={line.mana} color="blue" />
      </div>
      <Group gap="sm" mt={4} wrap="nowrap" justify="space-between">
        <Group gap={4} wrap="nowrap" miw={0}>
          <IconMapPin size={14} aria-hidden />
          <Text size="xs" truncate data-map>
            {play?.navigation.map || sheet.map}
          </Text>
        </Group>
        <Group gap={4} wrap="nowrap">
          <IconCoin size={14} aria-hidden />
          <Text size="xs" data-gold>
            {line.gold}
          </Text>
        </Group>
        <Badge size="sm" variant={assistant?.running ? 'filled' : 'light'} color={assistant?.running ? 'teal' : 'gray'}>
          {assistant?.running ? t('挂机中') : t('未挂机')}
        </Badge>
      </Group>
    </div>
  );
}
