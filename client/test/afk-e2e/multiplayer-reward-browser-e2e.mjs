import { execFileSync } from 'node:child_process';
import { mkdir, rm, writeFile } from 'node:fs/promises';
import { resolve } from 'node:path';
import { chromium } from 'playwright';
import { installCdpTargetFilter } from '../scenario-review/cdp-target-filter.mjs';

installCdpTargetFilter();
import { waitForActorAssets } from '../e2e/actor-asset-gate.mjs';
import { pinLocale, staticAssetBase } from '../e2e/page-url.mjs';
import { createClock } from '../scenario-review/clock.mjs';
import { renderedFrames } from '../scenario-review/browser.mjs';
import {
  assertAncientBeastTeamReward,
  assertTwoMemberParty,
  snapshotMultiplayerReward,
} from './multiplayer-reward.mjs';

const required = [
  'XLQY_REVIEW_URL', 'XLQY_SCENARIO_WS_URL', 'XLQY_SCENARIO_SERVER_HTTP_BASE',
  'XLQY_BROWSER_OUTPUT', 'XLQY_PASSWORD', 'XLQY_ACCOUNT_A', 'XLQY_ACCOUNT_B',
  'XLQY_CHARACTER_A', 'XLQY_CHARACTER_B',
];
for (const name of required) if (!process.env[name]) throw new Error(`missing ${name}`);
const cdpUrl = process.env.XLQY_CDP_URL ?? 'http://127.0.0.1:9223';
if (!/^http:\/\/127\.0\.0\.1:\d+\/?$/.test(cdpUrl)) {
  throw new Error(`CDP must remain loopback-only: ${cdpUrl}`);
}

const timeout = Number.parseInt(process.env.XLQY_READY_TIMEOUT_MS ?? '90000', 10);
const combatStepMs = 500;
const skillStepMs = 100;
const output = resolve(process.env.XLQY_BROWSER_OUTPUT);
const frames = resolve(output, 'frames');
await rm(output, { recursive: true, force: true });
await mkdir(frames, { recursive: true });

const fixtures = {
  leader: {
    role: 'leader', account: process.env.XLQY_ACCOUNT_A, character: process.env.XLQY_CHARACTER_A,
    skill: '道家/符术/001',
  },
  member: {
    role: 'member', account: process.env.XLQY_ACCOUNT_B, character: process.env.XLQY_CHARACTER_B,
    skill: '儒家/火系/014',
  },
};

function playerUrl(fixture) {
  const url = new URL(process.env.XLQY_REVIEW_URL);
  url.searchParams.set('asset-base', staticAssetBase(process.env.XLQY_REVIEW_URL));
  url.searchParams.set('account', fixture.account);
  url.searchParams.set('password', process.env.XLQY_PASSWORD);
  url.searchParams.set('char', fixture.character);
  url.searchParams.set('debug-simulation', '1');
  url.searchParams.set('ws-url', process.env.XLQY_SCENARIO_WS_URL);
  url.searchParams.set('server-http-base', process.env.XLQY_SCENARIO_SERVER_HTTP_BASE);
  return pinLocale(url);
}

execFileSync('pwright', ['--cdp', cdpUrl, 'open', playerUrl(fixtures.leader)], {
  cwd: output, encoding: 'utf8', stdio: ['ignore', 'pipe', 'pipe'],
});
const browser = await chromium.connectOverCDP(cdpUrl);
const context = browser.contexts()[0];
if (!context) throw new Error('dedicated Chrome CDP profile has no browser context');
const existingPages = context.pages();
const leaderPage = existingPages.find((page) => page.url() === playerUrl(fixtures.leader))
  ?? existingPages.at(-1);
if (!leaderPage) throw new Error('Pwright did not open the party leader page');
const memberPage = await context.newPage();
await memberPage.goto(playerUrl(fixtures.member), { waitUntil: 'domcontentloaded', timeout });

const players = [
  { ...fixtures.leader, page: leaderPage },
  { ...fixtures.member, page: memberPage },
];
const [leader, member] = players;
const errors = [];
const abortedRequests = [];
for (const player of players) {
  await player.page.setViewportSize({ width: 800, height: 600 });
  player.page.on('pageerror', (error) => errors.push(`${player.role} pageerror: ${error}`));
  player.page.on('requestfailed', (request) => {
    const message = `${player.role} request failed: ${request.url()}: ${request.failure()?.errorText}`;
    if (request.failure()?.errorText === 'net::ERR_ABORTED') abortedRequests.push(message);
    else errors.push(message);
  });
  player.page.on('response', (response) => {
    if (response.status() >= 400 && new URL(response.url()).pathname !== '/favicon.ico') {
      errors.push(`${player.role} http ${response.status()}: ${response.url()}`);
    }
  });
}

const render = (player) => player.page.evaluate(() => JSON.parse(window.xlqy_render()));
const nextFrames = (player) => renderedFrames(player.page);
async function command(player, value) {
  await player.page.evaluate((text) => window.xlqy_cmd(text), value);
  await nextFrames(player);
}
async function waitReady(player) {
  await player.page.waitForFunction(({ map, character }) => {
    try {
      const value = JSON.parse(window.xlqy_render());
      return window.xlqy_ready === true
        && document.getElementById('boot') === null
        && value.character_state?.name === character
        && value.map_name === map
        && value.map?.background?.ready === true
        && value.map?.textures?.failed === 0
        && value.player?.sprite_drawn === true;
    } catch { return false; }
  }, { map: '试炼幻境', character: player.character }, { timeout });
  await waitForActorAssets(player.page, { timeout, label: `${player.character} multiplayer-reward E2E actor asset gate` });
  await player.page.evaluate(() => window.xlqy_debug?.(true));
  await nextFrames(player);
}
await Promise.all(players.map(waitReady));

async function semanticPosition(player, id) {
  // The dedicated Chrome profile keeps both players as visible tabs. CDP
  // actionability waits can stall on the background tab even though Bevy's
  // canvas is rendered, so focus the actor's real tab before every pointer
  // operation just as a human tester would.
  await player.page.bringToFront();
  const center = await player.page.evaluate((semanticId) => {
    const node = (JSON.parse(window.xlqy_render()).ui_trace?.nodes ?? [])
      .find((entry) => entry.id === semanticId);
    if (!node?.visible || !node.rect) throw new Error(`missing pointer target ${semanticId}`);
    return [(node.rect.x + node.rect.width / 2) / 100,
      (node.rect.y + node.rect.height / 2) / 100];
  }, id);
  const canvas = player.page.locator('#game');
  const bounds = await canvas.boundingBox();
  if (!bounds) throw new Error(`${player.role}: game canvas has no pointer bounds`);
  const scale = Math.min(bounds.width / 800, bounds.height / 600);
  return {
    canvas,
    position: {
      x: (bounds.width - 800 * scale) / 2 + center[0] * scale,
      y: (bounds.height - 600 * scale) / 2 + center[1] * scale,
    },
  };
}
async function pointer(player, id) {
  const target = await semanticPosition(player, id);
  await target.canvas.click({ position: target.position, delay: 40 });
  await nextFrames(player);
}

let frameIndex = 0;
const evidence = [];
async function capturePair(label, details = {}) {
  const index = String(frameIndex).padStart(4, '0');
  const pair = {};
  for (const player of players) {
    await player.page.bringToFront();
    await player.page.waitForTimeout(80);
    await nextFrames(player);
    const filename = `${player.role}-${index}.png`;
    await player.page.screenshot({ path: resolve(frames, filename), type: 'png' });
    pair[player.role] = `frames/${filename}`;
  }
  evidence.push({ label, pair, ...details });
  frameIndex += 1;
}

// Arrange: form the party with the original Team and Nearby controls. Since
// f99c407b0 (SOC-07) an invite needs a team the inviter already leads, so the
// leader first presses 新建队伍 in the Team window.
await pointer(leader, 'hud.action.team');
await leader.page.waitForFunction(() => {
  try {
    return JSON.parse(window.xlqy_render()).ui_trace.nodes.some((node) => node.id === 'team.action.0');
  } catch { return false; }
}, null, { timeout });
await pointer(leader, 'team.action.0');
await leader.page.waitForFunction(() => {
  try { return JSON.parse(window.xlqy_render()).team_state?.is_leader === true; } catch { return false; }
}, null, { timeout });
await pointer(leader, 'hud.action.team');
await pointer(leader, 'hud.action.interact');
await leader.page.waitForFunction((name) => {
  try {
    return JSON.parse(window.xlqy_render()).window?.nearby?.players
      ?.some((entry) => entry.name === name);
  } catch { return false; }
}, member.character, { timeout });
const nearby = (await render(leader)).window.nearby.players;
const memberIndex = nearby.findIndex((entry) => entry.name === member.character);
if (memberIndex < 0) throw new Error('party member is absent from the leader Nearby projection');
await pointer(leader, `nearby.player.${memberIndex}`);
await pointer(leader, 'nearby.action.0');
await member.page.waitForFunction((name) => {
  try {
    const prompt = JSON.parse(window.xlqy_render()).window?.message_tip;
    return prompt?.kind === 'team-invitation' && prompt.actor === name;
  } catch { return false; }
}, leader.character, { timeout });
await capturePair('组队邀请到达两条独立浏览器连接');
await pointer(member, 'message-tip.accept');
await member.page.waitForFunction(() => {
  try {
    return JSON.parse(window.xlqy_render()).window?.message_tip == null;
  } catch { return false; }
}, null, { timeout });
// Visible Chrome tabs share one foreground. Keep their human-equivalent
// pointer actions sequential so focus cannot switch between bounding-box
// calculation and mouse delivery.
for (const player of players) {
  await pointer(player, 'hud.action.team');
}
await Promise.all(players.map(async (player) => {
  await player.page.waitForFunction(({ leaderName, memberName }) => {
    try {
      const team = JSON.parse(window.xlqy_render()).window?.team;
      return team?.members?.length === 2
        && team.members.some((entry) => entry.name === leaderName && entry.is_leader)
        && team.members.some((entry) => entry.name === memberName && !entry.is_leader);
    } catch { return false; }
  }, { leaderName: leader.character, memberName: member.character }, { timeout });
  assertTwoMemberParty(await render(player), leader.character, member.character);
}));
await capturePair('双端权威队伍拓扑一致');

const clock = createClock(leader.page, process.env.XLQY_SCENARIO_SERVER_HTTP_BASE);
await leader.page.bringToFront();
await clock.pause();
await member.page.bringToFront();
await member.page.evaluate(() => window.xlqy_time('pause', 0));
await nextFrames(member);
await member.page.waitForFunction(() => {
  try {
    return JSON.parse(window.xlqy_render()).timeline?.paused === true;
  } catch { return false; }
}, null, { timeout: 5_000 });
async function advance(milliseconds) {
  // Chrome intentionally throttles Bevy's requestAnimationFrame loop in a
  // background visible tab. Advance each foreground client serially while the
  // leader-owned clock advances the one authoritative server clock once.
  await leader.page.bringToFront();
  await clock.advance(milliseconds);
  await member.page.bringToFront();
  await member.page.evaluate((delta) => window.xlqy_time('advance', delta), milliseconds);
  await nextFrames(member);
  await leader.page.bringToFront();
}

// Act phase one: both authenticated players approach and damage the same full
// 2.4M-HP source actor. This proves multiplayer combat before the deterministic
// one-hit reward fixture exercises the team branch of the death script.
const targetId = 'entity/npc-spawn/debug-preview/actor';
await command(member, 'previewactor npc-template/npc-list/远古神兽');
await command(leader, 'previewactor npc-template/npc-list/远古神兽');
for (let elapsed = 0; elapsed < 3_000; elapsed += combatStepMs) {
  const seen = await Promise.all(players.map(async (player) =>
    (await render(player)).entities?.some((entity) => entity.id === targetId
      && entity.name === '远古神兽')));
  if (seen.every(Boolean)) break;
  await advance(combatStepMs);
}
for (const player of players) {
  const value = await render(player);
  if (!value.entities?.some((entity) => entity.id === targetId && entity.name === '远古神兽')) {
    throw new Error(`${player.role} never observed the shared ancient-beast actor`);
  }
}
await capturePair('同一个远古神兽实体同步到双端');

const combat = {};
for (const player of [member, leader]) {
  const before = await render(player);
  const beforeTarget = before.entities.find((entity) => entity.id === targetId);
  await command(player, `clickid ${targetId}`);
  let observed = null;
  let basicAttackRetries = 0;
  for (let elapsed = 0; elapsed < 20_000; elapsed += combatStepMs) {
    await advance(combatStepMs);
    const value = await render(player);
    const action = value.last_action;
    if (action?.actor_id === `entity/player/${player.character}`
        && action.target_id === targetId
        && ['hit', 'miss', 'killed'].includes(action.result)) {
      observed = { elapsedMs: elapsed + combatStepMs, action };
      break;
    }
    // The visual client can cross the strict source action boundary one frame
    // before the server confirms that final movement unit. A real player
    // clicks the still-selected target again after the out-of-range response;
    // preserve that browser interaction in the E2E instead of bypassing the
    // authoritative range check.
    if (action?.actor_id === `entity/player/${player.character}`
        && action.target_id === targetId
        && action.result === 'rejected'
        && action.reason === 'out-of-range'
        && value.player?.moving === false
        && basicAttackRetries < 3) {
      await command(player, `clickid ${targetId}`);
      basicAttackRetries += 1;
    }
  }
  if (!observed) {
    const stalled = await render(player);
    throw new Error(`${player.role} never completed a source basic attack: ${JSON.stringify({
      player: stalled.player,
      lastAction: stalled.last_action,
      target: stalled.entities?.find((entity) => entity.id === targetId),
    })}`);
  }

  // A basic hit settles at the 560ms wind-up, while the source attack
  // animation owns the player for 800ms. Stop the click-owned repeating
  // basic-attack cycle, then let the current animation lock expire before
  // asking the same browser to cast its profession skill.
  await command(player, 'disengage');
  await advance(1_000);
  await command(player, `castat ${player.skill} ${targetId}`);
  let released = false;
  let skillOutcome = null;
  for (let elapsed = 0; elapsed < 12_000 && (!released || !skillOutcome); elapsed += skillStepMs) {
    await advance(skillStepMs);
    const value = await render(player);
    released ||= value.skill_presentation_events?.some((event) =>
      event.skill_id === player.skill && event.kind === 'released');
    const action = value.last_action;
    if (action?.actor_id === `entity/player/${player.character}`
        && action.skill_id === player.skill
        && action.result === 'rejected') {
      throw new Error(`${player.role} ${player.skill} rejected: ${JSON.stringify({
        reason: action.reason,
        player: value.player,
        target: value.entities?.find((entity) => entity.id === targetId),
      })}`);
    }
    if (action?.actor_id === `entity/player/${player.character}`
        && action.target_id === targetId && action.skill_id === player.skill
        && ['hit', 'miss', 'killed'].includes(action.result)) {
      skillOutcome = action;
    }
  }
  if (!released || !skillOutcome) {
    const stalled = await render(player);
    throw new Error(`${player.role} did not release ${player.skill} against the shared actor: ${JSON.stringify({
      released,
      skillOutcome,
      player: stalled.player,
      lastAction: stalled.last_action,
      skillEvents: stalled.skill_presentation_events,
      target: stalled.entities?.find((entity) => entity.id === targetId),
    })}`);
  }
  const after = await render(player);
  const afterTarget = after.entities.find((entity) => entity.id === targetId);
  combat[player.role] = {
    basicAttack: observed,
    basicAttackRetries,
    skill: player.skill,
    skillOutcome,
    targetLifeBefore: beforeTarget?.source_hp,
    targetLifeAfter: afterTarget?.source_hp,
  };
}
await capturePair('队友与队长分别完成普攻和职业技能', { combat });

for (const player of players) await command(player, 'disengage');
const leaderBeforeRender = await render(leader);
const memberBeforeRender = await render(member);
const leaderBefore = snapshotMultiplayerReward(leaderBeforeRender);
const memberBefore = snapshotMultiplayerReward(memberBeforeRender);

await command(member, 'previewreward npc-template/npc-list/远古神兽');
await command(leader, 'previewreward npc-template/npc-list/远古神兽');
for (let elapsed = 0; elapsed < 3_000; elapsed += combatStepMs) {
  const seen = await Promise.all(players.map(async (player) => {
    const entity = (await render(player)).entities?.find((candidate) => candidate.id === targetId);
    return entity?.name === '远古神兽' && entity.source_hp === 1;
  }));
  if (seen.every(Boolean)) break;
  await advance(combatStepMs);
}
await capturePair('双端看到一生命值的权威奖励夹具');

const attackStartSeq = (await render(leader)).last_action_seq ?? 0;
await command(leader, `attacknow ${targetId}`);
let killed = null;
for (let elapsed = 0; elapsed < 20_000; elapsed += combatStepMs) {
  await advance(combatStepMs);
  const value = await render(leader);
  if ((value.last_action_seq ?? 0) > attackStartSeq
      && value.last_action?.actor_id === `entity/player/${leader.character}`
      && value.last_action?.target_id === targetId
      && value.last_action?.result === 'killed') {
    killed = value.last_action;
    break;
  }
}
if (!killed) throw new Error('party leader did not kill the authoritative reward actor');

let leaderAfterRender = null;
let memberAfterRender = null;
for (let elapsed = 0; elapsed < 20_000; elapsed += combatStepMs) {
    await advance(combatStepMs);
  [leaderAfterRender, memberAfterRender] = await Promise.all(players.map(render));
  const bothSeeCorpse = [leaderAfterRender, memberAfterRender].every((value) => {
    const corpse = value.entities?.find((entity) => entity.id === targetId);
    return corpse?.hp === 0 && corpse.state === 8 && corpse.action === '死亡'
      && decodeURIComponent(corpse.frame_url ?? '').includes('d513ef91e4e305336939');
  });
  const leaderAfter = snapshotMultiplayerReward(leaderAfterRender);
  const memberAfter = snapshotMultiplayerReward(memberAfterRender);
  try {
    assertAncientBeastTeamReward({ leaderBefore, leaderAfter, memberBefore, memberAfter });
    if (bothSeeCorpse) break;
  } catch {
    // Continue consuming authoritative frames until both remote mutations and
    // the broadcast death presentation have arrived.
  }
}
const leaderAfter = snapshotMultiplayerReward(leaderAfterRender);
const memberAfter = snapshotMultiplayerReward(memberAfterRender);
const reward = assertAncientBeastTeamReward({
  leaderBefore, leaderAfter, memberBefore, memberAfter,
});
for (const [role, value] of [['leader', leaderAfterRender], ['member', memberAfterRender]]) {
  const corpse = value.entities?.find((entity) => entity.id === targetId);
  if (corpse?.hp !== 0 || corpse.state !== 8 || corpse.action !== '死亡'
      || !decodeURIComponent(corpse.frame_url ?? '').includes('d513ef91e4e305336939')) {
    throw new Error(`${role} did not render the original npc6.big death action: ${JSON.stringify(corpse)}`);
  }
}
await capturePair('远古神兽死亡、队伍经验公告与队长专属奖励双端到账', { reward });

await pointer(leader, 'hud.action.inventory');
await leader.page.waitForFunction(() => JSON.parse(window.xlqy_render()).window?.open?.includes('Inventory'), null, { timeout });
const inventory = await render(leader);
for (const itemName of ['试炼石', '土宝箱钥匙']) {
  const item = inventory.inventory_state?.bag?.find((entry) => entry.name === itemName);
  if (!item?.icon) throw new Error(`${itemName} entered the leader bag without its source icon`);
}
await capturePair('队长打开背包核对试炼石与土宝箱钥匙图标', { reward });

if (errors.length > 0) throw new Error(`browser errors: ${JSON.stringify(errors)}`);
const report = {
  ok: true,
  summary: {
    browsers: 2,
    accounts: 2,
    partyMembers: 2,
    sharedActorAttacks: 2,
    releasedSkills: 2,
    ancientBeastTeamKill: 1,
    frames: frameIndex,
  },
  combat,
  reward,
  evidence,
  errors,
  abortedRequests,
};
await writeFile(resolve(output, 'report.json'), `${JSON.stringify(report, null, 2)}\n`);
execFileSync('ffmpeg', [
  '-y', '-framerate', '1', '-i', resolve(frames, 'leader-%04d.png'),
  '-framerate', '1', '-i', resolve(frames, 'member-%04d.png'),
  '-filter_complex', '[0:v][1:v]hstack=inputs=2[v]', '-map', '[v]',
  '-c:v', 'libx264', '-pix_fmt', 'yuv420p', '-movflags', '+faststart',
  resolve(output, 'multiplayer-e2e.mp4'),
], { stdio: ['ignore', 'ignore', 'pipe'] });
const cards = evidence.map((entry) => `<article><h2>${entry.label}</h2><div class="pair"><img src="${entry.pair.leader}" alt="队长"><img src="${entry.pair.member}" alt="队友"></div></article>`).join('\n');
await writeFile(resolve(output, 'index.html'), `<!doctype html><meta charset="utf-8"><title>远古神兽多人 E2E</title>
<style>body{max-width:1660px;margin:28px auto;background:#15110d;color:#f4e5c2;font:15px system-ui}video{width:100%;border:1px solid #806844}.pair{display:grid;grid-template-columns:1fr 1fr;gap:8px}.pair img{width:100%;image-rendering:auto;border:1px solid #806844}code{color:#ffd27b}article{margin:28px 0}</style>
<h1>远古神兽多人 E2E</h1><p><code>PASS</code> · 两账号 · 双端组队 · 两人普攻 · 两个职业技能 · 原版死亡动作 · 100万/20万组队经验公告（本夹具三飞90级，EXP按原版封顶） · 队长专属奖励</p>
<video controls autoplay muted loop src="multiplayer-e2e.mp4"></video><p><a href="report.json">完整机器证据</a></p>${cards}`);
await new Promise((resolveWrite) => {
  process.stdout.write(`${JSON.stringify({ ok: true, summary: report.summary })}\n`, resolveWrite);
});
// connectOverCDP deliberately leaves the dedicated Chrome process alive for
// review. Exit after every assertion and artifact write has completed so the
// Rust parent can observe a successful browser E2E result.
process.exit(0);
