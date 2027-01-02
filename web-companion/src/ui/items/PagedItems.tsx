import { Button, Group, NativeSelect, Text, TextInput } from '@mantine/core';
import { useState } from 'react';
import { BAG_CAPACITY, BAG_PAGE_SIZE, STORE_CAPACITY } from '../../app/bag';
import { t } from '../../app/i18n';
import type { ItemRow } from '../../app/view_model';
import { useDialogs } from '../feedback/dialogs';
import { useDriver } from '../store/driver_context';
import { ItemGrid } from './ItemGrid';

type Props = {
  readonly deposit: boolean;
  readonly open: boolean;
  readonly rows: readonly ItemRow[];
  readonly targetCount: number;
  readonly onPick: (row: ItemRow) => void;
};

export function PagedItems({ deposit, rows, targetCount, open, onPick }: Props) {
  const driver = useDriver();
  const dialogs = useDialogs();
  const [page, setPage] = useState(0);
  const [search, setSearch] = useState('');
  const [selected, select] = useState<Map<number, ItemRow> | null>(null);
  const capacity = deposit ? BAG_CAPACITY : STORE_CAPACITY;
  const free = (deposit ? STORE_CAPACITY : BAG_CAPACITY) - targetCount;
  const query = search.trim().toLowerCase();
  const matches = query ? rows.filter((row) => row.name.toLowerCase().includes(query)) : rows;
  const pages = query ? Math.max(1, Math.ceil(matches.length / BAG_PAGE_SIZE)) : capacity / BAG_PAGE_SIZE;
  const current = Math.min(page, pages - 1);
  const first = current * BAG_PAGE_SIZE;
  const visible = query ? matches.slice(first, first + BAG_PAGE_SIZE)
    : rows.filter((row) => row.slot >= first && row.slot < first + BAG_PAGE_SIZE);
  const counts = Array<number>(pages).fill(0);
  if (!query) for (const row of rows) {
    const index = Math.floor(row.slot / BAG_PAGE_SIZE);
    counts[index] = (counts[index] ?? 0) + 1;
  }
  const picks = Array.from(selected?.values() ?? []);
  const stale = picks.some((p) => !rows.some((row) => p.slot === row.slot && row.guard === p.guard));
  const fullPage = visible.length > 0 && visible.every((r) => selected?.has(r.slot));
  const pageWouldOverflow = new Set([...picks, ...visible].map((r) => r.slot)).size > BAG_PAGE_SIZE;
  const toggle = (list: readonly ItemRow[]) => {
    const next = new Map(selected);
    const remove = list.every((r) => next.has(r.slot));
    for (const row of list) {
      if (remove) next.delete(row.slot);
      else if (next.size < BAG_PAGE_SIZE && !next.has(row.slot)) next.set(row.slot, row);
    }
    select(next);
  };
  const label = deposit ? t('背包') : t('仓库');
  const verb = deposit ? t('批量存入') : t('批量取出');
  const submit = async () => {
    const confirmLabel = deposit ? t('确认存入') : t('确认取出');
    const preview = picks.slice(0, 3).map((p) => p.name + ' ×' + p.quantity).join('、');
    if (await dialogs.confirm({
      title: verb, confirmLabel,
      message: preview + (picks.length > 3 ? '…' : '') + ' · ' + picks.length + t(' 组。优先叠放，空间不足则整批取消。'),
    })) {
      driver.inventory.storeBatch(deposit, picks);
      select(null);
    }
  };
  return (
    <>
      <Group gap="xs" wrap="nowrap">
        <TextInput flex={1} miw={0} aria-label={t('搜索物品')} placeholder={t('搜索物品')} value={search}
          onChange={(e) => { setSearch(e.currentTarget.value); setPage(0); }} />
        <NativeSelect aria-label={deposit ? t('背包页码') : t('仓库页码')} value={String(current)}
          onChange={(e) => setPage(Number(e.currentTarget.value))}
          data={counts.map((count, index) => ({
            value: String(index), label: (index + 1) + '/' + pages + (query ? '' : ' · ' + count),
          }))} />
      </Group>
      {open && (
        <Group gap="xs">
          <Button size="xs" variant="light" onClick={() => select(selected ? null : new Map())}>
            {selected ? t('取消多选') : verb}
          </Button>
          {selected && <>
            <Button size="xs" variant="default" disabled={!visible.length || pageWouldOverflow}
              onClick={() => toggle(visible)}>{fullPage ? t('取消本页') : t('全选本页')}</Button>
            <Button size="xs" variant="subtle" onClick={() => select(new Map())}>{t('清空')}</Button>
            <Button size="xs" disabled={!picks.length || stale} onClick={submit}>
              {deposit ? t('存入') : t('取出')} {picks.length}/{BAG_PAGE_SIZE}
            </Button>
          </>}
        </Group>
      )}
      {selected && <Text size="xs" c={stale ? 'red' : 'dimmed'}>
        {stale ? t('所选物品已变化，请清空后重选') : pageWouldOverflow ? t('请逐个选择，本页全选会超过 40 组') :
          (deposit ? t('仓库空格') : t('背包空格')) + ' ' + free + t(' · 跨页保留，最多选择 40 组')}
      </Text>}
      <ItemGrid rows={visible} label={label} onPick={selected ? (row) => toggle([row]) : onPick}
        {...(selected ? { selected: new Set(selected.keys()) } : {})}
        empty={query ? t('没有匹配的物品') : rows.length ? t('本页为空') :
          deposit ? t('背包是空的') : t('仓库是空的')} />
    </>
  );
}
