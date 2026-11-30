import assert from 'node:assert/strict';
import test from 'node:test';

import { scenarios } from './monster-siege-catalog.mjs';

test('monster siege catalogue preserves the complete two-wave source contract', () => {
  // Arrange
  assert.equal(scenarios.length, 1);
  const scenario = scenarios[0];

  // Act
  const clockAdvances = scenario.steps
    .filter((step) => step.command === 'advance-clock')
    .map((step) => step.milliseconds);
  const captures = new Set(
    scenario.steps.filter((step) => step.capture).map((step) => step.capture),
  );

  // Assert
  assert.equal(scenario.id, 'monster-siege-multiplayer-source-flow');
  assert.deepEqual(clockAdvances.slice(0, 2), [61_000, 500]);
  assert.ok(clockAdvances.includes(300_000));
  assert.ok(captures.has('first-four-gate-wave'));
  assert.ok(captures.has('second-proxy-wave'));
  assert.deepEqual(scenario.expectedEntityCountsAtCaptures, [
    { label: 'first-four-gate-wave', name: '鬼兵头目', kind: 'enemy', count: 1 },
    { label: 'first-four-gate-wave', name: '鬼兵精锐', kind: 'enemy', count: 9 },
    { label: 'second-proxy-wave', name: '鬼兵头目', kind: 'enemy', count: 1 },
    { label: 'second-proxy-wave', name: '鬼兵精锐', kind: 'enemy', count: 9 },
  ]);
});

test('monster siege catalogue requires both proxy transformations and exact rewards', () => {
  // Arrange
  const scenario = scenarios[0];

  // Act
  const dialogueActors = scenario.steps
    .filter((step) => step.command === 'debug-dialogue-showcase')
    .map((step) => step.name);
  const defeated = scenario.steps
    .filter((step) => step.command === 'defeat-enemy')
    .map((step) => step.name);

  // Assert
  assert.deepEqual(dialogueActors, ['幽冥鬼王分身', '鬼王援兵']);
  assert.deepEqual(defeated, ['鬼兵头目', '鬼王分身', '鬼王刀兵']);
  assert.deepEqual(scenario.expectedRewardDeltas, [
    {
      beforeCapture: 'head-reward-before',
      afterCapture: 'head-reward-after',
      primary: { exp: 800001, numen: 1000 },
      partner: { exp: 160000, numen: 0 },
    },
    {
      beforeCapture: 'ghost-king-reward-before',
      afterCapture: 'ghost-king-reward-after',
      primary: { exp: 1000509, numen: 1001 },
      partner: { exp: 200025, numen: 0 },
    },
    {
      beforeCapture: 'knife-reward-before',
      afterCapture: 'knife-reward-after',
      primary: { exp: 500404, numen: 1001 },
      partner: { exp: 100020, numen: 0 },
    },
  ]);
  assert.ok(scenario.assertions.includes('two-player-team'));
  assert.ok(scenario.assertions.includes('expected-reward-deltas'));
});
