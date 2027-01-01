// 自动打坐 rows, 遇X怪逃跑 colours and 效率保护.
import { Card, Checkbox, Group, NativeSelect, Stack, Switch, Text } from '@mantine/core';
import type { AssistantConfig } from '../../../app/social_model';
import { useDriver } from '../../store/driver_context';
import { IntField } from '../fields';
import { t, tf } from '../../../app/i18n';

export function ProtectionPage({ config }: { readonly config: AssistantConfig }) {
  const actions = useDriver().assistantConfig;
  const pages = config.pages;
  const off = !config.editable;
  return (
    <Stack gap="sm">
      <Card withBorder radius="md" padding="sm">
        <Text fw={600} mb="xs">
          自动打坐{config.meditationEnabled ? '' : t('（未开启，在「基本」里开启）')}
        </Text>
        <Stack gap="xs">
          {pages.meditation.map((row, index) => (
            <Group key={row.label} gap="xs" align="flex-end">
              <Checkbox
                label={tf('${row.label}低于', [row.label])}
                checked={row.enabled}
                disabled={off}
                onChange={(event) => actions.meditationRow(index, event.currentTarget.checked, row.threshold)}
              />
              <IntField
                label={t("百分比")}
                suffix="%"
                min={0}
                max={100}
                value={row.threshold}
                disabled={off}
                onCommit={(threshold) => actions.meditationRow(index, row.enabled, threshold)}
              />
            </Group>
          ))}
        </Stack>
      </Card>
      <Card withBorder radius="md" padding="sm">
        <Text fw={600} mb="xs">
          {t('自动逃跑')}{config.escapeEnabled ? '' : t('（未开启，在「基本」里开启）')}
        </Text>
        <Group gap="md">
          {pages.escape.map((row) => (
            <Checkbox
              key={row.key}
              label={row.label}
              checked={row.on}
              disabled={off}
              onChange={(event) => actions.escapeColor(Number(row.key), event.currentTarget.checked)}
            />
          ))}
        </Group>
        <Text size="sm" mt="xs">{t('关闭自动逃跑后，仍会跳过这里勾选的颜色。想打该颜色，请取消勾选。')}</Text>
      </Card>
      <Card withBorder radius="md" padding="sm">
        <Switch
          label={t("效率保护")}
          checked={pages.efficiencyEnabled}
          disabled={off}
          onChange={(event) => actions.efficiency(event.currentTarget.checked, pages.efficiencyInterval)}
        />
        <NativeSelect
          mt="xs"
          label={t("检查间隔")}
          value={String(pages.efficiencyInterval)}
          disabled={off || !pages.efficiencyEnabled}
          onChange={(event) => actions.efficiency(pages.efficiencyEnabled, Number(event.currentTarget.value))}
          data={pages.efficiencyIntervals.map((seconds) => ({ value: String(seconds), label: tf('${seconds} 秒', [seconds]) }))}
        />
      </Card>
    </Stack>
  );
}
