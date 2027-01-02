// What a tap on the world means, from the facade's entity interaction codes
// (xlqy_core::world::EntityInteraction): talk, attack, pick up, else walk.

export interface PickEntity {
  id: string;
  kind: string;
  interaction: number;
  x: number;
  y: number;
}

export type TapAction =
  | { kind: 'talk'; id: string }
  | { kind: 'attack'; id: string }
  | { kind: 'pickup'; id: string }
  | { kind: 'resource'; id: string; resourceKind: number }
  | { kind: 'walk'; x: number; y: number };

const TALK = 1;
const PASSIVE_ATTACK = 2;
const ACTIVE_ATTACK = 3;
const ITEM = 4;
const DIG = 5;
const GATHER = 6;
/** An actor's tap box around its grid tile center (32x32 world px + name tag above). */
const HIT_HALF_W = 28;
const HIT_HEIGHT = 44;
const HIT_BELOW = 24;

export function hitTest(entities: readonly PickEntity[], wx: number, wy: number, selfId = ''): PickEntity | null {
  let best: PickEntity | null = null;
  let bestScore = Infinity;
  for (const e of entities) {
    if (e.id === selfId) continue;
    const drop = isDrop(e);
    const halfW = drop ? 20 : HIT_HALF_W;
    const top = drop ? 20 : HIT_HEIGHT;
    if (Math.abs(wx - e.x) > halfW || wy < e.y - top || wy > e.y + HIT_BELOW) continue;
    const score = Math.abs(wx - e.x) + Math.abs(wy - (e.y - top / 2)) * 0.5;
    if (score < bestScore) {
      best = e;
      bestScore = score;
    }
  }
  return best;
}

export function tapAction(entities: readonly PickEntity[], wx: number, wy: number, selfId = ''): TapAction {
  const hit = hitTest(entities, wx, wy, selfId);
  if (hit) {
    if (isDrop(hit)) return { kind: 'pickup', id: hit.id };
    if (hit.interaction === DIG) return { kind: 'resource', id: hit.id, resourceKind: 1 };
    if (hit.interaction === GATHER) return { kind: 'resource', id: hit.id, resourceKind: 2 };
    if (hit.interaction === TALK || hit.kind === 'npc') return { kind: 'talk', id: hit.id };
    if (hit.interaction === PASSIVE_ATTACK || hit.interaction === ACTIVE_ATTACK || hit.kind === 'enemy') return { kind: 'attack', id: hit.id };
  }
  return { kind: 'walk', x: Math.round(wx), y: Math.round(wy) };
}

function isDrop(e: PickEntity): boolean {
  return e.kind === 'drop' || e.kind === 'item' || e.interaction === ITEM;
}
