// Actor bookkeeping between frames: display glides, combat poses from fx,
// and which look each actor is drawn with.

import type { SceneEntityView, SceneFxView, SceneView } from '../generated/facade/xlqy_web_facade.js';
import { step, type Glide } from './motion';

export const HERO_ID = '@hero';
const ATTACK_MS = 420;
const BURST_MS = 650;

export interface Burst {
  x: number;
  y: number;
  startedMs: number;
  seed: string;
}

export class ActorState {
  private glides = new Map<string, Glide>();
  private attackUntil = new Map<string, number>();
  private seenFx = 0;
  readonly bursts: Burst[] = [];

  update(scene: SceneView, nowMs: number, dtMs: number): void {
    const live = new Set<string>([HERO_ID]);
    this.glides.set(HERO_ID, step(this.glides.get(HERO_ID), scene.player.x, scene.player.y, dtMs));
    for (const e of scene.entities) {
      live.add(e.id);
      this.glides.set(e.id, step(this.glides.get(e.id), e.x, e.y, dtMs));
    }
    for (const id of this.glides.keys()) if (!live.has(id)) this.glides.delete(id);
    this.takeFx(scene.fx, scene.entities, nowMs);
    while (this.bursts.length && nowMs - this.bursts[0].startedMs > BURST_MS) this.bursts.shift();
  }

  glide(id: string): Glide | undefined {
    return this.glides.get(id);
  }

  attacking(id: string, nowMs: number): number | null {
    const until = this.attackUntil.get(id);
    if (until === undefined || until <= nowMs) return null;
    return 1 - (until - nowMs) / ATTACK_MS;
  }

  burstProgress(burst: Burst, nowMs: number): number {
    return Math.min(1, (nowMs - burst.startedMs) / BURST_MS);
  }

  private takeFx(fx: readonly SceneFxView[], entities: readonly SceneEntityView[], nowMs: number): void {
    let newest = this.seenFx;
    for (const event of fx) {
      if (event.seq <= this.seenFx) continue;
      newest = Math.max(newest, event.seq);
      const actor = event.actor_id || HERO_ID;
      this.attackUntil.set(actor, nowMs + ATTACK_MS);
      const target = entities.find((e) => e.id === event.target_id);
      const x = target?.x ?? event.x;
      const y = target?.y ?? event.y;
      if (event.skill_id && (x || y)) this.bursts.push({ x, y: y - 40, startedMs: nowMs, seed: event.skill_id });
    }
    this.seenFx = newest;
  }
}
