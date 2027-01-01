// 目标过滤: one name list per activity (one name per line) with its switch;
// old rules that cannot be shown as names are listed with 清除此组旧规则.
import { Button, Card, Group, List, Stack, Switch, Text } from '@mantine/core';
import type { AssistantConfig } from '../../../app/social_model';
import { useDialogs } from '../../feedback/dialogs';
import { useDriver } from '../../store/driver_context';
import { CommitText } from '../fields';
import { t, tf } from '../../../app/i18n';

export function GradeControls({ config, compact = false }: {
  readonly config: AssistantConfig;
  readonly compact?: boolean;
}) {
  const actions = useDriver().assistantConfig;
  const { attackGrades, filters, legacyFilters } = config.pages;
  if (legacyFilters.length || attackGrades.length !== 5) return null;
  const none = attackGrades.every((row) => !row.on);
  const blocked = none && config.activities.some((row) => row.key === '4' && row.on);
  const names = filters.find((group) => group.activity === 4);
  return (
    <>
      {blocked && (
        <Text role="alert" fw={700} c="red">{t('未选品质，无法打怪！请点恢复全选。')}</Text>
      )}
      {(!compact || blocked) && (
        <Button size="xs" disabled={!config.editable} onClick={() => actions.selectAllGrades()}>
          {none ? t('恢复全选') : t('全选')}
        </Button>
      )}
      {compact && names?.enabled && !names.lines.trim() && (
        <Text role="alert" c="red">{t('打怪名单为空，请填写完整怪名或关闭名称过滤。')}</Text>
      )}
    </>
  );
}

export function FilterPage({ config }: { readonly config: AssistantConfig }) {
  const actions = useDriver().assistantConfig;
  const dialogs = useDialogs();
  const { filters, legacyFilters, attackGrades } = config.pages;
  const off = !config.editable;
  return (
    <Stack gap="sm">
      {legacyFilters.map((group) => (
        <Card key={`legacy-${group.activity}`} withBorder radius="md" padding="sm">
          <Text fw={600}>{tf('${group.title}（旧规则）', [group.title])}</Text>
          <List size="sm" my="xs">
            {group.details.map((line, index) => (
              <List.Item key={`${index}-${line}`}>{line}</List.Item>
            ))}
          </List>
          <Button
            size="xs"
            variant="light"
            color="red"
            disabled={off}
            onClick={async () => {
              const ok = await dialogs.confirm({
                title: t('清除此组旧规则'),
                message: tf('清除「${group.title}」的旧规则后改用名字列表。确定？', [group.title]),
                confirmLabel: t('清除'),
                danger: true,
              });
              if (ok) actions.discardLegacyFilter(group.activity);
            }}
          >
            {t('清除此组旧规则')}
          </Button>
        </Card>
      ))}
      {filters.length > 0 && (
        <Card withBorder radius="md" padding="sm">
          <Text fw={600}>{t('只打勾选的品质，开启名称过滤后还须符合名单')}</Text>
          <Group gap="md" mt="xs">
            {attackGrades.map((row) => (
              <Switch
                key={row.key}
                label={row.label}
                checked={row.on}
                disabled={off}
                onChange={(event) => actions.attackGrade(Number(row.key), event.currentTarget.checked)}
              />
            ))}
          </Group>
          <GradeControls config={config} />
        </Card>
      )}
      {filters.map((group) => (
        <Card key={group.activity} withBorder radius="md" padding="sm">
          <Switch
            label={group.title}
            checked={group.enabled}
            disabled={off}
            onChange={(event) => actions.filterEnabled(group.activity, event.currentTarget.checked)}
          />
          <CommitText
            multiline
            label={group.caption}
            emptyWarning={group.enabled ? t('名单为空，请填写全名或关闭名称过滤。') : undefined}
            value={group.lines}
            disabled={off || !group.enabled}
            onCommit={(lines) => actions.filterLines(group.activity, lines)}
          />
        </Card>
      ))}
      {filters.length === 0 && legacyFilters.length === 0 && <Text c="dimmed">{t('没有目标过滤设置')}</Text>}
    </Stack>
  );
}
