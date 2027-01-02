// Quest views for the phone UI, from the facade's task log, and where 前往
// goes: the NPC's index in the current map's navigation list (the facade
// paths there and talks, like the PC task tracker's NPC link).

import type { NavigationView, TaskLogView } from '../generated/facade/xlqy_web_facade.js';

export interface QuestRow {
  title: string;
  category: string;
  status: string;
  step: string;
  npcs: string[];
  objectives: string[];
  reward: string;
  description: string;
  finished: boolean;
}

export interface OfferRow {
  npc: string;
  task: string;
  level: number;
  taken: boolean;
}

/** NPC names in a task's 相关人物 text ("甲、乙", "甲,乙", "甲 乙"). */
export function npcNames(text: string): string[] {
  return text.split(/[、,，\s/]+/).map((name) => name.replace(/[（(].*?[）)]/g, '').trim()).filter(Boolean);
}

export function questRows(tasks: TaskLogView): QuestRow[] {
  return tasks.titles.map((title, i) => ({
    title,
    category: tasks.categories[i] ?? '',
    status: tasks.statuses[i] ?? '',
    step: tasks.steps[i] ?? '',
    npcs: npcNames(tasks.npcs[i] ?? ''),
    objectives: (tasks.objectives[i] ?? '').split('\n').filter(Boolean),
    reward: tasks.rewards[i] ?? '',
    description: tasks.descriptions[i] ?? '',
    finished: tasks.finished[i] === 1,
  }));
}

export function offerRows(tasks: TaskLogView): OfferRow[] {
  return tasks.query_tasks.map((task, i) => ({
    npc: tasks.query_npcs[i] ?? '',
    task,
    level: tasks.query_levels[i] ?? 0,
    taken: tasks.query_taken[i] === 1,
  }));
}

/** The quest the tracker shows: the first unfinished, else the first open offer. */
export interface Tracked {
  title: string;
  step: string;
  npcs: string[];
}

/** The tracker line, like the PC task tracker: the first unfinished task with its NPCs, else the first open offer. */
export function trackedQuest(tasks: TaskLogView): Tracked | null {
  const open = questRows(tasks).find((q) => !q.finished);
  if (open) return { title: open.title, step: open.step || open.objectives[0] || '', npcs: open.npcs };
  const offer = offerRows(tasks).find((o) => !o.taken);
  return offer ? { title: offer.task, step: `找${offer.npc}接取`, npcs: [offer.npc] } : null;
}

/** Index of `name` in the current map's NPC list, or -1. */
export function mapNpcIndex(nav: NavigationView, name: string): number {
  if (!name) return -1;
  const exact = nav.map_npcs.findIndex((npc) => npc.name === name);
  return exact >= 0 ? exact : nav.map_npcs.findIndex((npc) => npc.name.includes(name) || name.includes(npc.name));
}
