import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import test from 'node:test';

import {
  planMainStoryRoute,
  renderedPortalChoiceLabel,
  routeRequirementFailure,
  sourcePortalDrilldownIndex,
} from './main-story-route.mjs';

const CATALOGUE_URL = new URL('../../../data/maps/interactions/catalogue.json', import.meta.url);

const render = (gold) => ({
  character_state: { asc_class: 0, gold },
  tasks: [{ title: '杭州画舫', status: '进行中', step_index: 1 }],
});

test('杭州城到桃花岛 uses the original paid 码头船夫 choice', async () => {
  const catalogue = JSON.parse(await readFile(CATALOGUE_URL, 'utf8'));
  const route = planMainStoryRoute(catalogue, '杭州城', '桃花岛', render(550));
  assert.ok(route);
  assert.equal(route.length, 1);
  assert.equal(route[0].kind, 'npc');
  assert.equal(route[0].provider, '码头船夫');
  assert.equal(route[0].choice.index, 3);
  assert.equal(route[0].choice.label, '桃花岛');
  assert.equal(renderedPortalChoiceLabel(route[0].choice), '桃花岛 150两');
  assert.equal(route[0].requirements.gold, 150);
  assert.equal(route[0].destination.map, '桃花岛');
});

test('paid NPC transport is unavailable when current gold is insufficient', async () => {
  const catalogue = JSON.parse(await readFile(CATALOGUE_URL, 'utf8'));
  assert.equal(planMainStoryRoute(catalogue, '杭州城', '桃花岛', render(90)), null);
});

test('fewest-hops policy uses the original direct coach for long E2E routes', async () => {
  // Arrange
  const catalogue = JSON.parse(await readFile(CATALOGUE_URL, 'utf8'));

  // Act
  const route = planMainStoryRoute(
    catalogue,
    '杭州城',
    '武夷山',
    render(100_000),
    { routePolicy: 'fewest-hops' },
  );

  // Assert
  assert.ok(route);
  assert.equal(route.length, 1);
  assert.equal(route[0].kind, 'npc');
  assert.equal(route[0].provider, '驿站车夫');
  assert.equal(route[0].choice.label, '武夷山');
  assert.equal(route[0].requirements.gold, 131);
});

test('coach route drills through the source station submenu before its table', () => {
  // Arrange
  const options = ['驿站传送', '天道酬勤活动'];

  // Act
  const index = sourcePortalDrilldownIndex('驿站车夫', options);

  // Assert
  assert.equal(index, 0);
  assert.equal(sourcePortalDrilldownIndex('码头船夫', options), -1);
});

test('ambiguous source requirements fail closed', () => {
  assert.equal(routeRequirementFailure({
    ambiguous_task_requirement: ['未解析任务'],
  }, render(550)), 'ambiguous-task-requirement');
});
