// 攻击技能 / 辅助技能 slots: quick key (F1–F10), interval, 启用.
import { useState } from 'react';
import { Button, Card, Group, NativeSelect, Stack, Switch, Text } from '@mantine/core';
import type { AssistantConfig, SkillSlot } from '../../../app/social_model';
import { useDriver, useSnapshot } from '../../store/driver_context';
import { IntField } from '../fields';
import { t, tf } from '../../../app/i18n';

const KEYS = ['F1', 'F2', 'F3', 'F4', 'F5', 'F6', 'F7', 'F8', 'F9', 'F10'];

function Slots({ caption, support, slots, editable }: { readonly caption: string; readonly support: boolean; readonly slots: readonly SkillSlot[]; readonly editable: boolean }) {
  const actions = useDriver().assistantConfig;
  return (
    <Card withBorder radius="md" padding="sm">
      <Text fw={600} mb="xs">
        {caption}
      </Text>
      <Stack gap="xs">
        {slots.map((slot, index) => (
          <Group key={index} gap="xs" align="flex-end" wrap="nowrap">
            <NativeSelect
              label={tf('技能${index + 1}', [index + 1])}
              aria-label={tf(support ? '辅助技能${index + 1} 快捷键' : '攻击技能${index + 1} 快捷键', [index + 1])}
              value={String(slot.quick)}
              disabled={!editable}
              onChange={(event) => actions.skillSlot(support, index, Number(event.currentTarget.value))}
              data={[{ value: '-1', label: t('未设置') }, ...KEYS.map((key, quick) => ({ value: String(quick), label: key }))]}
            />
            <IntField
              label={t("间隔")}
              suffix={t("秒")}
              min={0}
              value={slot.intervalSeconds}
              disabled={!editable}
              onCommit={(seconds) => actions.skillInterval(support, index, seconds)}
            />
            {slot.quick >= 0 && (
              <Switch
                label={t("启用")}
                checked={!slot.disabled}
                disabled={!editable}
                onChange={() => actions.toggleSkillSlot(support, index)}
              />
            )}
          </Group>
        ))}
      </Stack>
    </Card>
  );
}

function QuickBar({ editable }: { readonly editable: boolean }) {
  const driver = useDriver();
  const play = useSnapshot().play;
  const [slot, setSlot] = useState(0);
  const [skill, setSkill] = useState('');
  const [error, setError] = useState(false);
  if (!play) return null;
  const choice = play.learned.find((row) => row.id === skill);
  return (
    <Card withBorder padding="sm">
      <Text fw={600}>{t('快捷栏')}</Text>
      <NativeSelect label={t('快捷键')} value={slot} onChange={(e) => setSlot(Number(e.currentTarget.value))}
        data={KEYS.map((key, i) => ({
          value: String(i), label: key + ' · ' + (play.learned.find((s) => s.id === play.bindings[i])?.name ?? t('未设置')),
        }))} />
      <Group mt="xs" align="flex-end">
        <NativeSelect label={t('已学技能')} value={skill} onChange={(e) => {setSkill(e.currentTarget.value); setError(false);}}
          data={[{value: '', label: t('请选择技能')}, ...play.learned.map((s) => ({value: s.id, label: s.name}))]} />
        <Button disabled={!editable || !choice || !!choice.refusal} onClick={() => setError(!driver.bindSkill(skill, slot))}>
          {t('绑定到')} {KEYS[slot]}
        </Button>
      </Group>
      {(choice?.refusal || error) && <Text role="alert">{choice?.refusal || t('无法绑定该技能')}</Text>}
    </Card>
  );
}

export function SkillsPage({ config }: { readonly config: AssistantConfig }) {
  return (
    <Stack gap="sm">
      <QuickBar editable={config.editable} />
      <Slots caption={t("攻击技能")} support={false} slots={config.attackSlots} editable={config.editable} />
      <Slots caption={t("辅助技能")} support slots={config.supportSlots} editable={config.editable} />
    </Stack>
  );
}
