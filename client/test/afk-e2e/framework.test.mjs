import assert from 'node:assert/strict';
import test from 'node:test';
import { AFK_MAP_FIXTURES, TRIAL_REALM_SMOKE, scenarioById } from './catalog.mjs';
import { runAfkScenario } from './framework.mjs';
import { diffAfkState, inventoryQuantities, snapshotAfkState } from './state.mjs';

function renderState({ ascension = 3, experience = 40_000, numen = 20, kills = 0,
  running = false, targetName = '', motion = false, position = [10_080, 2_160],
  skills = [], bag = [] } = {}) {
  return {
    map_name: '试炼幻境',
    character_state: {
      name: '试炼挂机甲', level: 90, asc_class: ascension, exp: experience,
      numen, fame: 0, gold: 10_000,
    },
    player: {
      life: 50_000, life_max: 50_000,
      confirmed: position,
      server_motion: motion ? { source: 'assistant' } : null,
    },
    assistant_status_ui: {
      synchronized: true, running, phase: running ? 'combat' : 'idle', target_name: targetName,
      statistics: { kills, experience: 0, items: 0 },
    },
    skill_presentation_events: skills.map((skillId) => ({ kind: 'released', skill_id: skillId })),
    inventory_state: { bag },
  };
}

function successfulDriver() {
  let ticks = 0;
  let running = false;
  const calls = [];
  return {
    calls,
    readRender: async () => ticks < 2
      ? renderState({ running, targetName: ticks === 1 ? '神犬' : '', motion: ticks === 1,
        skills: ticks === 1 ? ['道家/符术/001'] : [] })
      : renderState({ running, targetName: '神犬', motion: true, skills: ['道家/符术/001'],
        kills: 1, experience: 41_000, numen: 22 }),
    configureAssistant: async (config) => calls.push(['configure', config]),
    startAssistant: async () => { running = true; calls.push(['start']); },
    stopAssistant: async () => { running = false; calls.push(['stop']); },
    reconnect: async () => { calls.push(['reconnect']); },
    advance: async (milliseconds) => { ticks += 1; calls.push(['advance', milliseconds]); },
    checkpoint: async (id) => `${id}.png`,
  };
}

test('inventory quantities and outcome deltas aggregate item stacks', () => {
  // Arrange
  const before = snapshotAfkState(renderState({ bag: [
    { name: '魔魄', quantity: 2 }, { name: '魔魄', quantity: 3 },
  ] }));
  const after = snapshotAfkState(renderState({ experience: 41_000, numen: 22, kills: 1, bag: [
    { name: '魔魄', quantity: 9 },
  ] }));

  // Act
  const quantities = inventoryQuantities({ bag: [{ name: '魔魄', quantity: 2 }, { name: '魔魄', quantity: 3 }] });
  const delta = diffAfkState(before, after);

  // Assert
  assert.equal(quantities.get('魔魄'), 5);
  assert.deepEqual({ experience: delta.experience, numen: delta.numen, kills: delta.kills },
    { experience: 1_000, numen: 2, kills: 1 });
  assert.equal(delta.inventory.get('魔魄'), 4);
});

test('trial realm scenario runs deterministic assistant phases and reward assertions', async () => {
  // Arrange
  const driver = successfulDriver();

  // Act
  const report = await runAfkScenario({ scenario: TRIAL_REALM_SMOKE, driver });

  // Assert
  assert.equal(report.scenarioId, TRIAL_REALM_SMOKE.id);
  assert.equal(report.simulatedMilliseconds, 200);
  assert.deepEqual(report.delta, { experience: 1_000, numen: 2, fame: 0, gold: 0, kills: 1, inventory: {} });
  assert.deepEqual(report.observations.targetNames, ['神犬']);
  assert.equal(report.observations.assistantMotion, true);
  assert.deepEqual(report.observations.presentedSkillIds, ['道家/符术/001']);
  assert.deepEqual(report.observations.releasedSkillIds, ['道家/符术/001']);
  assert.deepEqual(driver.calls.map(([name]) => name),
    ['configure', 'start', 'advance', 'advance', 'stop', 'reconnect']);
  assert.equal(report.stopped.assistant.phase, 'idle');
  assert.equal(report.reconnected.assistant.synchronized, true);
});

test('assistant movement remains observable after the transient motion event clears', async () => {
  // Arrange
  const driver = successfulDriver();
  let reads = 0;
  let running = false;
  driver.startAssistant = async () => { running = true; };
  driver.stopAssistant = async () => { running = false; };
  driver.readRender = async () => {
    reads += 1;
    if (reads === 1) return renderState({ position: [5_536, 7_312] });
    if (reads === 2) {
      return renderState({ running, targetName: '神犬', position: [5_600, 7_312] });
    }
    return renderState({ running, targetName: '神犬', position: [6_032, 7_344],
      skills: ['道家/符术/001'], kills: 1, numen: 22 });
  };

  // Act
  const report = await runAfkScenario({ scenario: TRIAL_REALM_SMOKE, driver });

  // Assert
  assert.equal(report.observations.assistantMotion, true);
  assert.deepEqual(report.observations.initialPosition, [5_536, 7_312]);
  assert.deepEqual(report.observations.finalPosition, [6_032, 7_344]);
});

test('scenario rejects a character that has not completed three ascensions', async () => {
  // Arrange
  const driver = successfulDriver();
  driver.readRender = async () => renderState({ ascension: 2 });

  // Act
  const run = runAfkScenario({ scenario: TRIAL_REALM_SMOKE, driver });

  // Assert
  await assert.rejects(run, /expected ascension >= 3, received 2/);
  assert.deepEqual(driver.calls, []);
});

test('scenario always stops the assistant after a reward timeout', async () => {
  // Arrange
  const driver = successfulDriver();
  driver.readRender = async () => renderState({ running: true, targetName: '神犬', motion: true,
    skills: ['道家/符术/001'] });
  const scenario = {
    ...TRIAL_REALM_SMOKE,
    run: { stepMilliseconds: 100, maximumSimulatedMilliseconds: 200, reconnectAfterStop: false },
  };

  // Act
  const run = runAfkScenario({ scenario, driver });

  // Assert
  await assert.rejects(run, /expected at least 1 kill/);
  assert.equal(driver.calls.at(-1)[0], 'stop');
});

test('scenario reports character death and still stops the assistant', async () => {
  // Arrange
  const driver = successfulDriver();
  let reads = 0;
  driver.readRender = async () => {
    reads += 1;
    const value = renderState({ running: reads > 1, targetName: '神犬' });
    if (reads > 1) value.player.life = 0;
    return value;
  };

  // Act
  const run = runAfkScenario({ scenario: TRIAL_REALM_SMOKE, driver });

  // Assert
  await assert.rejects(run, /character died before the AFK oracle completed/);
  assert.equal(driver.calls.at(-1)[0], 'stop');
});

test('scenario catalogue rejects unknown identifiers', () => {
  // Arrange
  const id = 'missing-map';

  // Act
  const lookup = () => scenarioById(id);

  // Assert
  assert.throws(lookup, /unknown AFK scenario: missing-map/);
});

test('map suite declares independent source targets for all three AFK maps', () => {
  // Arrange
  const expectedMaps = ['试炼幻境', '七星洞二层', '花雨洞二层'];

  // Act
  const maps = AFK_MAP_FIXTURES.map((fixture) => fixture.map);
  const targets = AFK_MAP_FIXTURES.map((fixture) => fixture.sourceTarget);

  // Assert
  assert.deepEqual(maps, expectedMaps);
  assert.deepEqual(targets, ['神犬', '暗翼蝠王', '羊头卫士']);
  assert.equal(new Set(AFK_MAP_FIXTURES.map((fixture) => fixture.account)).size, 3);
});
