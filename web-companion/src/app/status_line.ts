// The status bar's numbers, read from the character sheet rows the facade
// already formats (生命 "80/100", 内力 "20/50", 金钱 "5000"). Display only.
import type { StatRow } from './view_model';
import { t } from './i18n';

export interface Gauge {
  readonly current: number;
  readonly max: number;
}

export interface StatusLine {
  readonly life: Gauge | null;
  readonly mana: Gauge | null;
  readonly gold: string;
}

function gauge(rows: readonly StatRow[], label: string): Gauge | null {
  const match = rows.find((row) => row.label === label)?.value.match(/^(-?\d+)\/(\d+)$/);
  if (!match) return null;
  return { current: Number(match[1]), max: Number(match[2]) };
}

export function statusLine(rows: readonly StatRow[]): StatusLine {
  return {
    life: gauge(rows, t('生命')),
    mana: gauge(rows, t('内力')),
    gold: rows.find((row) => row.label === t('金钱'))?.value ?? '0',
  };
}

/** 0..100 for a progress bar. */
export function percent(value: Gauge | null): number {
  if (!value || value.max <= 0) return 0;
  return Math.max(0, Math.min(100, (value.current / value.max) * 100));
}
