// 人物 tab: profile, 属性 (+ 加点), 装备 (tap to 卸下), 退出.
import { Button, Card, Group, NativeSelect, TextInput, Stack, Table, Text, Title } from '@mantine/core';
import { useState } from 'react';
import type { Sheet, StatRow } from '../../app/view_model';
import { useDialogs } from '../feedback/dialogs';
import { ItemDrawer } from '../items/ItemDrawer';
import { ItemGrid } from '../items/ItemGrid';
import { useItemPicker } from '../items/BagPanel';
import { useDriver } from '../store/driver_context';
import { t, tf } from '../../app/i18n';
import { LanguageSwitch } from '../shell/LanguageSwitch';
import { ErrorReportSwitch } from '../shell/ErrorReportSwitch';

const STATS = ['力量', '敏捷', '体质', '灵力'];

function Allocate({ available }: { readonly available: number }) {
  const driver = useDriver();
  const dialogs = useDialogs();
  const [stat, setStat] = useState(0);
  const [value, setValue] = useState('1');
  const points = Number(value);
  const valid = /^\d+$/.test(value) && points >= 1 && points <= Math.min(available, 255);
  return (
    <form
      onSubmit={async (event) => {
        event.preventDefault();
        if (!valid) return;
        const ok = await dialogs.confirm({
          title: t('加点'),
          message: tf('把 ${points} 点潜能加到「${STATS[stat]}」？加点后不能撤回。', [points, t(STATS[stat] ?? '')]),
          confirmLabel: t('加点'),
        });
        if (ok) driver.inventory.allocate(stat, points);
      }}
    >
      <Group align="flex-end" gap="xs" wrap="nowrap">
        <NativeSelect
          label={tf('加点（剩余 ${available}）', [available])}
          value={String(stat)}
          onChange={(event) => setStat(Number(event.currentTarget.value))}
          data={STATS.map((name, index) => ({ value: String(index), label: t(name) }))}
        />
        <TextInput
          aria-label={t("点数")}
          inputMode="numeric"
          error={value && !valid ? t('点数超出上限') : undefined}
          value={value}
          onChange={(event) => setValue(event.currentTarget.value)}
          w={90}
        />
        <Button type="submit" disabled={!valid}>{t('确定')}</Button>
      </Group>
      {available > 255 && <Text size="xs">{t('每次最多分配255点')}</Text>}
    </form>
  );
}

function Attributes({ rows }: { readonly rows: readonly StatRow[] }) {
  return (
    <Table withRowBorders={false} verticalSpacing={4} aria-label={t("属性")}>
      <Table.Tbody>
        {rows.map((row) => (
          <Table.Tr key={row.label}>
            <Table.Th scope="row" fw={400} c="dimmed">
              {row.label}
            </Table.Th>
            <Table.Td>{row.value}</Table.Td>
          </Table.Tr>
        ))}
      </Table.Tbody>
    </Table>
  );
}

// PK 模式 (HUD PK 菜单 of the desktop): 和平 / 切磋 / 仇杀, with the PK 值 tier.
// The facade applies the source 3-minute and level-30 checks; the server
// decides. 退出 in a PK mode outside town counts down six seconds.
const PK_MODES = ['和平', '切磋', '仇杀'];

function PkMode({ sheet }: { readonly sheet: Sheet }) {
  const driver = useDriver();
  return (
    <Card withBorder radius="md" padding="sm">
      <Text fw={600} mb="xs">
        {t('PK模式')}
      </Text>
      <Group gap="xs" grow role="group" aria-label={t('PK模式')}>
        {PK_MODES.map((label, index) => (
          <Button key={label} variant={sheet.pkMode === index ? 'filled' : 'default'} onClick={() => driver.setPkMode(index)}>
            {t(label)}
          </Button>
        ))}
      </Group>
      <Text size="sm" c="dimmed" mt="xs">
        {tf('当前：${sheet.pkModeLabel} · PK值 ${sheet.pkValue}（${sheet.pkTier}）', [sheet.pkModeLabel, sheet.pkValue, sheet.pkTier])}
      </Text>
    </Card>
  );
}

export function CharacterPanel({ sheet }: { readonly sheet: Sheet }) {
  const driver = useDriver();
  const dialogs = useDialogs();
  const picker = useItemPicker({ bag: sheet.bag, equipment: sheet.equipment, warehouse: sheet.warehouse });
  const available = Number(sheet.attributes.find((row) => row.label === t('潜能点'))?.value ?? '0');
  return (
    <Stack>
      <Card withBorder radius="md" padding="sm">
        <Title order={4}>{sheet.name}</Title>
        <Text size="sm" c="dimmed">
          {tf('${sheet.level}级 ${sheet.profession} · 所在：${sheet.map} · ${sheet.presence}', [sheet.level, sheet.profession, sheet.map, sheet.presence])}
        </Text>
      </Card>
      <Card withBorder radius="md" padding="sm">
        <Text fw={600} mb="xs">
          {t('装备')}
        </Text>
        <ItemGrid rows={sheet.equipment} empty={t("没有装备")} label={t("装备")} onPick={picker.pick('equipment')} />
      </Card>
      <Card withBorder radius="md" padding="sm">
        <Text fw={600} mb="xs">
          {t('属性')}
        </Text>
        <Attributes rows={sheet.attributes} />
        {available > 0 && <Allocate available={available} />}
      </Card>
      <Card withBorder radius="md" padding="sm">
        <Text fw={600} mb="xs">
          {t('语言')}
        </Text>
        <LanguageSwitch />
        {/* Only in builds that report (inline env: dead code otherwise). */}
        {Boolean(import.meta.env.VITE_XLQY_SENTRY_DSN) && (
          <Stack mt="sm">
            <ErrorReportSwitch />
          </Stack>
        )}
      </Card>
      <PkMode sheet={sheet} />
      {sheet.logoutCountdown > 0 && (
        <Group justify="space-between" role="status">
          <Text size="sm">{tf('${sheet.logoutCountdown}秒后退出游戏……', [sheet.logoutCountdown])}</Text>
          <Button variant="light" size="xs" onClick={() => driver.cancelLogout()}>
            {t('取消退出')}
          </Button>
        </Group>
      )}
      <Button
        variant="default"
        color="red"
        onClick={async () => {
          const ok = await dialogs.confirm({ title: t('退出'), message: t('确定退出游戏并返回登录？'), confirmLabel: t('退出'), danger: true });
          if (ok) driver.logout();
        }}
      >
        {t('退出（返回登录）')}
      </Button>
      <ItemDrawer item={picker.item} place={picker.place} play={null} onClose={picker.close} />
    </Stack>
  );
}
