// Item detail drawer: the shared 物品说明 lines and the actions that fit
// where the item is (背包 / 装备 / 仓库) and what is open (商店, 仓库, 交易).
// Consequential actions ask first; the facade and server enforce the rules.
import { Badge, Button, Drawer, Group, List, Stack, Text } from '@mantine/core';
import { BAG_CAPACITY } from '../../app/bag';
import type { Play } from '../../app/play_model';
import type { ItemRow } from '../../app/view_model';
import { useDialogs } from '../feedback/dialogs';
import { toast } from '../feedback/game_toasts';
import { ItemIcon } from '../icon/ItemIcon';
import { useDriver } from '../store/driver_context';
import { qualityLabel } from './ItemGrid';
import { t, tf } from '../../app/i18n';

export type ItemPlace = 'bag' | 'equipment' | 'warehouse';

export interface ItemDrawerProps {
  readonly item: ItemRow | null;
  readonly place: ItemPlace;
  readonly play: Play | null;
  readonly onClose: () => void;
}

export function unchanged(row: ItemRow, current: readonly ItemRow[] | undefined): boolean {
  const item = current?.find((entry) => entry.slot === row.slot);
  if (item && row.guard === item.guard && row.name === item.name && row.quantity === item.quantity
    && row.quality === item.quality && row.detail.length === item.detail.length
    && row.detail.every((line, i) => line === item.detail[i])) return true;
  toast(t('物品已变化，请重新确认'), 'bad');
  return false;
}

function useItemActions(item: ItemRow, place: ItemPlace, play: Play | null, done: () => void) {
  const driver = useDriver();
  const dialogs = useDialogs();
  const label = `${item.name}${item.quantity > 1 ? `×${item.quantity}` : ''}`;
  const after = (act: () => void) => () => {
    if (unchanged(item, driver.snapshot.sheet?.[place])) act();
    done();
  };
  const ask = (title: string, message: string, confirmLabel: string, act: () => void, danger = false) => async () => {
    if (await dialogs.confirm({ title, message, confirmLabel, danger })) after(act)();
  };
  const actions: Array<{ label: string; run: () => void; color?: string; variant?: string }> = [];
  if (place === 'equipment') {
    actions.push({ label: t('卸下'), run: after(() => driver.unequipItem(item.slot)) });
    return actions;
  }
  if (place === 'warehouse') {
    if (play?.warehouseOpen) actions.push({ label: t('取出'), run: after(() => driver.withdrawItem(item.slot)) });
    return actions;
  }
  if (item.usable) {
    actions.push({ label: t('使用'), run: ask(t('使用物品'), tf('确定使用 ${item.name}？', [item.name]), t('使用'), () => driver.useItem(item.slot)) });
  }
  if (item.equippable) actions.push({ label: t('装备'), run: after(() => driver.equipItem(item.slot)) });
  if (play?.shop) {
    actions.push({
      label: t('出售'),
      run: ask(t('出售物品'), tf('确定把 ${label} 卖给商店？', [label]), t('出售'), () => driver.sellItem(item.slot, item.quantity)),
    });
  }
  if (play?.warehouseOpen) actions.push({ label: t('存入'), run: after(() => driver.depositItem(item.slot)) });
  if (play?.social.trade.active) {
    actions.push({ label: t('放入交易'), run: after(() => driver.social.tradeOfferItem(item.slot)) });
  }
  actions.push({
    label: t('移动'),
    variant: 'default',
    run: async () => {
      const to = Number(await dialogs.prompt({ title: tf('移动 ${item.name}', [item.name]), label: t('移到第几格') + ' (1–' + BAG_CAPACITY + ')', kind: 'number', min: 1, max: BAG_CAPACITY }));
      if (to > 0) after(() => driver.inventory.move(item.slot, to - 1))();
    },
  });
  if (item.quantity > 1) {
    actions.push({
      label: t('拆分'),
      variant: 'default',
      run: async () => {
        const count = Number(
          await dialogs.prompt({ title: tf('拆分 ${item.name}', [item.name]), label: tf('拆出数量（1–${item.quantity - 1}）', [item.quantity - 1]), kind: 'number', min: 1, max: item.quantity - 1 }),
        );
        if (count > 0) after(() => driver.inventory.split(item.slot, count))();
      },
    });
  }
  const stack = item.name + '×' + item.quantity;
  actions.push({
    label: t('丢弃'),
    color: 'red',
    variant: 'light',
    run: ask(t('丢弃物品'), tf('丢弃 ${stack}？整组永久删除，不会落地。', [stack]), t('丢弃'), () => driver.discardItem(item.slot, item.guard, 'drop'), true),
  });
  actions.push({
    label: t('销毁'),
    color: 'red',
    variant: 'outline',
    run: ask(t('销毁物品'), tf('销毁 ${stack}？即使不可丢弃，也会整组永久删除。认主物品请使用生活技能销毁。', [stack]), t('销毁'), () => driver.discardItem(item.slot, item.guard, 'destroy'), true),
  });
  return actions;
}

function ItemBody({ item, place, play, onClose }: ItemDrawerProps & { readonly item: ItemRow }) {
  const actions = useItemActions(item, place, play, onClose);
  return (
    <Stack gap="sm">
      <Group gap="sm" wrap="nowrap">
        <ItemIcon iconId={item.iconId} name={item.name} size={48} />
        <div>
          <Text fw={600}>{item.name}</Text>
          <Group gap={6}>
            <Badge size="sm" variant="light">
              {qualityLabel(item.quality)}
            </Badge>
            <Text size="xs" c="dimmed">
              {tf('${item.slotLabel} · 数量 ${item.quantity}', [item.slotLabel, item.quantity])}
            </Text>
          </Group>
        </div>
      </Group>
      {item.detail.length > 0 && (
        <List size="sm" spacing={2} aria-label={t("物品说明")}>
          {item.detail.map((line, index) => (
            <List.Item key={`${index}-${line}`}>{line}</List.Item>
          ))}
        </List>
      )}
      {actions.length > 0 ? (
        <Group gap="xs">
          {actions.map((action) => (
            <Button key={action.label} color={action.color} variant={action.variant ?? 'filled'} onClick={action.run}>
              {action.label}
            </Button>
          ))}
        </Group>
      ) : (
        <Text size="xs" c="dimmed">
          {place === 'warehouse' ? t('存取物品请到客栈找店小二打开仓库。') : t('这里没有可用的操作。')}
        </Text>
      )}
    </Stack>
  );
}

export function ItemDrawer(props: ItemDrawerProps) {
  const { item, onClose } = props;
  return (
    <Drawer
      opened={item !== null}
      onClose={onClose}
      position="bottom"
      size="auto"
      title={t("物品详情")}
      classNames={{ body: 'xl-drawer-body' }}
      zIndex={200}
    >
      {item && <ItemBody {...props} item={item} />}
    </Drawer>
  );
}
