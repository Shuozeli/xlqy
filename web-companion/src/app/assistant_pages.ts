// Plain copy of the 挂机设置 pages projection (目标过滤, 自动打坐/逃跑, 效率保护,
// 自动聊天). Every wasm-heap object is freed after copying; rules stay in Rust.
import type { AssistantPagesView } from '../generated/facade/xlqy_web_facade.js';
import { take } from './take';

export interface FilterGroup {
  /** Activity code sent back (0 拾取, 4 打怪, 2 采集, 3 挖矿). */
  readonly activity: number;
  readonly title: string;
  readonly caption: string;
  readonly enabled: boolean;
  /** One name per line. */
  readonly lines: string;
}

export interface LegacyFilter {
  readonly activity: number;
  readonly title: string;
  readonly details: readonly string[];
}

export interface ThresholdRow {
  readonly label: string;
  readonly enabled: boolean;
  readonly threshold: number;
}

export interface PageToggle {
  readonly key: string;
  readonly label: string;
  readonly on: boolean;
  readonly note: string;
}

export interface AssistantPages {
  readonly filters: readonly FilterGroup[];
  readonly legacyFilters: readonly LegacyFilter[];
  /** 白/绿/蓝/紫/金怪 that 自动打怪 attacks; `key` is the row index. */
  readonly attackGrades: readonly PageToggle[];
  readonly meditation: readonly ThresholdRow[];
  /** 遇绿/蓝/紫/金怪逃跑; `key` is the row index. */
  readonly escape: readonly PageToggle[];
  readonly efficiencyEnabled: boolean;
  readonly efficiencyInterval: number;
  readonly efficiencyIntervals: readonly number[];
  readonly chatEnabled: boolean;
  readonly chatChannel: number;
  readonly chatChannels: readonly string[];
  readonly chatInterval: number;
  readonly chatLines: string;
}

export const emptyPages: AssistantPages = {
  filters: [],
  legacyFilters: [],
  attackGrades: [],
  meditation: [],
  escape: [],
  efficiencyEnabled: false,
  efficiencyInterval: 0,
  efficiencyIntervals: [],
  chatEnabled: false,
  chatChannel: 0,
  chatChannels: [],
  chatInterval: 0,
  chatLines: '',
};

export function toPages(value: AssistantPagesView | undefined): AssistantPages {
  if (!value) return emptyPages;
  return take(value, (p) => ({
    filters: p.filters.map((row) =>
      take(row, (r) => ({ activity: r.activity, title: r.title, caption: r.caption, enabled: r.enabled, lines: r.lines })),
    ),
    legacyFilters: p.legacy_filters.map((row) =>
      take(row, (r) => ({ activity: r.activity, title: r.title, details: r.details })),
    ),
    attackGrades: p.attack_grades.map((row) =>
      take(row, (r) => ({ key: r.key, label: r.label, on: r.on, note: r.note })),
    ),
    meditation: p.meditation.map((row) =>
      take(row, (r) => ({ label: r.label, enabled: r.enabled, threshold: r.threshold })),
    ),
    escape: p.escape.map((row) => take(row, (r) => ({ key: r.key, label: r.label, on: r.on, note: r.note }))),
    efficiencyEnabled: p.efficiency_enabled,
    efficiencyInterval: p.efficiency_interval,
    efficiencyIntervals: Array.from(p.efficiency_intervals),
    chatEnabled: p.chat_enabled,
    chatChannel: p.chat_channel,
    chatChannels: p.chat_channels,
    chatInterval: p.chat_interval,
    chatLines: p.chat_lines,
  }));
}
