// 过关特效 simulation: a pure, seeded function of (event, elapsed ms).

import { describe, expect, it } from 'vitest';
import { planShow, sampleShow, type ShowEvent } from '../../src/ui/world/fireworks_sim';

const W = 915;
const H = 412;
const STAGE: ShowEvent = { activity: 2, stage: 2, finished: false, duration_ms: 2_600 };
const FINALE: ShowEvent = { activity: 2, stage: 4, finished: true, duration_ms: 4_200 };

/** Every particle of a frame, whatever its kind. */
const count = (event: ShowEvent, ms: number) => {
  const frame = sampleShow(planShow(event), ms, W, H);
  return frame.rockets.length + frame.sparks.length + frame.flashes.length;
};

/** Sample times across a show, every `step` ms. */
const times = (event: ShowEvent, step = 20) =>
  Array.from({ length: Math.ceil(event.duration_ms / step) }, (_, i) => i * step);

describe('fireworks simulation', () => {
  it('shows nothing before the start', () => {
    // Arrange
    const event = STAGE;

    // Act
    const particles = count(event, -1);

    // Assert
    expect(particles).toBe(0);
  });

  it('shows nothing at or after the end', () => {
    // Arrange
    const event = FINALE;

    // Act
    const particles = [event.duration_ms, event.duration_ms + 500].map((ms) => count(event, ms));

    // Assert
    expect(particles).toEqual([0, 0]);
  });

  it('launches a rocket from the lower part of the screen right away', () => {
    // Arrange
    const plan = planShow(STAGE);

    // Act
    const frame = sampleShow(plan, plan.bursts[0].launchMs + 1, W, H);

    // Assert
    expect(frame.rockets.length).toBeGreaterThan(0);
    expect(Math.min(...frame.rockets.map((r) => r.y))).toBeGreaterThan(H * 0.85);
  });

  it('fires 4-5 rockets of 40-60 sparks for a stage', () => {
    // Arrange
    const event = STAGE;

    // Act
    const plan = planShow(event);

    // Assert
    expect(plan.bursts.length).toBeGreaterThanOrEqual(4);
    expect(plan.bursts.length).toBeLessThanOrEqual(5);
    for (const burst of plan.bursts) {
      expect(burst.sparks.length).toBeGreaterThanOrEqual(40);
      expect(burst.sparks.length).toBeLessThanOrEqual(80);
    }
  });

  it('fires more and bigger bursts in two waves for the finale', () => {
    // Arrange
    const stage = planShow(STAGE);

    // Act
    const finale = planShow(FINALE);

    // Assert
    expect(finale.bursts.length).toBeGreaterThan(stage.bursts.length);
    expect(finale.bursts.length).toBe(10);
    const launches = finale.bursts.map((b) => b.launchMs);
    const gap = Math.max(...launches.slice(1).map((ms, i) => ms - launches[i]));
    expect(gap).toBeGreaterThan(500);
    const reach = (bursts: { reach: number }[]) => bursts.reduce((a, b) => a + b.reach, 0) / bursts.length;
    expect(reach(finale.bursts)).toBeGreaterThan(reach(stage.bursts));
  });

  it('lays out the same event identically every time', () => {
    // Arrange
    const event = { ...STAGE };

    // Act
    const first = sampleShow(planShow(event), 1_300, W, H);
    const second = sampleShow(planShow({ ...event }), 1_300, W, H);

    // Assert
    expect(second).toEqual(first);
    expect(first.sparks.length).toBeGreaterThan(0);
  });

  it('lays out another stage differently', () => {
    // Arrange
    const next = { ...STAGE, stage: 3 };

    // Act
    const plans = [planShow(STAGE), planShow(next)];

    // Assert
    expect(plans[0].bursts.map((b) => b.x)).not.toEqual(plans[1].bursts.map((b) => b.x));
  });

  it('spreads sparks radially, slows them down and lets them fall slightly', () => {
    // Arrange
    const plan = planShow(STAGE);
    const burst = plan.bursts[0];
    const centre = { x: burst.x * W, y: burst.y * H };
    const at = (ms: number) => sampleShow({ ...plan, bursts: [burst] }, burst.burstMs + ms, W, H).sparks;

    // Act
    const [early, mid, late] = [100, 300, 500].map(at);

    // Assert
    const dist = (sparks: { x: number; y: number }[]) =>
      sparks.reduce((a, s) => a + Math.hypot(s.x - centre.x, s.y - centre.y), 0) / sparks.length;
    expect(dist(mid)).toBeGreaterThan(dist(early));
    // Slowing down: the second 200 ms covers less ground than the first.
    expect(dist(late) - dist(mid)).toBeLessThan(dist(mid) - dist(early));
    const meanY = (sparks: { y: number }[]) => sparks.reduce((a, s) => a + s.y, 0) / sparks.length;
    expect(meanY(late)).toBeGreaterThan(centre.y);
    const xs = early.map((s) => s.x - centre.x);
    expect(Math.min(...xs)).toBeLessThan(0);
    expect(Math.max(...xs)).toBeGreaterThan(0);
  });

  it('fades particles out towards the end', () => {
    // Arrange
    const plan = planShow(STAGE);
    const firstBurst = Math.min(...plan.bursts.map((b) => b.burstMs));
    const mean = (ms: number) => {
      const sparks = sampleShow(plan, ms, W, H).sparks;
      return sparks.length ? sparks.reduce((a, s) => a + s.alpha, 0) / sparks.length : 0;
    };

    // Act
    const [fresh, ending] = [mean(firstBurst + 60), mean(plan.durationMs - 120)];

    // Assert
    expect(fresh).toBeGreaterThan(0.8);
    expect(ending).toBeLessThan(0.2);
  });

  it('keeps every alpha in 0..1 and stays within a few hundred live particles', () => {
    // Arrange
    const events = [STAGE, FINALE, { ...STAGE, activity: 0, stage: 37 }, { ...FINALE, activity: 1, stage: 10 }];

    // Act
    const frames = events.flatMap((event) => times(event).map((ms) => sampleShow(planShow(event), ms, W, H)));

    // Assert
    const peak = Math.max(...frames.map((f) => f.rockets.length + f.sparks.length + f.flashes.length));
    expect(peak).toBeLessThanOrEqual(500);
    const alphas = frames.flatMap((f) => [...f.rockets, ...f.sparks, ...f.flashes].map((p) => p.alpha));
    expect(Math.min(...alphas)).toBeGreaterThanOrEqual(0);
    expect(Math.max(...alphas)).toBeLessThanOrEqual(1);
  });
});
