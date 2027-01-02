// 背包 tab: bag grid (整理), and the 仓库 (actions only while the 客栈 panel is open).
import { Alert, Button, Group, SegmentedControl, Stack, Text, Title } from '@mantine/core';
import { useEffect, useState } from 'react';
import type { Play } from '../../app/play_model';
import type { ItemRow, Sheet } from '../../app/view_model';
import { useDialogs } from '../feedback/dialogs';
import { useDriver } from '../store/driver_context';
import { ItemDrawer, type ItemPlace } from './ItemDrawer';
import { PagedItems } from './PagedItems';
import { BAG_CAPACITY, STORE_CAPACITY } from '../../app/bag';
import { t, tf } from '../../app/i18n';

export function useItemPicker(lists: Record<ItemPlace, readonly ItemRow[]>) {
  const [picked, setPicked] = useState<{ place: ItemPlace; slot: number } | null>(null);
  // Always show the current row of the picked slot (it may change or vanish).
  const item = picked ? (lists[picked.place].find((row) => row.slot === picked.slot) ?? null) : null;
  return {
    item,
    place: picked?.place ?? 'bag',
    pick: (place: ItemPlace) => (row: ItemRow) => setPicked({ place, slot: row.slot }),
    close: () => setPicked(null),
  };
}

function WarehouseGold() {
  const driver = useDriver();
  const dialogs = useDialogs();
  const move = (deposit: boolean) => async () => {
    const amount = Number(await dialogs.prompt({ title: deposit ? t('存钱') : t('取钱'), label: t('金额'), kind: 'number', min: 1 }));
    if (amount > 0) driver.inventory.storeGold(deposit, amount);
  };
  return (
    <Group gap="xs">
      <Button size="xs" variant="light" onClick={move(true)}>
        {t('存钱')}
      </Button>
      <Button size="xs" variant="light" onClick={move(false)}>
        {t('取钱')}
      </Button>
      <Button size="xs" variant="default" onClick={() => driver.closePanel()}>
        {t('关闭仓库')}
      </Button>
    </Group>
  );
}

export function BagPanel({ sheet, play }: { readonly sheet: Sheet; readonly play: Play | null }) {
  const driver = useDriver();
  const open = play?.warehouseOpen ?? false;
  const [view, setView] = useState<'bag' | 'warehouse'>(open ? 'warehouse' : 'bag');
  useEffect(() => {
    // The guide and the bag share one server snapshot of the Treasure Bag.
    if (view === 'bag' && sheet.vaultEquipmentCount === undefined) driver.refreshGuide();
  }, [driver, view, sheet.vaultEquipmentCount]);
  const picker = useItemPicker({ bag: sheet.bag, equipment: sheet.equipment, warehouse: sheet.warehouse });
  const deposit = sheet.attributes.find((row) => row.label === t('存款'))?.value ?? '0';
  return (
    <Stack>
      <Group justify="space-between">
        <Title order={4}>{view === 'bag' ? t('普通背包') + ' · ' + sheet.bag.length + '/' + BAG_CAPACITY : t('仓库') + ' · ' + sheet.warehouse.length + '/' + STORE_CAPACITY}</Title>
        {view === 'bag' && (
          <Button size="xs" variant="light" onClick={() => driver.inventory.sort()}>
            {t('整理背包')}
          </Button>
        )}
      </Group>
      {view === 'bag' && (
        <Text size="sm" c="dimmed">
          {sheet.vaultEquipmentCount === undefined
            ? t('百宝囊物品不占普通背包格')
            : tf('百宝囊不占普通背包格 · 装备 ${count} 件', [sheet.vaultEquipmentCount])}
        </Text>
      )}
      <SegmentedControl
        fullWidth
        value={view}
        onChange={(value) => setView(value === 'warehouse' ? 'warehouse' : 'bag')}
        data={[
          { value: 'bag', label: tf('背包（${sheet.bag.length}）', [sheet.bag.length]) },
          { value: 'warehouse', label: tf('仓库（${sheet.warehouse.length}）', [sheet.warehouse.length]) },
        ]}
      />
      {open && (
        <Alert color="teal" variant="light" title={t("仓库（已打开）")}>
          <Stack gap="xs">
            <Text size="sm">{tf('点背包里的物品「存入」，点仓库里的物品「取出」。存款：${deposit}', [deposit])}</Text>
            <WarehouseGold />
          </Stack>
        </Alert>
      )}
      {view === 'warehouse' && !open && (
        <Text size="xs" c="dimmed">{t('存取物品请到客栈找店小二打开仓库。')}</Text>
      )}
      <PagedItems key={view + String(open)} deposit={view === 'bag'} open={open}
        rows={sheet[view]} targetCount={view === 'bag' ? sheet.warehouse.length : sheet.bag.length}
        onPick={picker.pick(view)} />
      <ItemDrawer item={picker.item} place={picker.place} play={play} onClose={picker.close} />
    </Stack>
  );
}
