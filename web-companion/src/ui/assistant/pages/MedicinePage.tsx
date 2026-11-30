// 自动吃药: master switch and one row per resource (below %, interval, 药品).
import { Card, Checkbox, Group, Stack, Switch } from '@mantine/core';
import type { AssistantConfig } from '../../../app/social_model';
import { useDriver } from '../../store/driver_context';
import { CommitText, IntField } from '../fields';
import { t, tf } from '../../../app/i18n';

export function MedicinePage({ config }: { readonly config: AssistantConfig }) {
  const actions = useDriver().assistantConfig;
  const off = !config.editable;
  return (
    <Stack gap="sm">
      <Switch
        label={t("自动吃药")}
        checked={config.medicineEnabled}
        disabled={off}
        onChange={(event) => actions.medicineMaster(event.currentTarget.checked)}
      />
      {config.medicine.map((row, index) => {
        const set = (patch: Partial<{ enabled: boolean; threshold: number; interval: number; item: string }>) =>
          actions.medicine(
            index,
            patch.enabled ?? row.enabled,
            patch.threshold ?? row.threshold,
            patch.interval ?? row.interval,
            patch.item ?? row.item,
          );
        return (
          <Card key={row.label} withBorder radius="md" padding="sm">
            <Checkbox
              label={tf('${row.label}低于时吃药', [row.label])}
              checked={row.enabled}
              disabled={off}
              onChange={(event) => set({ enabled: event.currentTarget.checked })}
            />
            <Group gap="xs" mt="xs" align="flex-end">
              <IntField label={t("低于")} suffix="%" min={0} max={100} value={row.threshold} disabled={off} onCommit={(threshold) => set({ threshold })} />
              <IntField label={t("间隔")} suffix={t("秒")} min={0} value={row.interval} disabled={off} onCommit={(interval) => set({ interval })} />
            </Group>
            <CommitText label={t("药品")} value={row.item} disabled={off} onCommit={(item) => set({ item })} />
          </Card>
        );
      })}
    </Stack>
  );
}
