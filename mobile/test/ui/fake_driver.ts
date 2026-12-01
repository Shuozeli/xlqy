// A GameDriver stand-in for panel tests: plain view objects shaped like the
// facade's (only the fields the panels read), and a facade that records
// every call instead of talking to a server.

import type { GameDriver, Snapshot } from '../../src/app/driver';

export interface FakeDriver {
  driver: GameDriver;
  /** `name(arg, ...)` of every facade call, in order. */
  calls: string[];
  /** Replace the snapshot and notify subscribers (a facade revision). */
  publish: (next: Snapshot) => void;
}

type Loose = Record<string, unknown>;

export function item(slot: number, name: string, over: Loose = {}): Loose {
  return {
    slot, slot_label: '', name, icon_id: '', quantity: 1, quality: 1,
    usable: false, equippable: false, detail: [], ...over,
  };
}

export function skill(id: string, name: string, over: Loose = {}): Loose {
  return { id, name, level: 1, cooldown: 0, mana_cost: 10, offensive: true, passive: false, quick_slot: 0, pick_refusal: '', ...over };
}

export function snapshot(over: { sheet?: Loose; play?: Loose; scene?: Loose } = {}): Snapshot {
  const closed = { open: false };
  return {
    revision: 1,
    connected: true,
    view: {
      sheet: {
        name: '测试侠', profession: '武士', level: 12, map: '杭州城', attributes: [], bag: [], equipment: [],
        friends: [], warehouse: [], ...over.sheet,
      },
      play: {
        chat: [], notices: [], warehouse_open: false, shop: undefined, dialogue: undefined,
        navigation: { map: '杭州城', status: '', active: false, map_npcs: [] },
        social: { nearby_players: [] },
        tasks: {
          done: 0, titles: [], statuses: [], finished: [], categories: [], npcs: [], steps: [], descriptions: [],
          rewards: [], objectives: [], query_npcs: [], query_tasks: [], query_levels: [], query_taken: [],
        },
        assistant: { running: false, synchronized: false, status: '', statistics: [], config: { synchronized: false } },
        ...over.play,
      },
    },
    scene: {
      player: { base_pts: 0, gold_text: '100', item_gold_text: '0', mounted: false, dead: false, x: 0, y: 0 },
      skills: [], quick_skills: [], quick_items: [], entities: [],
      inlay: closed, recycle: closed, refine: closed, upgrade: closed,
      ...over.scene,
    },
  } as unknown as Snapshot;
}

export function fakeDriver(initial: Snapshot = snapshot()): FakeDriver {
  const calls: string[] = [];
  const listeners = new Set<() => void>();
  let current = initial;
  const facade = new Proxy(
    {},
    {
      get: (_target, name) => (...args: unknown[]) => {
        calls.push(`${String(name)}(${args.map((a) => JSON.stringify(a)).join(', ')})`);
        return true;
      },
    },
  );
  const driver = {
    facade,
    get snapshot() {
      return current;
    },
    act(fn: (f: unknown) => void) {
      fn(facade);
    },
    subscribe(listener: () => void) {
      listeners.add(listener);
      return () => listeners.delete(listener);
    },
  } as unknown as GameDriver;
  return {
    driver,
    calls,
    publish(next) {
      current = next;
      for (const listener of listeners) listener();
    },
  };
}
