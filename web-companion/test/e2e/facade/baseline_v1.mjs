// The v1 baseline ("before") of the facade-tier gate: the same server setup
// and scenarios as facade_tier.test.mjs, driven through a v1 mobile facade
// build (the 0.8.14 Android APK's WASM, `XLQY_E2E_FACADE`) with the v1 HUD
// call patterns: the joystick re-aims `walk_to_pos(player + dir·(320, 220))`
// every 420 ms, skills go straight to `use_skill`. Reports only; run it with
//   XLQY_E2E_SCRIPT=test/e2e/facade/baseline_v1.mjs XLQY_E2E_FACADE=<v1 dir> pnpm run e2e:facade
import { readFileSync } from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { performance } from 'node:perf_hooks';

import { debugPost, enter, loadFacade, sampleMotion, sleep, unionNames } from './harness.mjs';

const here = path.dirname(fileURLToPath(import.meta.url));
const web = path.resolve(here, '..', '..', '..');
const facadeDir = process.env.XLQY_E2E_FACADE;
const navDir = process.env.XLQY_E2E_NAV ?? path.join(web, 'src', 'generated', 'nav');
const latencyMs = Number(process.env.XLQY_E2E_LATENCY_MS ?? 75);
const schema = process.env.XLQY_E2E_SCHEMA;
const tokens = Object.fromEntries(
  readFileSync(process.env.XLQY_E2E_TOKENS, 'utf8').trim().split('\n').map((line) => line.split(' ')),
);
const ACTOR = '旧版甲';
const options = (latency) => ({
  url: process.env.XLQY_E2E_WS,
  c2sNames: unionNames(schema, 'AnyC2s'),
  s2cNames: unionNames(schema, 'AnyS2c'),
  navDir,
  latencyMs: latency,
});
const count = (names, name) => names.filter((entry) => entry === name).length;

const mod = await loadFacade(facadeDir);
const actor = await enter(mod, options(latencyMs), { account: 'e2eactor', token: tokens.e2eactor, character: ACTOR });
let observer = null;
for (const account of ['e2eobs0', 'e2eobs1', 'e2eobs2']) {
  for (let index = 0; index < 4 && !observer; index += 1) {
    const client = await enter(mod, options(0), { account, token: tokens[account], character: `旧观${account.slice(-1)}${index}` });
    const own = client.position();
    const at = actor.position();
    if (Math.abs(own.x - at.x) <= 400 && Math.abs(own.y - at.y) <= 300) observer = client;
    else {
      client.act((f) => f.logout());
      await sleep(800);
      client.close();
    }
  }
}
const seen = () => observer?.facade.scene_view().entities.find((entity) => entity.kind === 'player' && entity.name === ACTOR);
const gap = () => {
  const own = actor.position();
  const server = seen();
  return server ? [Math.round(own.x - server.x), Math.round(own.y - server.y)] : null;
};
const report = { latencyRttMs: 2 * latencyMs };

// 1. Joystick hold, 4 s, turning back every second (as the v2 gate).
const open = [[1, 0], [-1, 0], [0, 1], [0, -1]][0];
let lastAim = -1e9;
const stick = await sampleMotion(actor, 4_000, (elapsed) => {
  if (elapsed - lastAim < 420) return;
  lastAim = elapsed;
  const sign = Math.floor(elapsed / 1_000) % 2 === 0 ? 1 : -1;
  const p = actor.position();
  actor.act((f) => f.walk_to_pos(Math.round(p.x + sign * open[0] * 320), Math.round(p.y + sign * open[1] * 220)));
});
let sent = actor.sent(stick.t0);
report.stick = {
  moving: `${stick.moving}/${stick.samples}`,
  movingShare: Number(stick.movingShare.toFixed(2)),
  pxPerSecond: Math.round(stick.pxPerSecond),
  stands: count(sent, 'C2sStand'),
  pathRequests: count(sent, 'C2sPathRequest'),
  runs: count(sent, 'C2sRun'),
  gap: gap(),
};
await sleep(1_500);

// 2. Cast while running (the v1 HUD sends use_skill at once).
const hero = actor.position();
const map = actor.facade.view().sheet?.map || '杭州城';
await debugPost(process.env.XLQY_E2E_HTTP, `/debug/simulation/combat/showcase?map=${encodeURIComponent(map)}&name=${encodeURIComponent('山鸡')}&x=${Math.round(hero.x - 200)}&y=${Math.round(hero.y)}&count=3&reset=true`);
await sleep(1_500);
const skill = actor.facade.scene_view().quick_skills[0];
actor.act((f) => f.walk_to_pos(Math.round(hero.x + 300), Math.round(hero.y)));
await sleep(600);
let since = performance.now();
const mob = actor.facade.scene_view().entities.filter((entity) => entity.kind === 'enemy' && entity.hp > 0)[0];
if (mob) actor.act((f) => f.use_skill(skill, mob.id, mob.x, mob.y));
await sleep(2_500);
sent = actor.sent(since);
const stand = sent.indexOf('C2sStand');
const cast = sent.indexOf('C2sUseSkill');
report.castWhileRunning = { sequence: sent.join(' '), useSkillBeforeStand: cast >= 0 && (stand < 0 || cast < stand), gap: gap() };
const back = actor.position();
actor.act((f) => f.walk_to_pos(Math.round(hero.x), Math.round(hero.y)));
const walk = await sampleMotion(actor, 2_500);
report.castWhileRunning.walkAfterPx = Math.round(walk.pathPx);
report.castWhileRunning.netAfterPx = Math.round(Math.hypot(walk.end.x - back.x, walk.end.y - back.y));
report.castWhileRunning.gapAfter = gap();
report.castWhileRunning.notices = [...(actor.facade.view().play?.notices ?? [])].slice(-3);

// 3. Presses the v2 gate refuses locally: short on cost, cooling, off-bar.
await sleep(1_000);
const quick = actor.facade.scene_view().quick_skills;
since = performance.now();
actor.act((f) => f.use_skill(quick[4], '', 0, 0)); // 怒气 skill of a new 释家
await sleep(400);
actor.act((f) => f.use_skill(quick[0], '', 0, 0));
actor.act((f) => f.use_skill(quick[0], '', 0, 0));
await sleep(600);
sent = actor.sent(since);
report.refusals = { useSkillSent: count(sent, 'C2sUseSkill'), chat: [...(actor.facade.view().play?.chat ?? [])].slice(-4).map((line) => line.text ?? String(line)) };

console.log('[facade-e2e v1 baseline]', JSON.stringify(report, null, 1));
actor.close();
observer?.close();
process.exit(0);
