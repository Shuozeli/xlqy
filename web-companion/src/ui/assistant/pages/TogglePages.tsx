// 挂机内容 (activities) and 基本设置 (switches, 自动打坐/自动逃跑 masters).
import { Stack, Switch } from '@mantine/core';
import type { AssistantConfig } from '../../../app/social_model';
import { useDriver } from '../../store/driver_context';
import { GradeControls } from './FilterPage';
import { t } from '../../../app/i18n';

export function ActivitiesPage({ config }: { readonly config: AssistantConfig }) {
  const actions = useDriver().assistantConfig;
  return (
    <Stack gap="sm">
      <GradeControls config={config} compact />
      {config.activities.map((row) => (
        <Switch
          key={row.key}
          label={row.label}
          description={row.note}
          checked={row.on}
          disabled={!config.editable}
          onChange={(event) => actions.activity(Number(row.key), event.currentTarget.checked)}
        />
      ))}
    </Stack>
  );
}

export function BasicsPage({ config }: { readonly config: AssistantConfig }) {
  const actions = useDriver().assistantConfig;
  return (
    <Stack gap="sm">
      {config.basics.map((row) => (
        <Switch
          key={row.key}
          label={row.label}
          checked={row.on}
          disabled={!config.editable}
          onChange={(event) => actions.basic(row.key, event.currentTarget.checked)}
        />
      ))}
      <Switch
        label={t("自动打坐")}
        checked={config.meditationEnabled}
        disabled={!config.editable}
        onChange={(event) => actions.meditation(event.currentTarget.checked)}
      />
      <Switch
        label={t("自动逃跑")}
        checked={config.escapeEnabled}
        disabled={!config.editable}
        onChange={(event) => actions.escape(event.currentTarget.checked)}
      />
    </Stack>
  );
}
