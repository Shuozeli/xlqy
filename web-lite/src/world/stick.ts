// The joystick run, same constants as the PC touch pad
// (client/src/game_render/input/touch_pad): aim 192 px ahead, re-aim every
// 240 ms or on a >25° turn, run on 24 px after release.

export const STICK_REACH = 192;
export const STICK_STOP = 24;
export const STICK_REPEAT_MS = 240;
const TURN_COS = 0.906;
export const DEAD_ZONE = 0.18;

export type StickStep = { kind: 'idle' } | { kind: 'aim'; dx: number; dy: number } | { kind: 'stop'; dx: number; dy: number };

export class StickRun {
  private dir: [number, number] | null = null;
  private lastAim = 0;

  /** `v` is the unit-ish stick vector, null when released. */
  step(v: [number, number] | null, nowMs: number): StickStep {
    const length = v ? Math.hypot(v[0], v[1]) : 0;
    if (!v || length < DEAD_ZONE) {
      const last = this.dir;
      this.dir = null;
      return last ? { kind: 'stop', dx: last[0] * STICK_STOP, dy: last[1] * STICK_STOP } : { kind: 'idle' };
    }
    const unit: [number, number] = [v[0] / length, v[1] / length];
    const turned = !this.dir || this.dir[0] * unit[0] + this.dir[1] * unit[1] < TURN_COS;
    if (!turned && nowMs - this.lastAim < STICK_REPEAT_MS) return { kind: 'idle' };
    this.dir = unit;
    this.lastAim = nowMs;
    return { kind: 'aim', dx: unit[0] * STICK_REACH, dy: unit[1] * STICK_REACH };
  }
}

/** Stick knob offset -> vector clamped to unit length. */
export function stickVector(dx: number, dy: number, radius: number): [number, number] {
  const length = Math.hypot(dx, dy);
  if (length === 0) return [0, 0];
  const k = Math.min(length, radius) / length / radius;
  return [dx * k, dy * k];
}
