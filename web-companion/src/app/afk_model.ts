// 挂机 (每日委托, 离线挂机): plain copy of the facade's flat AfkView.
// 任务挂机 (the automatic 循环任务 loop) was removed on 2026-11-23.
// Every rule and number is the server's; Chinese labels are composed here.
import type { AfkView } from '../generated/facade/xlqy_web_facade.js';
import { take } from './take';
import { t, tf } from './i18n';

/** Facade `commission_states` values (`projection::afk::COMMISSION_*`). */
export const AFK_COMMISSION_ACCEPTED = 1;
export const AFK_COMMISSION_DONE = 2;
/** Wire `AfkResult::Rejected`. */
const AFK_REJECTED = 2;

const COMMISSION_STATES = ['未接', '进行中', '已完成'];

export interface AfkCommission {
  readonly title: string;
  readonly progress: number;
  readonly required: number;
  /** 0 未接, 1 进行中, 2 已完成. */
  readonly state: number;
  readonly stateLabel: string;
  readonly reward: string;
}

export interface AfkReport {
  /** Unix seconds of the settlement. */
  readonly at: number;
  readonly offline: string;
  readonly settled: string;
  readonly free: string;
  readonly extra: string;
  readonly numen: number;
  readonly gold: number;
  readonly items: readonly string[];
}

export interface Afk {
  readonly loaded: boolean;
  readonly pending: boolean;
  readonly message: string;
  readonly refused: boolean;
  readonly commissions: readonly AfkCommission[];
  readonly offlineEnabled: boolean;
  /** 元神 / 钱 / items per hour. */
  readonly rateLines: readonly string[];
  readonly sampleDays: number;
  readonly freeLeft: string;
  readonly extraAvailable: string;
  readonly percent: number;
  readonly report: AfkReport | null;
}

/** `3725` → `1小时2分`. */
export function afkDuration(secs: number): string {
  const hours = Math.floor(secs / 3600);
  const minutes = Math.floor((secs % 3600) / 60);
  if (hours > 0) return minutes > 0 ? tf('${hours}小时${minutes}分', [hours, minutes]) : tf('${hours}小时', [hours]);
  return tf('${minutes}分', [minutes]);
}

/** Items × 1000 → at most two decimals (`2500` → `2.5`). */
function milli(value: number): string {
  return String(Math.round(value / 10) / 100);
}

function commissionTitle(kind: number, map: string, target: string, required: number): string {
  if (kind === 2) return tf('上交${target}×${required}', [target, required]);
  return kind === 1
    ? tf('${map}采集${target}×${required}', [map, target, required])
    : tf('${map}击败${target}×${required}', [map, target, required]);
}

export function toAfk(value: AfkView): Afk {
  return take(value, (a) => {
    const kinds = Array.from(a.commission_kinds);
    const maps = a.commission_maps;
    const required = Array.from(a.commission_required);
    const progress = Array.from(a.commission_progress);
    const states = Array.from(a.commission_states);
    const rewards = a.commission_rewards;
    const rateMilli = Array.from(a.rate_item_milli);
    const reportCounts = Array.from(a.report_item_counts);
    return {
      loaded: a.loaded,
      pending: a.pending,
      message: a.message,
      refused: a.result === AFK_REJECTED,
      commissions: a.commission_targets.map((target, index) => {
        const state = states[index] ?? 0;
        return {
          title: commissionTitle(kinds[index] ?? 0, maps[index] ?? '', target, required[index] ?? 0),
          progress: progress[index] ?? 0,
          required: required[index] ?? 0,
          state,
          stateLabel: t(COMMISSION_STATES[state] ?? ''),
          reward: rewards[index] ?? '',
        };
      }),
      offlineEnabled: a.offline_enabled,
      rateLines: [
        tf('元神 ${a.numen_per_hour}/小时', [a.numen_per_hour]),
        tf('钱 ${a.gold_per_hour}/小时', [a.gold_per_hour]),
        ...a.rate_item_names.map((name, index) => tf('${name} ${milli(rateMilli[index] ?? 0)}/小时', [name, milli(rateMilli[index] ?? 0)])),
      ],
      sampleDays: a.sample_days,
      freeLeft: afkDuration(a.free_left_secs),
      extraAvailable: afkDuration(a.extra_available_secs),
      percent: a.offline_percent,
      report: a.has_report
        ? {
            at: a.report_at_secs,
            offline: afkDuration(a.report_offline_secs),
            settled: afkDuration(a.report_settled_secs),
            free: afkDuration(a.report_free_secs),
            extra: afkDuration(a.report_extra_secs),
            numen: a.report_numen,
            gold: a.report_gold,
            items: a.report_item_names.map((name, index) => `${name}×${reportCounts[index] ?? 0}`),
          }
        : null,
    };
  });
}
