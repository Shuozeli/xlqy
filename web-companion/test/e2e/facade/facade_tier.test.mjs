// Facade-tier E2E gate of the touch API v2 (android redesign §6.7 tier 1).
// Run through run.sh, which starts the real server on a throwaway Redis
// and seeds resume-token accounts. The actor runs over an added one-way
// latency (default 75 ms, 150 ms RTT); an observer client sees the actor
// as other players do, i.e. the server's own position.
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { readFileSync } from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { performance } from 'node:perf_hooks';
import { after, before, test } from 'node:test';

import { debugPost, enter, loadFacade, sampleMotion, sleep, unionNames } from './harness.mjs';

const here = path.dirname(fileURLToPath(import.meta.url));
const web = path.resolve(here, '..', '..', '..');
const facadeDir = process.env.XLQY_E2E_FACADE ?? path.join(web, 'src', 'generated', 'facade');
const navDir = process.env.XLQY_E2E_NAV ?? path.join(web, 'src', 'generated', 'nav');
const latencyMs = Number(process.env.XLQY_E2E_LATENCY_MS ?? 75);
const schema = process.env.XLQY_E2E_SCHEMA;
const tokens = Object.fromEntries(
  readFileSync(process.env.XLQY_E2E_TOKENS, 'utf8').trim().split('\n').map((line) => line.split(' ')),
);
const ACTOR = '触屏甲';
/** Accounts the observer may be created on (four characters each). */
const OBSERVER_ACCOUNTS = ['e2eobs0', 'e2eobs1', 'e2eobs2'];
/** One source cell: 64 x 32 world px. */
const CELL = { x: 64, y: 32 };

let mod;
let actor;
let observer;
const report = {};

const options = (latency) => ({
  url: process.env.XLQY_E2E_WS,
  c2sNames: unionNames(schema, 'AnyC2s'),
  s2cNames: unionNames(schema, 'AnyS2c'),
  navDir,
  latencyMs: latency,
});

const count = (names, name) => names.filter((entry) => entry === name).length;

/** The aim reach of 16 stick directions (22.5° apart, 0 = east, y down). */
function reaches(client) {
  const hero = client.combat();
  return Array.from({ length: 16 }, (_, index) => {
    const angle = (index / 16) * Math.PI * 2;
    const direction = [Math.cos(angle), Math.sin(angle)];
    const aim = client.facade.stick_aim(direction[0], direction[1]);
    const reach = aim ? Math.hypot(aim[0] - hero.x, aim[1] - hero.y) : 0;
    return { index, direction, aim, reach };
  });
}

/** The server's view of the actor (another player's client). */
function seenByObserver() {
  return observer.combat().actors.find((entity) => entity.kind === 'player' && entity.name === ACTOR);
}

/**
 * New characters start at one of four random town points
 * (`SOURCE_CREATION_SPAWNS`): create observers until one starts in sight
 * of the actor.
 */
async function observerNear(at) {
  for (const account of OBSERVER_ACCOUNTS) {
    for (let index = 0; index < 4; index += 1) {
      const client = await enter(mod, options(0), {
        account,
        token: tokens[account],
        character: `观察${account.slice(-1)}${index}`,
      });
      const own = client.combat();
      if (Math.abs(own.x - at.x) <= 400 && Math.abs(own.y - at.y) <= 300) return client;
      client.act((f) => f.logout());
      await sleep(800);
      client.close();
      await sleep(300);
    }
  }
  throw new Error(`no observer started near ${at.x},${at.y}`);
}

/** 山鸡 from the debug-simulation combat showcase, around (`x`, `y`). */
async function spawnMonsters(x, y) {
  const map = actor.facade.view().sheet?.map || '杭州城';
  const route = `/debug/simulation/combat/showcase?map=${encodeURIComponent(map)}&name=${encodeURIComponent('山鸡')}&x=${Math.round(x)}&y=${Math.round(y)}&count=3&reset=true`;
  assert.match(await debugPost(process.env.XLQY_E2E_HTTP, route), /^2\d\d$/);
  await actor.until((f) => f.combat_view().actors.some((entity) => entity.tap === 'attack'), 5_000, 'monsters');
}

/** Plain fields of a combat view for the report. */
function pick(view) {
  return { x: view.x, y: view.y, moving: view.moving, queued: view.queued_skill, touch: view.touch_owned };
}

async function settle(client) {
  await client.until((f) => !f.combat_view().moving, 5_000, 'stand');
  await sleep(600);
}

before(async () => {
  mod = await loadFacade(facadeDir);
  actor = await enter(mod, options(latencyMs), { account: 'e2eactor', token: tokens.e2eactor, character: ACTOR });
  observer = await observerNear(actor.combat());
  await actor.until(() => seenByObserver(), 10_000, 'observer sees the actor');
});

after(() => {
  console.log(`[facade-e2e] latency ${2 * latencyMs} ms RTT`, JSON.stringify(report, null, 1));
  actor?.close();
  observer?.close();
});

test('a held stick keeps moving at 150 ms RTT with no Stand between aims', async () => {
  // Arrange: the most open direction from the spawn point.
  const open = reaches(actor).sort((a, b) => b.reach - a.reach)[0];
  assert.ok(open.reach >= 300, `no open direction: ${open.reach}`);
  const [dx, dy] = open.direction;

  // Act: hold it 4 s, turning back every second (always over open ground).
  const stats = await sampleMotion(actor, 4_000, (elapsed) => {
    const sign = Math.floor(elapsed / 1_000) % 2 === 0 ? 1 : -1;
    actor.act((f) => f.stick(sign * dx, sign * dy, Date.now()));
  });
  const sent = actor.sent(stats.t0);
  actor.act((f) => f.stick_release());
  await settle(actor);

  // Assert
  report.stick = { ...stats, start: undefined, end: undefined, runs: count(sent, 'C2sRun'), stands: count(sent, 'C2sStand'), pathRequests: count(sent, 'C2sPathRequest') };
  assert.ok(stats.movingShare >= 0.9, `moving ${stats.moving}/${stats.samples}`);
  assert.equal(count(sent, 'C2sStand'), 0, sent.join(' '));
  assert.ok(count(sent, 'C2sRun') >= 4, sent.join(' '));
  const own = actor.combat();
  const server = seenByObserver();
  assert.ok(Math.abs(own.x - server.x) <= CELL.x && Math.abs(own.y - server.y) <= CELL.y, `own ${own.x},${own.y} server ${server.x},${server.y}`);
});

/**
 * Hold the stick along `direction` until a wall comes within the stick's
 * reach (or `ms` pass): the wall's aim point and where the hero was then.
 */
async function walkUntilWall(direction, ms) {
  const t0 = Date.now();
  while (Date.now() - t0 < ms) {
    actor.act((f) => f.stick(direction[0], direction[1], Date.now()));
    const hero = actor.combat();
    const aim = actor.facade.stick_aim(direction[0], direction[1]);
    const reach = aim ? Math.hypot(aim[0] - hero.x, aim[1] - hero.y) : 0;
    if (aim && reach >= 80 && reach < 280) return { aim, reach, from: hero };
    await sleep(50);
  }
  return null;
}

test('a stick pushed toward a wall walks to the reachable point', async () => {
  // Arrange: walk until a wall is inside the stick's 320 px reach (the
  // four start points differ; most have one nearby in some direction).
  const order = reaches(actor).sort((a, b) => a.reach - b.reach).map((entry) => entry.direction);
  let wall = null;
  for (const direction of order.slice(0, 4)) {
    wall = await walkUntilWall(direction, 4_000);
    if (wall) {
      wall.direction = direction;
      break;
    }
  }
  assert.ok(wall, 'no wall found within 4 s in four directions');
  const since = performance.now();
  let closest = Infinity;
  let ahead = Infinity;

  // Act: keep pushing into it.
  const stats = await sampleMotion(actor, 3_000, () => {
    actor.act((f) => f.stick(wall.direction[0], wall.direction[1], Date.now()));
    const now = actor.combat();
    closest = Math.min(closest, Math.hypot(now.x - wall.aim[0], now.y - wall.aim[1]));
    // The walkable run still ahead along the push (0 when at the wall).
    const aim = actor.facade.stick_aim(wall.direction[0], wall.direction[1]);
    ahead = Math.min(ahead, aim ? Math.hypot(aim[0] - now.x, aim[1] - now.y) : 0);
  });
  actor.act((f) => f.stick_release());
  await settle(actor);

  // Assert: it went up to the wall (nothing walkable left ahead along the
  // push) instead of standing still or "无法到达".
  const end = actor.combat();
  const notices = [...end.notices].filter((notice) => notice.reason === 'no-path');
  const walked = Math.hypot(end.x - wall.from.x, end.y - wall.from.y);
  report.blocked = { reach: Math.round(wall.reach), walked: Math.round(walked), closestToFirstAim: Math.round(closest), aheadAtWall: Math.round(ahead), stands: count(actor.sent(since), 'C2sStand'), movingShare: stats.movingShare };
  assert.ok(walked >= 0.6 * wall.reach, `walked ${walked} of ${wall.reach}`);
  // Source paths end on cell centres: the hero stands in the last open
  // cell before the wall, so less than one cell (diagonal) is left ahead.
  assert.ok(ahead < Math.hypot(CELL.x, CELL.y), `${ahead} px still walkable ahead`);
  assert.equal(notices.length, 0);
  const server = seenByObserver();
  assert.ok(server, 'the observer still sees the actor');
  assert.ok(Math.abs(end.x - server.x) <= CELL.x && Math.abs(end.y - server.y) <= CELL.y, `own ${end.x},${end.y} server ${server.x},${server.y}`);
});

test('a cast while running sends no UseSkill until the hero stands, and stays in step', async () => {
  // Arrange: monsters toward the open side, the hero running the other way.
  const open = reaches(actor).sort((a, b) => b.reach - a.reach);
  const [mx, my] = open[0].direction;
  const hero = actor.combat();
  await spawnMonsters(hero.x + mx * 200, hero.y + my * 100);
  const slot = actor.combat().slots.find((entry) => entry.skill_id && entry.offensive && entry.refusal === '');
  assert.ok(slot, 'a castable offensive quick-bar skill');
  const run = open.find((entry) => entry.direction[0] * mx + entry.direction[1] * my < -0.7) ?? open[1];
  actor.act((f) => f.tap_world(hero.x + run.direction[0] * 300, hero.y + run.direction[1] * 300));
  await actor.until((f) => f.combat_view().moving, 3_000, 'running');
  await sleep(400);
  const since = performance.now();

  // Act
  const press = actor.act((f) => f.press_skill(slot.slot));
  report.castWhileRunning = { outcome: press.outcome, refusal: press.refusal };
  try {
    await actor.until(() => actor.sent(since).includes('C2sUseSkill'), 4_000, 'the queued cast');
  } catch (error) {
    report.castWhileRunning.sent = actor.sent(since).join(' ');
    report.castWhileRunning.notices = [...actor.combat().notices].map((n) => `${n.reason}:${n.text}`);
    report.castWhileRunning.hero = { ...pick(actor.combat()) };
    throw error;
  }
  await sleep(2_000);

  // Assert: the stand (and its stop point) went first, then one cast.
  const sent = actor.sent(since);
  report.castWhileRunning.sequence = sent.join(' ');
  assert.equal(press.outcome, mod.PressOutcome.Queued);
  const stand = sent.indexOf('C2sStand');
  assert.ok(stand >= 0 && stand < sent.indexOf('C2sUseSkill'), sent.join(' '));
  assert.equal(count(sent, 'C2sUseSkill'), 1);
  const own = actor.combat();
  const server = seenByObserver();
  report.castWhileRunning.gap = [Math.round(own.x - server.x), Math.round(own.y - server.y)];
  assert.ok(Math.abs(own.x - server.x) <= CELL.x && Math.abs(own.y - server.y) <= CELL.y, `own ${own.x},${own.y} server ${server.x},${server.y}`);

  // And the hero walks again afterwards (no freeze at the leash).
  const back = actor.combat();
  actor.act((f) => f.tap_world(hero.x, hero.y));
  const walk = await sampleMotion(actor, 2_500);
  await settle(actor);
  const after = actor.combat();
  const seen = seenByObserver();
  report.castWhileRunning.walkAfterPx = Math.round(walk.pathPx);
  assert.ok(Math.hypot(after.x - back.x, after.y - back.y) >= 100, `walked ${walk.pathPx}`);
  assert.ok(Math.abs(after.x - seen.x) <= CELL.x && Math.abs(after.y - seen.y) <= CELL.y);
});

test('presses off the quick bar, cooling down or short on cost are refused locally', async () => {
  // Arrange
  await settle(actor);
  const slots = () => actor.combat().slots;
  const short = slots().find((entry) => entry.refusal === 'insufficient-resources');
  const ready = slots().find((entry) => entry.skill_id && entry.offensive && entry.refusal === '' && entry.cooldown_total_ms > 0);
  assert.ok(short && ready, 'a short and a ready quick-bar skill');

  // Act 1: short on cost.
  let since = performance.now();
  const shortPress = actor.act((f) => f.press_skill(short.slot));
  await sleep(400);
  const shortSent = actor.sent(since);

  // Act 2: cooling down (after one accepted cast at a monster in reach).
  const at = actor.combat();
  await spawnMonsters(at.x + 120, at.y);
  const first = actor.act((f) => f.press_skill(ready.slot));
  report.refusals = { firstCast: [first.outcome, first.refusal, first.text] };
  try {
    await actor.until(() => slots()[ready.slot].cooldown_ms > 0, 4_000, 'cooldown pushed');
  } catch (error) {
    report.refusals.notices = [...actor.combat().notices].map((n) => `${n.reason}:${n.text}`);
    throw error;
  }
  since = performance.now();
  const coolingPress = actor.act((f) => f.press_skill(ready.slot));
  await sleep(400);
  const coolingSent = actor.sent(since);

  // Act 3: off the quick bar. Binding F2's skill to F1 displaces F1's skill
  // (now learned but unbound) and empties F2 (source assign rule).
  const [bound, second] = slots();
  assert.ok(actor.act((f) => f.quick_bar_assign(second.skill_id, 0)));
  await actor.until(() => slots()[0].skill_id === second.skill_id && slots()[1].skill_id === '', 4_000, 'quick bar update');
  since = performance.now();
  const emptyPress = actor.act((f) => f.press_skill(1));
  actor.act((f) => f.use_skill(bound.skill_id, '', 0, 0));
  await sleep(400);
  const offBarSent = actor.sent(since);
  const reasons = [...actor.combat().notices].slice(-2).map((notice) => notice.reason);

  // Assert
  report.refusals = {
    ...report.refusals,
    short: shortPress.refusal,
    cooling: coolingPress.refusal,
    empty: emptyPress.refusal,
    offBar: reasons.at(-1),
    sent: [shortSent, coolingSent, offBarSent].map((names) => count(names, 'C2sUseSkill')),
  };
  assert.equal(shortPress.outcome, mod.PressOutcome.Refused);
  assert.equal(shortPress.refusal, 'insufficient-resources');
  assert.equal(coolingPress.refusal, 'cooldown');
  assert.equal(emptyPress.refusal, 'empty-slot');
  assert.equal(reasons.at(-1), 'not-on-quick-bar');
  for (const names of [shortSent, coolingSent, offBarSent]) assert.equal(count(names, 'C2sUseSkill'), 0, names.join(' '));
});

test('the scene projection draws the real map frame, the hero and the actors', async () => {
  // Arrange: the page fetches the map frame the scene names.
  const scene = actor.facade.scene_view();
  const asset = scene.player.map_fbs_asset;
  assert.match(asset, /^static\/maps\/[0-9a-f]+\.fbs$/);
  const frame = readFileSync(path.join(web, '..', 'assets', 'maps', path.basename(asset)));

  // Act
  actor.act((f) => f.on_map_resource(frame));
  const map = actor.facade.map_scene();
  const drawn = actor.facade.scene_view();
  const hero = actor.combat();

  // Assert
  report.scene = {
    map: map?.map,
    tiles: map?.tile_names.length,
    sceneObjects: map?.scene_objects.length,
    entities: drawn.entities.length,
    sheets: drawn.entities.filter((entity) => entity.orig_sheet).length,
  };
  assert.ok(map && map.tile_cols > 0 && map.tile_indices.length === map.tile_cols * map.tile_rows);
  assert.ok(map.scene_objects.length > 0 && map.scene_objects.every((object) => object.sprite));
  assert.deepEqual([drawn.player.x, drawn.player.y], [Math.round(hero.x), Math.round(hero.y)]);
  const other = drawn.entities.find((entity) => entity.kind === 'player');
  assert.ok(other, 'the observer is drawn');
  assert.ok(drawn.entities.some((entity) => entity.tap === 'attack' && entity.orig_sheet.startsWith('static/')));
});

/** Rewrite the saved position of `account`'s `character` in the throwaway Redis. */
function moveSavedCharacter(account, character, x, y) {
  const port = process.env.XLQY_E2E_REDIS_PORT;
  const key = `xlqy3:char:${account}:${character}`;
  const redis = (...args) => execFileSync('redis-cli', ['-p', port, ...args], { encoding: 'utf8' });
  const record = JSON.parse(redis('HGET', key, 'data'));
  record.player.x = x;
  record.player.y = y;
  redis('HSET', key, 'data', JSON.stringify(record));
}

test('a character saved at the blocked 杭州城 fallback logs in where it can walk', async () => {
  // Arrange: (6500,8400) is the 杭州城 fallback / 回城复活 point and a wall
  // cell. The server used to repair it to (6496,8432), a pocket whose only
  // exit is 铁铺掌柜's cell, where no stick or tap could move the hero.
  const character = '回城测试';
  const first = await enter(mod, options(0), { account: 'e2ereloc', token: tokens.e2ereloc, character });
  first.close();
  await sleep(1_500);
  moveSavedCharacter('e2ereloc', character, 6_500, 8_400);
  const client = await enter(mod, options(0), { account: 'e2ereloc', token: tokens.e2ereloc, character });
  try {
    const placed = client.combat();
    // Act: push the stick toward the most open direction for 2 s.
    const open = reaches(client).sort((a, b) => b.reach - a.reach)[0];
    const motion = await sampleMotion(client, 2_000, () => client.act((f) => f.stick(open.direction[0], open.direction[1], Date.now())));
    client.act((f) => f.stick_release());
    await settle(client);
    const after = client.combat();

    // Assert: placed outside the pocket, and the hero walks.
    report.relocation = { placed: [placed.x, placed.y], reach: open.reach, moved: Math.round(Math.hypot(after.x - placed.x, after.y - placed.y)), movingShare: motion.movingShare };
    assert.notDeepEqual([placed.x, placed.y], [6_496, 8_432]);
    assert.ok(open.reach >= 128, `no open direction from ${placed.x},${placed.y}`);
    assert.ok(Math.hypot(after.x - placed.x, after.y - placed.y) >= 128, JSON.stringify(report.relocation));
  } finally {
    client.close();
  }
});
