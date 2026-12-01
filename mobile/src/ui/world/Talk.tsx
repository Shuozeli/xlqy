// 对话 on the touch HUD: picking a small NPC out of a crowd with a finger is
// unreliable, so the HUD offers the talkable NPCs around the hero instead.
//
// - 对话 (above 攻击) names the chosen NPC; a press walks there and opens
//   its dialogue (`tap_entity`, the source DoWithObject talk).
// - The choice is the nearest talkable NPC in reach, and it stays while it is
//   in reach; ⇄ steps to the next one by distance; a tap on an NPC in the
//   world chooses it too. A gold ring marks the chosen NPC in the world.
// - Hidden with no NPC in reach, while a dialogue or shop sheet is open (it
//   covers that corner), and while the hero is dead.

import type { GameDriver } from '../../app/driver';
import type { SceneView } from '../../generated/facade/xlqy_web_facade.js';

/** Reach of 对话 around the hero (world px): about one screen. */
export const TALK_RANGE_X = 640;
export const TALK_RANGE_Y = 320;

export interface TalkTarget {
  id: string;
  name: string;
  /** Task mark of the NPC (？/！), empty when none. */
  mark: string;
  distance: number;
}

/** The talkable NPCs in reach of the hero, nearest first. */
export function talkTargets(scene: SceneView): TalkTarget[] {
  const p = scene.player;
  return scene.entities
    .filter((e) => e.tap === 'talk' && !(e.hp_max > 0 && e.hp <= 0))
    .filter((e) => Math.abs(e.x - p.x) <= TALK_RANGE_X && Math.abs(e.y - p.y) <= TALK_RANGE_Y)
    .map((e) => ({ id: e.id, name: e.name, mark: e.task_mark, distance: Math.hypot(e.x - p.x, (e.y - p.y) * 2) }))
    .sort((a, b) => a.distance - b.distance || a.id.localeCompare(b.id));
}

/** The chosen NPC: `current` while it is in reach, else the nearest ('' with none). */
export function chooseTalkTarget(targets: readonly TalkTarget[], current: string): string {
  if (current && targets.some((t) => t.id === current)) return current;
  return targets[0]?.id ?? '';
}

/** The NPC after `current` in distance order, wrapping round. */
export function nextTalkTarget(targets: readonly TalkTarget[], current: string): string {
  if (targets.length === 0) return '';
  const at = targets.findIndex((t) => t.id === current);
  return targets[(at + 1) % targets.length].id;
}

export function TalkButton({ driver, targets, chosen, onChoose }: {
  driver: GameDriver;
  targets: readonly TalkTarget[];
  chosen: string;
  onChoose: (id: string) => void;
}) {
  const target = targets.find((t) => t.id === chosen);
  if (!target) return null;
  return (
    <div class="t-talk" data-hud="talk">
      {targets.length > 1 && (
        <button
          type="button"
          class="t-talk-next"
          data-action="talk-next"
          aria-label="切换对话对象"
          onPointerDown={(e) => {
            e.preventDefault();
            onChoose(nextTalkTarget(targets, chosen));
          }}
        >
          ⇄
        </button>
      )}
      <button
        type="button"
        class="t-talk-btn"
        data-action="talk"
        data-talk-target={target.id}
        onPointerDown={(e) => {
          e.preventDefault();
          driver.act((f) => f.tap_entity(target.id));
        }}
      >
        <b>对话</b>
        <small>{target.mark}{target.name}</small>
      </button>
    </div>
  );
}
