// 追击: after a tap on a monster the source hero keeps attacking it until it
// dies. The server ends a basic-attack cycle when the target wanders out of
// range (距离太远), so the phone re-issues the attack (the facade walks back
// into range) whenever the target is alive but has not lost HP for a while —
// exactly what a player re-tapping the monster would do.

/** No HP change for this long: attack again. */
export const REATTACK_MS = 2500;
/** Give up on a target that has not been hurt for this long. */
export const GIVE_UP_MS = 60000;

export type PursuitStep = 'idle' | 'attack' | 'stop';

export class Pursuit {
  private target = '';
  private lastHp = -1;
  private lastAttack = 0;
  private lastHurt = 0;

  get targetId(): string {
    return this.target;
  }

  start(id: string, hp: number, nowMs: number): void {
    this.target = id;
    this.lastHp = hp;
    this.lastAttack = nowMs;
    this.lastHurt = nowMs;
  }

  stop(): void {
    this.target = '';
  }

  /** `target` is the entity now (undefined when gone); `busy` pauses (挂机, dialogue). */
  step(nowMs: number, target: { hp: number } | undefined, busy: boolean): PursuitStep {
    if (!this.target) return 'idle';
    if (!target || target.hp <= 0 || nowMs - this.lastHurt > GIVE_UP_MS) {
      this.stop();
      return 'stop';
    }
    if (target.hp !== this.lastHp) {
      this.lastHp = target.hp;
      this.lastHurt = nowMs;
      this.lastAttack = nowMs;
      return 'idle';
    }
    if (busy || nowMs - this.lastAttack < REATTACK_MS) return 'idle';
    this.lastAttack = nowMs;
    return 'attack';
  }
}
