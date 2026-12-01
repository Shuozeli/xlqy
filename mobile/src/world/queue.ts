// One draw queue for scene objects and actors, ordered by sort Y — the source
// rule (KmMapDraw): an actor south of a building's base draws in front of it.
// Ground objects are not in the queue; they draw first, in map order.

export interface QueueObject {
  kind: 'object';
  index: number;
  sortY: number;
}

export interface QueueActor {
  kind: 'actor';
  id: string;
  sortY: number;
}

export type QueueItem = QueueObject | QueueActor;

/** Stable: equal sort Y keeps objects before actors, then input order. */
export function buildQueue(objects: readonly QueueObject[], actors: readonly QueueActor[]): QueueItem[] {
  const items: QueueItem[] = [...objects, ...actors];
  const rank = (item: QueueItem) => (item.kind === 'object' ? 0 : 1);
  return items
    .map((item, order) => ({ item, order }))
    .sort((a, b) => a.item.sortY - b.item.sortY || rank(a.item) - rank(b.item) || a.order - b.order)
    .map(({ item }) => item);
}
