import { createContext } from 'react';

export type SystemPreset = 'all' | 'compact' | 'important';
export const SystemFilterContext = createContext<{
  preset: SystemPreset;
  setPreset: (preset: SystemPreset) => void;
}>({ preset: 'all', setPreset: () => {} });

// The facade assigns tiers using xlqy_core::chat_window::SystemFilterPreset.
// Ordinary and private chat never participate in the system filter.
export const IMPORTANT = 1;
export const ROUTINE = 4;
export const COMPACT_HIDDEN = 5;
export const MERGED_DETAIL = 6;
export const SUMMABLE_GAIN = 7;

export function systemKind(kind: number | undefined) {
  return kind === IMPORTANT || kind === ROUTINE || kind === COMPACT_HIDDEN || kind === MERGED_DETAIL || kind === SUMMABLE_GAIN;
}

export function visible(kind: number | undefined, preset: SystemPreset) {
  if (kind === MERGED_DETAIL) return false;
  if (kind === COMPACT_HIDDEN || kind === SUMMABLE_GAIN) return preset === 'all';
  return kind !== ROUTINE || preset !== 'important';
}
