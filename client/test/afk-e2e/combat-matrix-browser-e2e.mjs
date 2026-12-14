import { execFileSync } from 'node:child_process';
import { mkdir, rm, writeFile } from 'node:fs/promises';
import { resolve } from 'node:path';
import { chromium } from 'playwright';
import { installCdpTargetFilter } from '../scenario-review/cdp-target-filter.mjs';

installCdpTargetFilter();
import { waitForActorAssets } from '../e2e/actor-asset-gate.mjs';
import { createClock } from '../scenario-review/clock.mjs';
import { renderedFrames } from '../scenario-review/browser.mjs';
import {
  AFK_COMBAT_MONSTERS,
  PET_COMBAT_CASES,
  buildAfkCombatMatrix,
  castsAllowed,
  loadOffensiveSkillMatrix,
} from './combat-matrix.mjs';

const required = [
  'XLQY_REVIEW_URL', 'XLQY_SCENARIO_WS_URL', 'XLQY_SCENARIO_SERVER_HTTP_BASE',
  'XLQY_BROWSER_OUTPUT', 'XLQY_PASSWORD',
];
for (const name of required) if (!process.env[name]) throw new Error(`missing ${name}`);
const cdpUrl = process.env.XLQY_CDP_URL ?? 'http://127.0.0.1:9223';
if (!/^http:\/\/127\.0\.0\.1:\d+\/?$/.test(cdpUrl)) throw new Error(`CDP must remain loopback-only: ${cdpUrl}`);

const identities = {
  '试炼幻境': { account: 'afk-trial-account', character: '试炼挂机甲' },
  '七星洞二层': { account: 'afk-qixing-account', character: '七星挂机甲' },
  '花雨洞二层': { account: 'afk-huayu-account', character: '花雨挂机甲' },
};
const timeout = Number.parseInt(process.env.XLQY_READY_TIMEOUT_MS ?? '90000', 10);
const output = resolve(process.env.XLQY_BROWSER_OUTPUT);
const frames = resolve(output, 'frames');
await rm(output, { recursive: true, force: true });
await mkdir(frames, { recursive: true });

function playerUrl(map) {
  const identity = identities[map];
  const url = new URL(process.env.XLQY_REVIEW_URL);
  url.searchParams.set('asset-base', process.env.XLQY_REVIEW_URL.replace(/\/$/, ''));
  url.searchParams.set('account', identity.account);
  url.searchParams.set('password', process.env.XLQY_PASSWORD);
  url.searchParams.set('char', identity.character);
  url.searchParams.set('debug-simulation', '1');
  url.searchParams.set('ws-url', process.env.XLQY_SCENARIO_WS_URL);
  url.searchParams.set('server-http-base', process.env.XLQY_SCENARIO_SERVER_HTTP_BASE);
  return url.toString();
}

function pwright(...args) {
  return execFileSync('pwright', ['--cdp', cdpUrl, ...args], {
    cwd: output, encoding: 'utf8', stdio: ['ignore', 'pipe', 'pipe'],
  });
}

const firstMap = AFK_COMBAT_MONSTERS[0].map;
pwright('open', playerUrl(firstMap));
const browser = await chromium.connectOverCDP(cdpUrl);
const pages = browser.contexts().flatMap((context) => context.pages());
const page = pages.find((candidate) => candidate.url() === playerUrl(firstMap)) ?? pages.at(-1);
if (!page) throw new Error('Pwright did not open the combat matrix page');
await page.bringToFront();
await page.setViewportSize({ width: 800, height: 600 });

const errors = [];
const abortedRequests = [];
page.on('pageerror', (error) => errors.push(`pageerror: ${error}`));
page.on('requestfailed', (request) => {
  const message = `request failed: ${request.url()}: ${request.failure()?.errorText}`;
  if (request.failure()?.errorText === 'net::ERR_ABORTED') abortedRequests.push(message);
  else errors.push(message);
});
page.on('response', (response) => {
  if (response.status() >= 400 && new URL(response.url()).pathname !== '/favicon.ico') {
    errors.push(`http ${response.status()}: ${response.url()}`);
  }
});

const render = () => page.evaluate(() => JSON.parse(window.xlqy_render()));
const command = async (value) => {
  await page.evaluate((text) => window.xlqy_cmd(text), value);
  await renderedFrames(page);
};
async function waitRender(label, predicate, clock, maximumMs = timeout) {
  const deadline = Date.now() + maximumMs;
  let last = null;
  while (Date.now() < deadline) {
    last = await render();
    if (predicate(last)) return last;
    await clock.advanceClients();
  }
  throw new Error(`${label} timed out: ${JSON.stringify(last)}`);
}

async function waitReady(map) {
  await page.waitForFunction(({ map: expectedMap, character }) => {
    try {
      const value = JSON.parse(window.xlqy_render());
      return window.xlqy_ready === true
        && document.getElementById('boot') === null
        && value.character_state?.name === character
        && value.map_name === expectedMap
        && value.frame_rendered === true
        && value.map?.ready === true
        && value.map?.background?.ready === true
        && value.map?.background?.expected > 0
        && value.map?.background?.loaded === value.map?.background?.expected
        && value.map?.textures?.failed === 0
        && ((value.map?.visible_ground_objects ?? 0) + (value.map?.visible_scene_objects ?? 0)) > 0
        && value.player?.sprite_drawn === true;
    } catch { return false; }
  }, { map, character: identities[map].character }, { timeout });
  await waitForActorAssets(page, { timeout, label: `${map} combat-matrix E2E actor asset gate` });
  await page.evaluate(() => window.xlqy_debug?.(true));
  await renderedFrames(page);
}

let frameIndex = 0;
const evidence = [];
async function capture(label, details = {}) {
  const file = `frame-${String(frameIndex).padStart(4, '0')}.png`;
  await page.screenshot({ path: resolve(frames, file), type: 'png' });
  evidence.push({ frame: `frames/${file}`, label, ...details });
  frameIndex += 1;
}

await waitReady(firstMap);
let clock = createClock(page, process.env.XLQY_SCENARIO_SERVER_HTTP_BASE);
await clock.pause();
const maps = [];
const pet = { cases: PET_COMBAT_CASES.map((entry) => entry.id), outgoing: null, incoming: null };

// The equipped pet and the source boss are connected by a typed debug fixture;
// every following hit still runs through ordinary owned-entity AI and combat.
const initial = await render();
const petEntity = initial.entities?.find((entity) => entity.kind === 'pet');
const petItem = initial.inventory_state?.equip?.find((item) => item.pet_name);
if (!petEntity || !petItem || petItem.pet_life <= 0) throw new Error('living equipped pet is missing');
pet.initialLife = petItem.pet_life;
await command('previewpetcombat npc-template/npc-list/守护兽');
const petTargetId = 'entity/npc-spawn/debug-preview/actor';
const petFixture = await waitRender('pet combat fixture', (value) =>
  value.entities?.some((entity) => entity.id === petTargetId && entity.name === '守护兽'), clock);
const initialPetTarget = petFixture.entities.find((entity) => entity.id === petTargetId);
pet.targetInitialLife = initialPetTarget.source_hp;
for (let elapsed = 0; elapsed < 30_000 && (!pet.outgoing || !pet.incoming); elapsed += 100) {
  await clock.advance(100);
  const value = await render();
  const action = value.last_action;
  const currentTarget = value.entities?.find((entity) => entity.id === petTargetId);
  pet.targetFinalLife = currentTarget?.source_hp ?? 0;
  const currentPet = value.inventory_state?.equip?.find((item) => item.pet_name);
  if (currentPet) {
    pet.finalLife = currentPet.pet_life;
    if (currentPet.pet_life < pet.initialLife) {
      pet.incoming ??= {
        elapsedMs: elapsed + 100,
        lifeBefore: pet.initialLife,
        lifeAfter: currentPet.pet_life,
        action: action?.actor_id === petTargetId && action.target_id === petEntity.id ? action : null,
      };
    }
  }
  if (pet.targetFinalLife < pet.targetInitialLife) {
    pet.outgoing ??= {
      elapsedMs: elapsed + 100,
      lifeBefore: pet.targetInitialLife,
      lifeAfter: pet.targetFinalLife,
      action: action?.actor_id === petEntity.id && action.target_id === petTargetId ? action : null,
    };
  }
}
if (!pet.outgoing) throw new Error('equipped pet never damaged the enemy');
if (!pet.incoming) throw new Error('enemy never damaged the equipped pet');
if (!(pet.finalLife < pet.initialLife)) {
  throw new Error(`durable pet life did not decrease: ${pet.initialLife} -> ${pet.finalLife}`);
}
await capture('宠物攻击 + 宠物承伤', { pet });

const skills = await loadOffensiveSkillMatrix(resolve(import.meta.dirname, '../../../data'));
const matrix = buildAfkCombatMatrix(skills);
const skillResults = [];
for (const { map, names } of AFK_COMBAT_MONSTERS) {
  if (map !== firstMap) {
    await page.goto(playerUrl(map), { waitUntil: 'domcontentloaded', timeout });
    await waitReady(map);
    clock = createClock(page, process.env.XLQY_SCENARIO_SERVER_HTTP_BASE);
    await clock.pauseClient();
  }
  const mapRender = await render();
  maps.push({ map, background: mapRender.map.background, monsters: names });
  await capture(`${map} 原版地图背景`, { map, background: mapRender.map.background });

  for (const entry of matrix.filter((candidate) => candidate.monster.map === map)) {
    const targetId = 'entity/npc-spawn/debug-preview/actor';
    const expectsSelfStatus = entry.skill.damageCap === 0
      && entry.skill.target === 'SELF_OR_CASTER_AREA';
    let released = false;
    let settled = null;
    let selfEffect = null;
    let after = null;
    let beforeTarget = null;
    let afterTarget = null;
    let targetLifeChanged = false;
    let casts = 0;
    do {
      casts += 1;
      await command(`previewactor npc-template/npc-list/${entry.monster.name}`);
      await waitRender(`${entry.monster.name} preview`, (value) =>
        value.entities?.some((entity) => entity.id === targetId && entity.name === entry.monster.name), clock);
      await command(`setupskill ${entry.skill.id} 1`);
      await waitRender(`${entry.skill.id} setup`, (value) =>
        value.test_character?.skill_ids?.includes(entry.skill.id)
          && value.hud?.quick_skill_ids?.[0] === entry.skill.id, clock);
      const before = await render();
      beforeTarget = before.entities.find((entity) => entity.id === targetId);
      await command(`castat ${entry.skill.id} ${targetId}`);
      released = false;
      settled = null;
      selfEffect = null;
      after = before;
      for (let elapsed = 0; elapsed < 12_000
          && (!released || (expectsSelfStatus ? !selfEffect : !settled)); elapsed += 100) {
        await clock.advance(100);
        after = await render();
        released ||= after.skill_presentation_events?.some((event) =>
          event.skill_id === entry.skill.id && event.kind === 'released');
        selfEffect ??= after.status_effects?.effects?.find((effect) =>
          effect.effect_id === entry.skill.id && effect.kind === 'self');
        const action = after.last_action;
        if (action?.skill_id === entry.skill.id && action.result === 'rejected') {
          throw new Error(`${entry.skill.id} rejected before release: ${action.reason || 'unknown reason'}`);
        }
        if (action?.target_id === targetId && action.skill_id === entry.skill.id
            && ['hit', 'miss', 'killed'].includes(action.result)) settled ??= action;
      }
      afterTarget = after.entities.find((entity) => entity.id === targetId);
      targetLifeChanged = !afterTarget || afterTarget.source_hp < beforeTarget.source_hp;
    } while (released && !expectsSelfStatus && !settled && !targetLifeChanged
        && casts < castsAllowed(entry.skill));
    if (!released) throw new Error(`${entry.skill.id} never reached released state`);
    if (expectsSelfStatus && !selfEffect) {
      throw new Error(`${entry.skill.id} produced no authoritative self status`);
    }
    if (!expectsSelfStatus && !settled && !targetLifeChanged) {
      throw new Error(`${entry.skill.id} produced no authoritative target outcome`);
    }
    const result = {
      id: entry.id, map, monster: entry.monster.name, skill: entry.skill,
      casts, released, settled, selfEffect, targetLifeBefore: beforeTarget.source_hp,
      targetLifeAfter: afterTarget?.source_hp ?? 0,
    };
    skillResults.push(result);
    await capture(`${entry.skill.profession}·${entry.skill.name} → ${entry.monster.name}`, result);
  }
}

const coveredMonsters = new Set(skillResults.map((entry) => `${entry.map}/${entry.monster}`));
if (skillResults.length !== 63) throw new Error(`expected 63 skill results, received ${skillResults.length}`);
if (coveredMonsters.size !== 20) throw new Error(`expected 20 monsters, received ${coveredMonsters.size}`);
if (errors.length > 0) throw new Error(`browser errors: ${JSON.stringify(errors)}`);

const report = {
  ok: true, maps, pet, skills: skillResults,
  summary: {
    maps: maps.length, monsters: coveredMonsters.size, skills: skillResults.length,
    professions: Object.fromEntries(['道家', '儒家', '释家'].map((profession) => [
      profession, skillResults.filter((entry) => entry.skill.profession === profession).length,
    ])),
    frames: frameIndex,
  },
  errors,
  abortedRequests,
  evidence,
};
await writeFile(resolve(output, 'report.json'), `${JSON.stringify(report, null, 2)}\n`);
execFileSync('ffmpeg', [
  '-y', '-framerate', '10', '-i', resolve(frames, 'frame-%04d.png'),
  '-c:v', 'libx264', '-pix_fmt', 'yuv420p', '-movflags', '+faststart',
  resolve(output, 'combat-matrix.mp4'),
], { stdio: ['ignore', 'ignore', 'pipe'] });
await writeFile(resolve(output, 'index.html'), `<!doctype html><meta charset="utf-8"><title>三飞挂机全量战斗 E2E</title>
<style>body{max-width:1100px;margin:30px auto;background:#15110d;color:#f4e5c2;font:15px system-ui}video,img{max-width:100%;border:1px solid #806844}.grid{display:grid;grid-template-columns:repeat(3,1fr);gap:10px}code{color:#ffd27b}</style>
<h1>三飞挂机全量战斗 E2E</h1><p><code>PASS</code> · 3 张地图·20 种怪物·63 个攻击/减益技能·道/儒/释·宠物输出与持久承伤</p>
<video controls autoplay muted loop src="combat-matrix.mp4"></video><p><a href="report.json">完整机器证据</a></p>
<div class="grid">${evidence.filter((_, index) => index % 6 === 0).map((item) => `<figure><img src="${item.frame}"><figcaption>${item.label}</figcaption></figure>`).join('')}</div>`);
process.stdout.write(`${JSON.stringify({ ok: true, summary: report.summary })}\n`);
process.exit(0);
