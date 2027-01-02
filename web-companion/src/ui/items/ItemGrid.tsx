// Items as tappable tiles (icon, name, count); a tap opens the detail drawer.
import { Text, UnstyledButton } from '@mantine/core';
import type { ItemRow } from '../../app/view_model';
import { ItemIcon } from '../icon/ItemIcon';
import { t } from '../../app/i18n';

export const QUALITY = ['普通', '精良', '稀有', '极品'];

export function qualityLabel(quality: number): string {
  return t(QUALITY[quality] ?? QUALITY[0] ?? '');
}

export function ItemGrid({
  rows,
  empty,
  label,
  onPick,
  selected,
}: {
  readonly rows: readonly ItemRow[];
  readonly empty: string;
  readonly label: string;
  readonly selected?: ReadonlySet<number>;
  readonly onPick: (row: ItemRow) => void;
}) {
  if (rows.length === 0) {
    return (
      <Text c="dimmed" size="sm">
        {empty}
      </Text>
    );
  }
  return (
    <div className="xl-item-grid" role="list" aria-label={label}>
      {rows.map((row) => (
        <UnstyledButton
          key={`${row.slot}-${row.name}`}
          className="xl-item-tile"
          role="listitem"
          data-quality={row.quality}
          data-slot={row.slot}
          data-selected={selected?.has(row.slot) || undefined}
          aria-label={`${row.slotLabel} ${row.name}${row.quantity > 1 ? ` ×${row.quantity}` : ''}（${qualityLabel(row.quality)}）`}
          onClick={() => onPick(row)}
        >
          {selected && <span className="xl-batch-check" aria-hidden="true">{selected.has(row.slot) ? '✓' : ''}</span>}
          <ItemIcon iconId={row.iconId} name={row.name} />
          {row.quantity > 1 && <span className="xl-item-count">{row.quantity}</span>}
          <span className="xl-item-name">{row.name}</span>
        </UnstyledButton>
      ))}
    </div>
  );
}
