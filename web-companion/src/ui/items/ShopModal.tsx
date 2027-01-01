// 商店 as a modal: 购买 (quantity asked for stackable goods, else confirmed) and
// 出售 from the bag (confirmed).
import { Button, Group, Modal, SegmentedControl, Stack, Text } from '@mantine/core';
import { useState } from 'react';
import type { Shop } from '../../app/play_model';
import type { ItemRow } from '../../app/view_model';
import { useDialogs } from '../feedback/dialogs';
import { unchanged } from './ItemDrawer';
import { toast } from '../feedback/game_toasts';
import { ItemIcon } from '../icon/ItemIcon';
import { useDriver } from '../store/driver_context';
import { t, tf } from '../../app/i18n';

function BuyList({ shop }: { readonly shop: Shop }) {
  const driver = useDriver();
  const dialogs = useDialogs();
  return (
    <ul className="xl-rows" aria-label={t("商品")}>
      {shop.rows.map((row, index) => (
        <li key={`${index}-${row.name}`}>
          <Group gap="sm" wrap="nowrap" className="xl-row-main">
            <ItemIcon iconId={row.iconId} name={row.name} />
            <div className="xl-row-main">
              <Text size="sm">{row.name}</Text>
              <Text size="xs" c="dimmed">
                {tf('单价 ${row.price}', [row.price])}
              </Text>
            </div>
          </Group>
          <Button
            size="xs"
            disabled={!row.available}
            onClick={async () => {
              const buy = (quantity: number) => {
                const current = driver.snapshot.play?.shop;
                const offer = current?.rows[index];
                if (current?.title === shop.title && offer?.name === row.name && offer.price === row.price
                  && offer.available && quantity <= offer.maxQuantity) driver.buyItem(index, quantity);
                else toast(t('商品已变化，请重新确认'), 'bad');
              };
              // Only stackable merchandise asks for a quantity; anything else
              // is a one-item confirmation. A quantity is never reduced.
              if (row.maxQuantity <= 1) {
                const ok = await dialogs.confirm({
                  title: tf('购买 ${row.name}', [row.name]),
                  message: tf('确定要购买这件物品吗？（${row.price}）', [row.price]),
                  confirmLabel: t('购买'),
                });
                if (ok) buy(1);
                return;
              }
              const quantity = Number(
                await dialogs.prompt({
                  title: tf('购买 ${row.name}', [row.name]),
                  label: tf('数量（单价 ${row.price}，最多 ${row.maxQuantity}）', [row.price, row.maxQuantity]),
                  kind: 'number',
                  initial: '1',
                  min: 1,
                  max: row.maxQuantity,
                  confirmLabel: t('购买'),
                }),
              );
              if (Number.isInteger(quantity) && quantity > 0) buy(quantity);
            }}
          >
            {t('购买')}
          </Button>
        </li>
      ))}
    </ul>
  );
}

function SellList({ bag }: { readonly bag: readonly ItemRow[] }) {
  const driver = useDriver();
  const dialogs = useDialogs();
  if (bag.length === 0) return <Text c="dimmed">{t('背包是空的')}</Text>;
  return (
    <ul className="xl-rows" aria-label={t("出售")}>
      {bag.map((row) => (
        <li key={`${row.slot}-${row.name}`}>
          <Group gap="sm" wrap="nowrap" className="xl-row-main">
            <ItemIcon iconId={row.iconId} name={row.name} />
            <Text size="sm" className="xl-row-main">
              {row.name}
              {row.quantity > 1 ? ` ×${row.quantity}` : ''}
            </Text>
          </Group>
          <Button
            size="xs"
            variant="light"
            onClick={async () => {
              const ok = await dialogs.confirm({
                title: t('出售物品'),
                message: tf('确定把 ${row.name}×${row.quantity} 卖给商店？', [row.name, row.quantity]),
                confirmLabel: t('出售'),
              });
              if (ok && driver.snapshot.play?.shop && unchanged(row, driver.snapshot.sheet?.bag)) driver.sellItem(row.slot, row.quantity);
            }}
          >
            {t('出售')}
          </Button>
        </li>
      ))}
    </ul>
  );
}

export function ShopModal({ shop, bag }: { readonly shop: Shop; readonly bag: readonly ItemRow[] }) {
  const driver = useDriver();
  const [mode, setMode] = useState<'buy' | 'sell'>('buy');
  return (
    <Modal opened onClose={() => driver.closePanel()} title={shop.title} zIndex={220}>
      <Stack>
        {shop.balance && (
          // KmItemShop m_GoldNum: the 藏珍阁 always shows the money left.
          <Text size="sm" fw={600} aria-live="polite" data-testid="shop-balance">
            {shop.balance}
          </Text>
        )}
        <SegmentedControl
          fullWidth
          value={mode}
          onChange={(value) => setMode(value === 'sell' ? 'sell' : 'buy')}
          data={[
            { value: 'buy', label: t('购买') },
            { value: 'sell', label: t('出售') },
          ]}
        />
        {mode === 'buy' ? <BuyList shop={shop} /> : <SellList bag={bag} />}
        <Button variant="default" onClick={() => driver.closePanel()}>
          {t('离开商店')}
        </Button>
      </Stack>
    </Modal>
  );
}
