import { mkdir, rm, writeFile } from 'node:fs/promises';
import { resolve } from 'node:path';
import { chromium } from 'playwright';
import { installCdpTargetFilter } from './scenario-review/cdp-target-filter.mjs';

installCdpTargetFilter();
import { waitForActorAssets } from './e2e/actor-asset-gate.mjs';
import { createClock } from './scenario-review/clock.mjs';
import { renderedFrames } from './scenario-review/browser.mjs';

const reviewUrl = process.env.XLQY_REVIEW_URL;
const wsUrl = process.env.XLQY_SCENARIO_WS_URL;
const serverBase = process.env.XLQY_SCENARIO_SERVER_HTTP_BASE;
const cdpUrl = process.env.XLQY_CDP_URL ?? 'http://127.0.0.1:9223';
const password = process.env.XLQY_PASSWORD;
if (![reviewUrl, wsUrl, serverBase, password].every(Boolean)) {
  throw new Error('resource gathering browser fixture environment is incomplete');
}

const outputDir = resolve(process.env.XLQY_BROWSER_OUTPUT
  ?? 'artifacts/resources/gathering-level-gates/latest');
const timeout = Number.parseInt(process.env.XLQY_READY_TIMEOUT_MS ?? '45000', 10);
await rm(outputDir, { recursive: true, force: true });
await mkdir(outputDir, { recursive: true });

const declaredCases = [
  {
    id: 'eligible-boundary',
    account: 'gather-eligible-account',
    character: '采集合格甲',
    characterLevel: 20,
    skillLevel: 2,
    map: '仙霞岭秘道',
    resourceName: '二级药草',
    targetId: 'npc-spawn/population/仙霞岭秘道/二级药草/0001',
    target: [9824, 8368],
    expected: { result: 1, reason: 'preparing' },
  },
  {
    id: 'player-level-too-low',
    account: 'gather-level-low-account',
    character: '人物不足乙',
    characterLevel: 19,
    skillLevel: 2,
    map: '仙霞岭秘道',
    resourceName: '二级药草',
    targetId: 'npc-spawn/population/仙霞岭秘道/二级药草/0002',
    target: [23200, 7312],
    expected: { result: 2, reason: 'player-level-too-low' },
  },
  {
    id: 'life-skill-level-too-low',
    account: 'gather-skill-level-low-account',
    character: '技能不足丙',
    characterLevel: 20,
    skillLevel: 1,
    map: '仙霞岭秘道',
    resourceName: '二级药草',
    targetId: 'npc-spawn/population/仙霞岭秘道/二级药草/0003',
    target: [10144, 1200],
    expected: { result: 2, reason: 'life-skill-level-too-low' },
  },
  {
    id: 'life-skill-not-learned',
    account: 'gather-unlearned-account',
    character: '未学采集丁',
    characterLevel: 20,
    skillLevel: null,
    map: '仙霞岭秘道',
    resourceName: '二级药草',
    targetId: 'npc-spawn/population/仙霞岭秘道/二级药草/0004',
    target: [12704, 8784],
    expected: { result: 2, reason: 'life-skill-not-learned' },
  },
  {
    id: 'lotus-source-render-and-gather',
    account: 'gather-lotus-account',
    character: '莲花采集戊',
    characterLevel: 1,
    skillLevel: 1,
    map: '杭州城',
    resourceName: '莲花',
    targetId: 'npc-spawn/population/杭州城/莲花/0001',
    target: [4704, 14800],
    expected: { result: 1, reason: 'preparing' },
  },
];
const requestedCase = process.env.XLQY_E2E_CASE;
const cases = requestedCase
  ? declaredCases.filter((testCase) => testCase.id === requestedCase)
  : declaredCases;
if (cases.length === 0) throw new Error(`unknown resource gathering case ${requestedCase}`);

const browser = await chromium.connectOverCDP(cdpUrl);
const results = [];

function playerUrl(testCase) {
  const url = new URL(reviewUrl);
  for (const [key, value] of [
    ['account', testCase.account],
    ['password', password],
    ['char', testCase.character],
    ['debug-simulation', '1'],
    ['ws-url', wsUrl],
    ['server-http-base', serverBase],
  ]) url.searchParams.set(key, value);
  return url.toString();
}

async function waitFor(page, predicate, waitMs = 4_000) {
  const startedAt = Date.now();
  while (Date.now() - startedAt < waitMs) {
    const state = await page.evaluate(() => JSON.parse(window.xlqy_render()));
    if (predicate(state)) return state;
    await new Promise((done) => setTimeout(done, 25));
  }
  return page.evaluate(() => JSON.parse(window.xlqy_render()));
}

async function resourcePointer(page, resourceName, target) {
  const observed = await page.evaluate(({ resourceName, target }) => {
    const [targetX, targetY] = target;
    const state = JSON.parse(window.xlqy_render());
    const entity = state.entities?.find((candidate) => candidate.name === resourceName
      && candidate.world_x === targetX && candidate.world_y === targetY);
    if (!entity) throw new Error(`missing ${resourceName} at ${targetX},${targetY}`);
    return { id: entity.id, x: 400 + entity.screen_x, y: 300 + entity.screen_y };
  }, { resourceName, target });
  const canvas = page.locator('#game');
  const bounds = await canvas.boundingBox();
  if (!bounds) throw new Error('game canvas has no pointer bounds');
  const scale = Math.min(bounds.width / 800, bounds.height / 600);
  return {
    canvas,
    targetId: observed.id,
    logical: { x: observed.x, y: observed.y },
    position: {
      x: (bounds.width - 800 * scale) / 2 + observed.x * scale,
      y: (bounds.height - 600 * scale) / 2 + observed.y * scale,
    },
  };
}

for (const testCase of cases) {
  const context = await browser.newContext({
    viewport: { width: 800, height: 600 },
    deviceScaleFactor: 1,
  });
  const page = await context.newPage();
  const errors = [];
  page.on('pageerror', (error) => errors.push(`pageerror: ${error}`));
  page.on('console', (message) => {
    if (message.type() === 'error' && !message.text().startsWith('Failed to load resource:')) {
      errors.push(`console: ${message.text()}`);
    }
  });
  const evidenceDir = resolve(outputDir, testCase.id);
  await mkdir(evidenceDir, { recursive: true });
  let clock;
  let before;
  let after;
  let completed = null;
  let pointer = null;
  let fatal = null;

  try {
    // Arrange: load one exact durable state, wait for the real renderer, then
    // freeze both authoritative and presentation clocks before any input.
    await page.goto(playerUrl(testCase), { waitUntil: 'domcontentloaded', timeout });
    await page.waitForFunction(({ name, resourceName, target }) => {
      try {
        const state = JSON.parse(window.xlqy_render());
        return window.xlqy_ready === true
          && state.hud?.name === name
          && state.frame_rendered === true
          && state.map?.cells_drawn > 0
          && state.player?.sprite_drawn === true
          && state.entities?.some((entity) => entity.name === resourceName
            && entity.world_x === target[0] && entity.world_y === target[1]);
      } catch { return false; }
    }, {
      name: testCase.character,
      resourceName: testCase.resourceName,
      target: testCase.target,
    }, { timeout });
    await waitForActorAssets(page, { timeout, label: `${testCase.character} resource-gathering E2E actor asset gate` });
    await page.evaluate(() => window.xlqy_debug?.(true));
    clock = createClock(page, serverBase);
    await clock.pause();
    before = await page.evaluate(() => JSON.parse(window.xlqy_render()));
    pointer = await resourcePointer(page, testCase.resourceName, testCase.target);
    await pointer.canvas.hover({ position: pointer.position });
    await renderedFrames(page);
    await page.screenshot({ path: resolve(evidenceDir, '01-arranged-hover.png'), type: 'png' });

    // Act: one real primary-button click on the resource. No console command,
    // assistant movement, direct FlatBuffer injection, or random walking.
    const sequenceBefore = before.last_action_seq;
    await pointer.canvas.click({ position: pointer.position, delay: 50 });
    await renderedFrames(page);
    after = await waitFor(page, (state) => state.last_action_seq > sequenceBefore);
    await page.screenshot({ path: resolve(evidenceDir, '02-after-click.png'), type: 'png' });

    if (testCase.expected.result === 1 && after.last_action_seq > sequenceBefore) {
      await clock.advance(5_000);
      completed = await waitFor(page, (state) =>
        state.last_action_seq > after.last_action_seq
          && [3, 4].includes(state.last_action?.result_code));
      await page.screenshot({ path: resolve(evidenceDir, '03-after-five-seconds.png'), type: 'png' });
    }
  } catch (error) {
    fatal = error.stack ?? String(error);
    errors.push(fatal);
    try {
      before ??= await page.evaluate(() => typeof window.xlqy_render === 'function'
        ? JSON.parse(window.xlqy_render()) : null);
      await page.screenshot({ path: resolve(evidenceDir, '99-failure.png'), type: 'png' });
    } catch (diagnosticError) {
      errors.push(`failure evidence: ${diagnosticError}`);
    }
  } finally {
    if (clock) await clock.resume().catch((error) => errors.push(`clock resume: ${error}`));
    await context.close();
  }

  // Assert: state identity, frozen placement, target identity and the exact
  // authoritative gate result are all independent evidence.
  const resource = before?.entities?.find((entity) => entity.name === testCase.resourceName
    && entity.world_x === testCase.target[0] && entity.world_y === testCase.target[1]);
  const accepted = testCase.expected.result === 1;
  const assertions = {
    noHarnessFailure: fatal == null,
    noBrowserErrors: errors.length === 0,
    exactCharacterStateLoaded: before?.hud?.level === testCase.characterLevel
      && before?.hud?.name === testCase.character
      && before?.hud?.map === testCase.map
      && before?.test_character?.skill_ids?.includes('生活/采集') === (testCase.skillLevel != null),
    controlledClockPaused: before?.timeline?.paused === true,
    assistantDisabled: before?.assistant_status_ui?.running !== true,
    exactResourceLoaded: resource?.name === testCase.resourceName
      && resource?.world_x === testCase.target[0]
      && resource?.world_y === testCase.target[1]
      && resource?.interaction === 'gather',
    resourceSpriteRendered: resource?.has_sprite === true
      && resource?.rendered_as === 'sprite'
      && Boolean(resource?.frame_url),
    sourceClickDistanceIsSixtyFour: resource != null
      && Math.abs(resource.screen_x) === 64
      && resource.screen_y === 0,
    oneRealPointerClickProducedDecision: after?.last_action_seq > before?.last_action_seq,
    exactGateDecision: after?.last_action?.kind_code === 3
      && after?.last_action?.result_code === testCase.expected.result
      && after?.last_action?.target_id === resource?.id
      && after?.last_action?.reason === testCase.expected.reason,
    clickDidNotMovePlayer: JSON.stringify(after?.player?.confirmed) === JSON.stringify(before?.player?.confirmed)
      && JSON.stringify(after?.player?.predicted) === JSON.stringify(before?.player?.predicted)
      && after?.player?.moving === false,
    eligibleActionCompletesAfterFiveSeconds: !accepted || (
      completed?.last_action?.kind_code === 3
      && completed?.last_action?.target_id === resource?.id
      && [3, 4].includes(completed?.last_action?.result_code)
    ),
  };
  results.push({
    id: testCase.id,
    passed: Object.values(assertions).every(Boolean),
    fixture: {
      account: testCase.account,
      character: testCase.character,
      characterLevel: testCase.characterLevel,
      gatheringSkillLevel: testCase.skillLevel,
      map: testCase.map,
      resourceName: testCase.resourceName,
      targetId: testCase.targetId,
      target: testCase.target,
    },
    pointer: pointer ? { targetId: pointer.targetId, logical: pointer.logical, driver: 'real-pointer' } : null,
    expected: testCase.expected,
    observed: {
      before: before ? {
        hud: before.hud,
        player: before.player,
        resource,
        timeline: before.timeline,
        lastActionSeq: before.last_action_seq,
      } : null,
      after: after ? {
        player: after.player,
        lastAction: after.last_action,
        lastActionSeq: after.last_action_seq,
      } : null,
      completed: completed ? {
        player: completed.player,
        lastAction: completed.last_action,
        lastActionSeq: completed.last_action_seq,
      } : null,
    },
    assertions,
    errors,
  });
}

await browser.close();
const passed = results.every((result) => result.passed);
const report = {
  schemaVersion: 1,
  suite: 'resources/gathering-level-gates',
  passed,
  resources: [
    { name: '二级药草', requiredCharacterLevel: 20, requiredGatheringSkillLevel: 2 },
    { name: '莲花', requiredCharacterLevel: 0, requiredGatheringSkillLevel: 0 },
  ],
  cases: results,
};
await writeFile(resolve(outputDir, 'report.json'), `${JSON.stringify(report, null, 2)}\n`);
process.stdout.write(`${JSON.stringify({ passed, cases: results.map(({ id, passed: ok, assertions }) => ({ id, passed: ok, assertions })) }, null, 2)}\n`);
if (!passed) process.exitCode = 1;
