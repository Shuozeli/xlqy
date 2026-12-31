import assert from 'node:assert/strict';
import test from 'node:test';

import { scenarios } from './daily-loop-catalog.mjs';

test('first daily loop scenario preserves the complete source contract', () => {
  // Arrange
  const scenario = scenarios.find((candidate) =>
    candidate.id === 'daily-loop-01-clear-blood-butterflies');

  // Act
  const choices = scenario.steps
    .filter((step) => step.command === 'choose-option')
    .map((step) => step.text);
  const combat = scenario.steps.find((step) =>
    step.command === 'complete-combat-objectives');

  // Assert
  assert.ok(scenario);
  assert.deepEqual(choices, [
    '开始下一步',
    '需要.',
    '清除赤血蝶',
    '愿意.',
    '开始下一步',
    '提交.',
  ]);
  assert.deepEqual(scenario.debugCombatShowcases, [
    { map: '杭州城', name: '赤血蝶', x: 17200, y: 6309, count: 30 },
  ]);
  assert.equal(combat.productionPopulation, undefined);
  assert.deepEqual(combat.route, [{ x: 17200, y: 6309 }]);
  assert.deepEqual(combat.objectives, [
    { kind: 'kill', target: '赤血蝶', progress: 30 },
  ]);
  assert.deepEqual(scenario.expectedTurnInReward, {
    gold: 40,
    exp: 450,
    numen: 0,
    fame: 0,
    items: [],
  });
  assert.ok(scenario.assertions.includes('task-cleared-after-reconnect'));
  assert.ok(!scenario.assertions.includes('task-persists-after-reconnect'));
});

test('the 钟步修 scenario fights each of its four leopards where it was placed', () => {
  // Arrange
  const scenario = scenarios.find((candidate) =>
    candidate.id === 'daily-loop-16-leopard-bandits');

  // Act
  const fights = scenario.steps
    .filter((step) => step.command === 'complete-combat-objectives')
    .map((step) => ({ name: step.name, ...step.route[0] }));
  const choices = scenario.steps
    .filter((step) => step.command === 'choose-option')
    .map((step) => step.text);

  // Assert
  const leopards = ['白豹', '黑豹', '影豹', '花斑豹'];
  assert.deepEqual(fights.map((fight) => fight.name), leopards);
  assert.deepEqual(
    fights,
    scenario.debugCombatShowcases.map(({ name, x, y }) => ({ name, x, y })),
  );
  assert.deepEqual(choices, ['开始下一步', '需要.', '豹众为寇', '接受', '开始下一步', '提交.']);
  assert.deepEqual(
    scenario.expectedObjectives,
    leopards.map((target) => ({ kind: 'kill', target, required: 4 })),
  );
  assert.deepEqual(scenario.expectedTurnInReward, {
    gold: 700,
    exp: 47_250,
    numen: 0,
    fame: 0,
    items: [],
  });
});

test('shared daily loop scenario earns the tenth completion before reward and next-day reset', () => {
  // Arrange
  const scenario = scenarios.find((candidate) =>
    candidate.id === 'daily-loop-shared-limit-special-reset');

  // Act
  const choices = scenario.steps
    .filter((step) => step.command === 'choose-option')
    .map((step) => step.text);
  const clockSteps = scenario.steps.filter((step) =>
    step.command === 'advance-clock' || step.command === 'set-unix-ms');

  // Assert
  assert.equal(scenario.expectedTaskId, '犬妖为祸');
  assert.equal(scenario.objectiveReachedCapture, 'shared-limit-tenth-ready');
  assert.deepEqual(scenario.expectedTurnInReward, {
    gold: 0,
    exp: 100_000,
    numen: 0,
    fame: 0,
    items: [{ name: '强化宝石', quantity: 2 }],
  });
  assert.equal(
    choices.filter((choice) => choice === '我是来领取每天10次的特殊奖励').length,
    2,
    'the browser must prove both the exact tenth claim and duplicate rejection',
  );
  assert.equal(
    choices.filter((choice) => choice === '犬妖为祸').length,
    2,
    'the same original task must be accepted before and after calendar reset',
  );
  assert.deepEqual(clockSteps, [
    { command: 'advance-clock', milliseconds: 60_000 },
    { command: 'set-unix-ms', unixMs: 1_788_451_200_000 },
    { command: 'advance-clock', milliseconds: 60_000 },
  ]);
  assert.ok(scenario.assertions.includes('expected-dialogues-at-captures'));
  assert.ok(scenario.assertions.includes('expected-chat-at-captures'));
});
