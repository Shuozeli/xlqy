// 交易: both sides, 设置金钱, 锁定/解锁, 交易 (confirmed), 取消.
import { Badge, Button, Card, Group, Stack, Text } from '@mantine/core';
import type { Trade as TradeModel, TradeSide } from '../../app/social_model';
import { useDialogs } from '../feedback/dialogs';
import { ItemIcon } from '../icon/ItemIcon';
import { useDriver } from '../store/driver_context';
import { t, tf } from '../../app/i18n';

function Side({ caption, side, onRemove }: { readonly caption: string; readonly side: TradeSide; readonly onRemove?: (slot: number) => void }) {
  return (
    <Card withBorder radius="md" padding="sm">
      <Group justify="space-between" mb="xs">
        <Text fw={600}>{caption}</Text>
        <Group gap={4}>
          <Text size="sm">{tf('${side.gold}金', [side.gold])}</Text>
          {side.locked && <Badge size="sm">{t('已锁定')}</Badge>}
          {side.confirmed && (
            <Badge size="sm" color="teal">
              {t('已确认')}
            </Badge>
          )}
        </Group>
      </Group>
      {side.items.length === 0 ? (
        <Text size="sm" c="dimmed">
          {t('没有物品')}
        </Text>
      ) : (
        <ul className="xl-rows">
          {side.items.map((row) => (
            <li key={row.slot}>
              <Group gap="xs" className="xl-row-main" wrap="nowrap">
                <ItemIcon iconId={row.iconId} name={row.name} size={24} />
                <Text size="sm">
                  {row.name}×{row.quantity}
                </Text>
              </Group>
              {onRemove && (
                <Button size="compact-sm" variant="subtle" onClick={() => onRemove(row.slot)}>
                  {t('取回')}
                </Button>
              )}
            </li>
          ))}
        </ul>
      )}
    </Card>
  );
}

export function Trade({ trade }: { readonly trade: TradeModel }) {
  const driver = useDriver();
  const dialogs = useDialogs();
  const social = driver.social;
  if (!trade.active) {
    return <Text c="dimmed">{t('没有进行中的交易。在「附近」里向玩家发起交易。')}</Text>;
  }
  return (
    <Stack>
      <Text size="sm">{tf('正在与 ${trade.partner} 交易（在背包里点物品「放入交易」）', [trade.partner])}</Text>
      <Side caption={trade.partner} side={trade.theirs} />
      <Side caption={t("我")} side={trade.mine} onRemove={(slot) => social.tradeRemoveItem(slot)} />
      <Group gap="xs">
        <Button
          variant="light"
          disabled={trade.mine.locked}
          onClick={async () => {
            const gold = await dialogs.prompt({ title: t('交易金钱'), label: t('金额'), kind: 'number', min: 0, initial: trade.mine.gold });
            if (gold !== null && Number(gold) >= 0) social.tradeGold(Number(gold));
          }}
        >
          {t('设置金钱')}
        </Button>
        {trade.mine.locked ? (
          <Button variant="default" onClick={() => social.tradeUnlock()}>
            {t('解锁')}
          </Button>
        ) : (
          <Button variant="default" onClick={() => social.tradeLock()}>
            {t('锁定')}
          </Button>
        )}
        <Button
          disabled={!trade.mine.locked || !trade.theirs.locked}
          onClick={async () => {
            const ok = await dialogs.confirm({
              title: t('确认交易'),
              message: tf('给出 ${trade.mine.gold}金 和 ${trade.mine.items.length} 件物品，换取 ${trade.theirs.gold}金 和 ${trade.theirs.items.length} 件物品。确定交易？', [trade.mine.gold, trade.mine.items.length, trade.theirs.gold, trade.theirs.items.length]),
              confirmLabel: t('交易'),
            });
            if (ok) social.tradeConfirm();
          }}
        >
          {t('交易')}
        </Button>
        <Button variant="subtle" color="red" onClick={() => social.tradeCancel()}>
          {t('取消')}
        </Button>
      </Group>
    </Stack>
  );
}
