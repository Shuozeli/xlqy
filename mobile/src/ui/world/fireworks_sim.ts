// 过关特效 simulation: the fireworks of one stage clear as a pure function of
// (event, elapsed ms). `planShow` lays the show out once from a tiny seeded
// PRNG (the same activity, stage and finale flag always give the same
// rockets); `visitShow` evaluates every live particle at a time in closed
// form (no stepping, no allocation), so a frame can be drawn, skipped or
// tested at any moment. Fireworks.tsx only paints what it visits.
//
// Rockets rise from the lower part of the screen with a short fading trail,
// burst into 40-80 sparks that spread radially, slow down (linear drag),
// fall slightly (gravity), twinkle in the second half of their life and
// fade out. The finale fires ~10 bigger rockets in two waves.

/** The facade's CelebrationView fields the simulation reads. */
export interface ShowEvent {
  activity: number;
  stage: number;
  finished: boolean;
  /** Show length (ms); nothing is visible at or after it. */
  duration_ms: number;
}

/** Festive colours (sprite index = palette index); the last is the rocket's warm white. */
export const PALETTE = ['#ffd34d', '#ff4d4d', '#ff9a3c', '#ff6fcf', '#4de8ff', '#6dff7a', '#fff1c9'] as const;
const SPARK_COLOURS = PALETTE.length - 1;
export const ROCKET_COLOUR = PALETTE.length - 1;

/** Particle kinds: a rocket head or trail stamp, one spark of a burst, the short glow where a rocket bursts. */
export const Kind = { Rocket: 0, Spark: 1, Flash: 2 } as const;
export type Kind = (typeof Kind)[keyof typeof Kind];

/** Receives one particle: centre and glow radius in CSS px, alpha 0..1, palette index. */
export type Visit = (kind: Kind, x: number, y: number, r: number, alpha: number, colour: number) => void;

export interface Spark {
  angle: number;
  /** Share of the burst's reach (inner sparks travel less). */
  reach: number;
  lifeMs: number;
  /** Twinkle phase (radians). */
  phase: number;
  /** Glow radius at birth (CSS px). */
  size: number;
  colour: number;
}

export interface Burst {
  launchMs: number;
  burstMs: number;
  /** Launch and burst points as fractions of the viewport (x of width, y of height). */
  fromX: number;
  fromY: number;
  x: number;
  y: number;
  colour: number;
  /** How far the sparks travel, as a fraction of min(width, height). */
  reach: number;
  sparks: Spark[];
}

export interface ShowPlan {
  durationMs: number;
  finished: boolean;
  bursts: Burst[];
}

/** Spark speed decay (1/s): sparks keep ~6 % of their speed after a second. */
const DRAG = 2.8;
/** Gravity as a fraction of min(width, height) per s². */
const GRAVITY = 0.16;
const FLASH_MS = 220;
/** Rocket trail stamps behind the head and their spacing in rise progress. */
const TRAIL_STAMPS = 6;
const TRAIL_STEP = 0.035;
/** Sparks end this long before the show so the last frame is empty. */
const TAIL_MS = 60;
/** Sparks start twinkling at this share of their life. */
const TWINKLE_FROM = 0.45;

/** A 32-bit seed from the event's layout keys. */
export function seedOf(activity: number, stage: number, finished: boolean): number {
  let h = Math.imul(activity + 1, 0x9e3779b1) ^ Math.imul(stage + 1, 0x85ebca6b) ^ (finished ? 0x27d4eb2f : 0);
  h = Math.imul(h ^ (h >>> 16), 0x7feb352d);
  h = Math.imul(h ^ (h >>> 15), 0x846ca68b);
  return (h ^ (h >>> 16)) >>> 0;
}

/** mulberry32: a tiny deterministic PRNG returning [0, 1). */
export function prng(seed: number): () => number {
  let a = seed >>> 0;
  return () => {
    a = (a + 0x6d2b79f5) >>> 0;
    let t = a;
    t = Math.imul(t ^ (t >>> 15), t | 1);
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

interface Wave {
  count: number;
  startMs: number;
  /** Launch spacing and its random extra (ms). */
  stepMs: number;
  jitterMs: number;
}

/** Rockets of one show: a stage fires 4-5, the finale two waves of 5. */
function waves(finished: boolean, rand: () => number): Wave[] {
  if (finished) {
    return [
      { count: 5, startMs: 0, stepMs: 190, jitterMs: 80 },
      { count: 5, startMs: 1_700, stepMs: 170, jitterMs: 70 },
    ];
  }
  return [{ count: rand() < 0.5 ? 4 : 5, startMs: 0, stepMs: 180, jitterMs: 80 }];
}

/** Lay out one show; deterministic in (activity, stage, finished). */
export function planShow(event: ShowEvent): ShowPlan {
  const rand = prng(seedOf(event.activity, event.stage, event.finished));
  const big = event.finished;
  const durationMs = Math.max(0, event.duration_ms);
  const bursts: Burst[] = [];
  for (const wave of waves(big, rand)) {
    // Spread launches over the width: one shuffled slot per rocket.
    const slots = Array.from({ length: wave.count }, (_, i) => i);
    for (let i = slots.length - 1; i > 0; i--) {
      const j = Math.floor(rand() * (i + 1));
      [slots[i], slots[j]] = [slots[j], slots[i]];
    }
    let colour = Math.floor(rand() * SPARK_COLOURS);
    for (let i = 0; i < wave.count; i++) {
      const launchMs = wave.startMs + i * wave.stepMs + rand() * wave.jitterMs;
      const riseMs = 520 + rand() * 180;
      const burstMs = launchMs + riseMs;
      const fromX = 0.12 + ((slots[i] + 0.2 + rand() * 0.6) / wave.count) * 0.76;
      const x = Math.min(0.92, Math.max(0.08, fromX + (rand() - 0.5) * 0.08));
      const y = (big ? 0.12 : 0.16) + rand() * 0.26;
      // Neighbouring rockets never share a colour.
      colour = (colour + 1 + Math.floor(rand() * (SPARK_COLOURS - 1))) % SPARK_COLOURS;
      const accent = rand() < 0.35 ? (colour + 3) % SPARK_COLOURS : colour;
      const count = big ? 56 + Math.floor(rand() * 25) : 40 + Math.floor(rand() * 21);
      const lifeCap = durationMs - TAIL_MS - burstMs;
      const sparks: Spark[] = [];
      for (let s = 0; s < count; s++) {
        const lifeMs = Math.min(lifeCap, (big ? 1_050 : 850) + rand() * (big ? 400 : 300));
        sparks.push({
          angle: ((s + rand() * 0.6) / count) * Math.PI * 2,
          reach: 0.55 + rand() * 0.45,
          lifeMs,
          phase: rand() * Math.PI * 2,
          size: (big ? 4.6 : 3.8) + rand() * 1.8,
          colour: s % 3 === 0 ? accent : colour,
        });
      }
      bursts.push({
        launchMs,
        burstMs,
        fromX,
        fromY: 0.96 + rand() * 0.06,
        x,
        y,
        colour,
        reach: (big ? 0.21 : 0.16) * (0.85 + rand() * 0.3),
        sparks,
      });
    }
  }
  return { durationMs, finished: big, bursts };
}

/** Ease-out cubic: rockets decelerate towards the apex. */
const rise = (u: number) => 1 - (1 - u) ** 3;

/**
 * Every live particle of `plan` at `elapsedMs`, in a `width` x `height`
 * (CSS px) viewport. Nothing before 0 or at/after the show's end.
 */
export function visitShow(plan: ShowPlan, elapsedMs: number, width: number, height: number, visit: Visit): void {
  if (!(elapsedMs >= 0) || elapsedMs >= plan.durationMs || width <= 0 || height <= 0) return;
  const unit = Math.min(width, height);
  const scale = plan.finished ? 1.25 : 1;
  for (const b of plan.bursts) {
    if (elapsedMs < b.launchMs) continue;
    if (elapsedMs < b.burstMs) {
      // Rocket: head plus a short trail along the rise path, fading back.
      const u = (elapsedMs - b.launchMs) / (b.burstMs - b.launchMs);
      for (let i = TRAIL_STAMPS; i >= 0; i--) {
        const ui = u - i * TRAIL_STEP;
        if (ui < 0) continue;
        const p = rise(ui);
        const x = (b.fromX + (b.x - b.fromX) * p) * width;
        const y = (b.fromY + (b.y - b.fromY) * p) * height;
        const fade = 1 - i / (TRAIL_STAMPS + 1);
        visit(Kind.Rocket, x, y, (i === 0 ? 5 : 3.5 * fade + 1) * scale, i === 0 ? 1 : 0.55 * fade, ROCKET_COLOUR);
      }
      continue;
    }
    const t = elapsedMs - b.burstMs;
    const cx = b.x * width;
    const cy = b.y * height;
    if (t < FLASH_MS) {
      const k = 1 - t / FLASH_MS;
      visit(Kind.Flash, cx, cy, unit * 0.1 * scale, 0.55 * k * k, b.colour);
    }
    const sec = t / 1000;
    // Closed-form motion with linear drag and gravity.
    const spread = (1 - Math.exp(-DRAG * sec)) / DRAG;
    const fall = ((GRAVITY / DRAG) * sec - (GRAVITY / (DRAG * DRAG)) * (1 - Math.exp(-DRAG * sec))) * unit;
    const speed = b.reach * DRAG * unit;
    for (const s of b.sparks) {
      if (t >= s.lifeMs) continue;
      const tau = t / s.lifeMs;
      const d = speed * s.reach * spread;
      let alpha = (1 - tau) ** 1.3;
      if (tau > TWINKLE_FROM) alpha *= 0.55 + 0.45 * Math.abs(Math.sin(t * 0.026 + s.phase));
      visit(Kind.Spark, cx + Math.cos(s.angle) * d, cy + Math.sin(s.angle) * d + fall, s.size * (1 - 0.45 * tau), alpha, s.colour);
    }
  }
}

export interface Particle {
  x: number;
  y: number;
  r: number;
  alpha: number;
  colour: number;
}

export interface ShowFrame {
  rockets: Particle[];
  sparks: Particle[];
  flashes: Particle[];
}

/** `visitShow` collected into arrays (tests and review tooling; the painter visits directly). */
export function sampleShow(plan: ShowPlan, elapsedMs: number, width: number, height: number): ShowFrame {
  const frame: ShowFrame = { rockets: [], sparks: [], flashes: [] };
  const lists = [frame.rockets, frame.sparks, frame.flashes];
  visitShow(plan, elapsedMs, width, height, (kind, x, y, r, alpha, colour) => {
    lists[kind].push({ x, y, r, alpha, colour });
  });
  return frame;
}
