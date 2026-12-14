import { execFileSync } from 'node:child_process';
import { mkdir, rm, writeFile } from 'node:fs/promises';
import { resolve } from 'node:path';
import { chromium } from 'playwright';
import { installCdpTargetFilter } from '../scenario-review/cdp-target-filter.mjs';

installCdpTargetFilter();
import { waitForActorAssets } from '../e2e/actor-asset-gate.mjs';
import { createClock } from '../scenario-review/clock.mjs';
import { renderedFrames } from '../scenario-review/browser.mjs';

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
const allCases = [
  ...['暗翼蝠王', '冥毒魅儿', '魔龙蜕', '幽冥火蟾精'].map((monster) => ({
    map: '七星洞二层', monster, bag: { 魔魄: 1 }, label: `七星洞·${monster}魔魄入包`,
  })),
  { map: '花雨洞二层', monster: '骷髅战将', bag: { 魔魄: 1 }, label: '花雨洞·骷髅战将魔魄入包' },
  ...['骷髅武士', '媚影狐妖', '牛头卫士', '羊头卫士'].map((monster, index) => ({
    map: '花雨洞二层', monster, bag: { 魔魄: 1 }, label: `花雨洞·${monster}魔魄入包`,
    authoritativeUnixMs: index === 0 ? 1_787_455_800_000 : 0,
  })),
  { map: '试炼幻境', monster: '神犬', numen: 2, label: '试炼白怪奖励' },
  { map: '试炼幻境', monster: '凌波仙子', numen: 5, bag: { 试炼石: 1 }, label: '试炼绿怪奖励' },
  { map: '试炼幻境', monster: '幻翼', numen: 10, fame: 1, bag: { 试炼石: 1 }, label: '试炼蓝怪奖励' },
  { map: '试炼幻境', monster: '守护兽', numen: 20, fame: 2, bag: { 试炼石: 1 }, label: '试炼紫怪奖励' },
  {
    map: '试炼幻境', monster: '远古神兽', numen: 50, fame: 10,
    bag: { 试炼石: 1, 土宝箱钥匙: 1 }, floor: '天书残卷',
    worldMessage: '打败远古神兽，获得50万经验奖励', label: '远古神兽完整奖励',
  },
];
// XLQY_REWARD_MONSTERS=远古神兽 runs only the listed monsters (comma-separated).
const onlyMonsters = (process.env.XLQY_REWARD_MONSTERS ?? '').split(',').filter(Boolean);
const cases = allCases.filter((entry) => !onlyMonsters.length || onlyMonsters.includes(entry.monster));
if (!cases.length) throw new Error(`XLQY_REWARD_MONSTERS matches no case: ${onlyMonsters}`);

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
  // The checks read Chinese chat lines; do not depend on a saved language.
  url.searchParams.set('locale', 'zh');
  url.searchParams.set('ws-url', process.env.XLQY_SCENARIO_WS_URL);
  url.searchParams.set('server-http-base', process.env.XLQY_SCENARIO_SERVER_HTTP_BASE);
  return url.toString();
}

execFileSync('pwright', ['--cdp', cdpUrl, 'open', playerUrl(cases[0].map)], {
  cwd: output, encoding: 'utf8', stdio: ['ignore', 'pipe', 'pipe'],
});
const browser = await chromium.connectOverCDP(cdpUrl);
const pages = browser.contexts().flatMap((context) => context.pages());
const page = pages.find((candidate) => candidate.url() === playerUrl(cases[0].map)) ?? pages.at(-1);
if (!page) throw new Error('Pwright did not open the reward page');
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
const ui = async (value) => {
  await page.evaluate((commandValue) => window.xlqy_ui(commandValue), value);
  await renderedFrames(page);
};
async function waitRender(label, predicate, clock, maximumMs = timeout) {
  const deadline = Date.now() + maximumMs;
  let last = null;
  while (Date.now() < deadline) {
    last = await render();
    const verdict = predicate(last);
    // A sprite still decoding is wall-clock work: hold the game clock so the
    // animation does not run on unseen.
    if (verdict === 'decoding') {
      await page.waitForTimeout(50);
      continue;
    }
    if (verdict) return last;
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
        && value.map?.background?.ready === true
        && value.map?.textures?.failed === 0
        && value.player?.sprite_drawn === true;
    } catch { return false; }
  }, { map, character: identities[map].character }, { timeout });
  await waitForActorAssets(page, { timeout, label: `${map} reward E2E actor asset gate` });
  await page.evaluate(() => window.xlqy_debug?.(true));
  await renderedFrames(page);
}
const bagQuantity = (value, name) => value.inventory_state?.bag
  ?.filter((item) => item.name === name)
  .reduce((sum, item) => sum + item.quantity, 0) ?? 0;
const floorItem = (value, name) => value.entities?.find((entity) =>
  ['item', 'floor_item'].includes(entity.kind) && entity.name === name);
const frameNumber = (url) => {
  const text = decodeURIComponent(url ?? '');
  const query = text.match(/[?&]f=(\d+)/);
  if (query) return Number.parseInt(query[1], 10);
  // Packaged sprite (b76947121):
  // xlqy://generated/sprite/<category>/<id>/<direction>/<frame>/<w>/<h>/<cols>/<rows>.png
  const packaged = text.match(/^xlqy:\/\/generated\/sprite\/[^/]+\/[^/]+\/\d+\/(\d+)\//);
  return packaged ? Number.parseInt(packaged[1], 10) : null;
};

let frameIndex = 0;
const evidence = [];
async function capture(label, details = {}) {
  const file = `frame-${String(frameIndex).padStart(4, '0')}.png`;
  await page.screenshot({ path: resolve(frames, file), type: 'png' });
  evidence.push({ frame: `frames/${file}`, label, ...details });
  frameIndex += 1;
}

let currentMap = null;
let clock = null;
const results = [];
for (const rewardCase of cases) {
  if (rewardCase.map !== currentMap) {
    if (currentMap !== null) await page.goto(playerUrl(rewardCase.map), { waitUntil: 'domcontentloaded', timeout });
    currentMap = rewardCase.map;
    await waitReady(currentMap);
    clock = createClock(page, process.env.XLQY_SCENARIO_SERVER_HTTP_BASE);
    await clock.pauseClient();
  }
  if (rewardCase.authoritativeUnixMs) {
    await clock.setUnixMs(rewardCase.authoritativeUnixMs);
  }

  const before = await render();
  await command(`previewreward npc-template/npc-list/${rewardCase.monster}`);
  const preview = await waitRender(`${rewardCase.monster} lethal preview`, (value) =>
    value.entities?.some((entity) => entity.id === 'entity/npc-spawn/debug-preview/actor'
      && entity.name === rewardCase.monster && entity.source_hp === 1), clock);
  const attackStartSeq = preview.last_action_seq ?? 0;
  const expectedActorId = `entity/player/${identities[rewardCase.map].character}`;
  await capture(`${rewardCase.label}：击杀前`, { monster: rewardCase.monster });

  let after = preview;
  const attackTrace = [];
  await command('attacknow entity/npc-spawn/debug-preview/actor');
  for (let elapsed = 0; elapsed < 20_000; elapsed += 500) {
    await clock.advance(500);
    after = await render();
    const tracedTarget = after.entities?.find((entity) =>
      entity.id === 'entity/npc-spawn/debug-preview/actor');
    attackTrace.push({
      elapsed: elapsed + 500,
      seq: after.last_action_seq,
      result: after.last_action?.result,
      reason: after.last_action?.reason,
      targetId: after.last_action?.target_id,
      targetHp: tracedTarget?.hp,
      targetState: tracedTarget?.state,
    });
    if ((after.last_action_seq ?? 0) > attackStartSeq
        && after.last_action?.kind === 'basic_attack'
        && after.last_action?.actor_id === expectedActorId
        && after.last_action?.target_id === 'entity/npc-spawn/debug-preview/actor'
        && after.last_action?.result === 'killed') break;
  }
  if ((after.last_action_seq ?? 0) <= attackStartSeq
      || after.last_action?.kind !== 'basic_attack'
      || after.last_action?.actor_id !== expectedActorId
      || after.last_action?.target_id !== 'entity/npc-spawn/debug-preview/actor'
      || after.last_action?.result !== 'killed') {
    throw new Error(`${rewardCase.monster} was not killed through ordinary basic attack: ${JSON.stringify(attackTrace)}`);
  }

  after = await waitRender(`${rewardCase.monster} authoritative corpse`, (value) => {
    const corpse = value.entities?.find((entity) =>
      entity.id === 'entity/npc-spawn/debug-preview/actor');
    if (!corpse || corpse.state !== 8 || corpse.hp !== 0) return false;
    // Packaged sprites (b76947121) draw an action from its own declared
    // frame base (xlqy://generated/<declared_action_frame_base>/...) instead
    // of an `a=死亡` query on the stand sheet.
    const frameUrl = decodeURIComponent(corpse.frame_url ?? '');
    const deathFrame = corpse.declared_action_frame_base
      ? frameUrl.includes(`/${corpse.declared_action_frame_base}/`)
      : frameUrl.includes('a=死亡');
    if (corpse.action === '死亡' && deathFrame && corpse.rendered_as === 'dot') return 'decoding';
    if (corpse.action !== '死亡' || corpse.rendered_as !== 'sprite' || !deathFrame) {
      throw new Error(`${rewardCase.monster} authoritative corpse did not render its source death sprite: ${JSON.stringify(corpse)}`);
    }
    return true;
  }, clock);

  const deathFrames = [];
  for (let step = 0; step <= 11; step += 1) {
    if (step > 0) {
      await clock.advanceClients(80);
      // Asset decoding is wall-clock I/O even while gameplay time is
      // controlled. Match the source 80 ms frame duration so this snapshot
      // checks what a player can actually see at the next animation frame.
      await page.waitForTimeout(80);
      await renderedFrames(page);
    }
    const death = await render();
    const corpse = death.entities?.find((entity) =>
      entity.id === 'entity/npc-spawn/debug-preview/actor');
    if (!corpse) throw new Error(`${rewardCase.monster} corpse disappeared before death playback completed`);
    if (corpse.action !== '死亡' || corpse.state !== 8 || corpse.rendered_as !== 'sprite') {
      throw new Error(`${rewardCase.monster} did not render the typed death action: ${JSON.stringify(corpse)}`);
    }
    const deathUrl = decodeURIComponent(corpse.frame_url ?? '');
    if (!(corpse.declared_action_frame_base
      ? deathUrl.includes(`/${corpse.declared_action_frame_base}/`)
      : deathUrl.includes('a=死亡'))) {
      throw new Error(`${rewardCase.monster} death frame did not request the source death atlas`);
    }
    deathFrames.push({ step, frame: frameNumber(corpse.frame_url), url: corpse.frame_url });
    await capture(`${rewardCase.label}：死亡动作 ${step * 80}ms`, {
      monster: rewardCase.monster, death: deathFrames.at(-1),
    });
  }
  if (deathFrames[0].frame !== 0
      || new Set(deathFrames.map((entry) => entry.frame)).size < 2
      || deathFrames.at(-1).frame !== deathFrames.at(-2).frame) {
    throw new Error(`${rewardCase.monster} death playback did not start at zero and hold its last frame: ${JSON.stringify(deathFrames)}`);
  }

  after = await waitRender(`${rewardCase.monster} rewards`, (value) => {
    if ((value.character_state?.numen ?? 0) < (before.character_state?.numen ?? 0) + (rewardCase.numen ?? 0)) return false;
    if ((value.character_state?.fame ?? 0) < (before.character_state?.fame ?? 0) + (rewardCase.fame ?? 0)) return false;
    for (const [name, quantity] of Object.entries(rewardCase.bag ?? {})) {
      if (bagQuantity(value, name) < bagQuantity(before, name) + quantity) return false;
    }
    if (rewardCase.floor && !floorItem(value, rewardCase.floor)) return false;
    if (rewardCase.worldMessage
        && !value.chat?.some((line) => line.text?.includes(rewardCase.worldMessage))) return false;
    return true;
  }, clock);

  const result = {
    ...rewardCase,
    before: {
      numen: before.character_state.numen,
      fame: before.character_state.fame,
      bag: Object.fromEntries(Object.keys(rewardCase.bag ?? {}).map((name) => [name, bagQuantity(before, name)])),
    },
    after: {
      numen: after.character_state.numen,
      fame: after.character_state.fame,
      bag: Object.fromEntries(Object.keys(rewardCase.bag ?? {}).map((name) => [name, bagQuantity(after, name)])),
    },
    deathFrames,
  };
  await capture(`${rewardCase.label}：奖励到账`, result);

  for (const name of Object.keys(rewardCase.bag ?? {})) {
    const item = after.inventory_state?.bag?.find((candidate) => candidate.name === name);
    if (!item?.icon) throw new Error(`${name} entered the bag without a catalogue icon`);
  }
  if (Object.keys(rewardCase.bag ?? {}).length > 0) {
    await ui('open:Inventory');
    await waitRender(`${rewardCase.label} inventory open`, (value) =>
      value.window?.open?.includes('Inventory'), clock);
    await capture(`${rewardCase.label}：打开背包核对物品图标`, result);
    await ui('close:Inventory');
  }

  if (rewardCase.floor) {
    const floor = floorItem(after, rewardCase.floor);
    if (!floor.item_definition_id || !floor.item_icon || floor.rendered_as !== 'sprite') {
      throw new Error(`${rewardCase.floor} floor rendering did not resolve its real item icon: ${JSON.stringify(floor)}`);
    }
    // Walk far enough for several nearby refreshes (one per ~112 px), but stay
    // well inside the view: the drop must still lie there after each of them.
    const origin = { x: after.camera.player_x, y: after.camera.player_y };
    let farthest = 0;
    for (const dx of [360, -360]) {
      await command(`walk ${origin.x + dx} ${origin.y}`);
      for (let elapsed = 0; elapsed < 4_000; elapsed += 250) {
        await clock.advance(250);
        const walking = await render();
        farthest = Math.max(farthest, Math.abs(walking.camera.player_x - origin.x));
        if (!walking.entities?.some((entity) => entity.id === floor.id)) {
          throw new Error(`${rewardCase.floor} vanished from the ground after walking ${farthest} px`);
        }
      }
    }
    if (!(farthest >= 200)) throw new Error(`the hero only walked ${farthest} px, too little to refresh the nearby list`);
    result.floorSurvivedWalk = { farthest };
    await capture(`${rewardCase.label}：走开再看，掉落还在地上`, result);
    // Walking back to the drop needs server time too, not only client time.
    const bothClocks = { advanceClients: () => clock.advance(250) };
    await command(`clickid ${floor.id}`);
    const picked = await waitRender(`${rewardCase.floor} pickup`, (value) =>
      bagQuantity(value, rewardCase.floor) >= bagQuantity(before, rewardCase.floor) + 1, bothClocks);
    result.floorPickup = { name: rewardCase.floor, bagQuantity: bagQuantity(picked, rewardCase.floor) };
    await capture(`${rewardCase.label}：地面掉落拾取入包`, result);
  }
  results.push(result);
}

if (errors.length > 0) throw new Error(`browser errors: ${JSON.stringify(errors)}`);
const report = {
  ok: true,
  summary: { cases: results.length, magicSoulCases: 9, trialTiers: 4, ancientBeast: 1, frames: frameIndex },
  results, errors, abortedRequests, evidence,
};
await writeFile(resolve(output, 'report.json'), `${JSON.stringify(report, null, 2)}\n`);
execFileSync('ffmpeg', [
  '-y', '-framerate', '2', '-i', resolve(frames, 'frame-%04d.png'),
  '-c:v', 'libx264', '-pix_fmt', 'yuv420p', '-movflags', '+faststart',
  resolve(output, 'reward-e2e.mp4'),
], { stdio: ['ignore', 'ignore', 'pipe'] });
await writeFile(resolve(output, 'index.html'), `<!doctype html><meta charset="utf-8"><title>挂机奖励完整 E2E</title>
<style>body{max-width:1100px;margin:30px auto;background:#15110d;color:#f4e5c2;font:15px system-ui}video,img{max-width:100%;border:1px solid #806844}.grid{display:grid;grid-template-columns:repeat(3,1fr);gap:10px}code{color:#ffd27b}</style>
<h1>挂机奖励完整 E2E</h1><p><code>PASS</code> · 七星四怪魔魄 · 花雨四怪魔魄 · 骷髅战将魔魄 · 试炼白/绿/蓝/紫奖励 · 远古神兽 · 地面掉落拾取</p>
<video controls autoplay muted loop src="reward-e2e.mp4"></video><p><a href="report.json">完整机器证据</a></p>
<div class="grid">${evidence.map((item) => `<figure><img src="${item.frame}"><figcaption>${item.label}</figcaption></figure>`).join('')}</div>`);
process.stdout.write(`${JSON.stringify({ ok: true, summary: report.summary })}\n`);
process.exit(0);
