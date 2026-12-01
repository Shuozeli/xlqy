import { execFile } from 'node:child_process';
import { randomUUID } from 'node:crypto';
import { mkdir, writeFile } from 'node:fs/promises';
import { resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { promisify } from 'node:util';
import { chromium } from 'playwright';
import { installCdpTargetFilter } from './scenario-review/cdp-target-filter.mjs';

installCdpTargetFilter();
import { waitForActorAssets } from './e2e/actor-asset-gate.mjs';
import { pinLocale, staticAssetBase } from './e2e/page-url.mjs';
import { createClock } from './scenario-review/clock.mjs';

const reviewUrl = process.env.XLQY_REVIEW_URL;
const wsUrl = process.env.XLQY_SCENARIO_WS_URL;
const serverBase = process.env.XLQY_SCENARIO_SERVER_HTTP_BASE;
const account = process.env.XLQY_ACCOUNT;
const password = process.env.XLQY_PASSWORD;
const character = process.env.XLQY_CHARACTER;
const e2eChrome = fileURLToPath(new URL('../../tools/e2e/headless-chrome.sh', import.meta.url));
const cdpUrl = process.env.XLQY_CDP_URL ?? 'http://127.0.0.1:9223';
if (![reviewUrl, wsUrl, serverBase, account, password, character].every(Boolean)) {
  throw new Error('player-action browser fixture environment is incomplete');
}

const outputDir = resolve(process.env.XLQY_BROWSER_OUTPUT
  ?? 'artifacts/world/player-action/latest');
await mkdir(outputDir);
const frameDir = resolve(outputDir, 'frames');
await mkdir(frameDir, { recursive: true });
const pwrightDir = resolve(outputDir, 'pwright');
await mkdir(pwrightDir);

const url = new URL(reviewUrl);
for (const [key, value] of [
  ['account', account], ['password', password], ['char', character],
  ['debug-simulation', '1'], ['ws-url', wsUrl], ['server-http-base', serverBase],
  ['asset-base', staticAssetBase(serverBase)], ['locale', 'zh'], ['e2e-run', randomUUID()],
]) url.searchParams.set(key, value);

const execFileAsync = promisify(execFile);
await execFileAsync(e2eChrome, ['start']);
await execFileAsync(e2eChrome, ['status']);
await execFileAsync('pwright', ['--cdp', cdpUrl, 'open', url.toString()], {
  cwd: pwrightDir,
});
const browser = await chromium.connectOverCDP(cdpUrl);
const page = browser.contexts().flatMap((context) => context.pages())
  .find((candidate) => candidate.url() === url.toString());
if (!page) throw new Error(`Pwright-opened player-action page not found: ${url}`);
await page.setViewportSize({ width: 800, height: 600 });
const errors = [];
page.on('pageerror', (error) => errors.push(String(error)));
page.on('console', (message) => {
  if (message.type() === 'error' && !message.text().startsWith('Failed to load resource:')) {
    errors.push(message.text());
  }
});

const render = () => page.evaluate(() => JSON.parse(window.xlqy_render()));
const clock = createClock(page, serverBase);
const checkpoints = [];
const snapshots = [];
async function checkpoint(id, title) {
  const state = await render();
  const screenshot = `${id}.png`;
  await page.screenshot({ path: resolve(outputDir, screenshot), type: 'png' });
  checkpoints.push({ id, title, screenshot, player: state.player, entities: state.entities });
}

let fatal = null;
let attackSample = null;
let attackName = null;
let capturedAttackPhaseMs = null;
try {
  await page.waitForFunction((name) => {
    try {
      const state = JSON.parse(window.xlqy_render());
      return window.xlqy_ready === true && state.player?.name === name
        && state.player?.sprite_drawn === true && state.map?.cells_drawn > 0;
    } catch { return false; }
  }, character, { timeout: 120_000 });
  await waitForActorAssets(page, { timeout: 120_000, label: 'player-action E2E actor asset gate' });
  await page.evaluate(() => window.xlqy_debug?.(true));
  await checkpoint('01-ready', '人物站立动作');

  await clock.pause();
  await page.evaluate(() => window.xlqy_cmd('setupbaractors'));
  await page.waitForFunction(() => JSON.parse(window.xlqy_render()).entities
    ?.some((entity) => entity.id === 'entity/npc-spawn/debug-preview/bar-monster'
      && entity.kind === 'enemy' && entity.rendered_as === 'sprite'), null, { timeout: 30_000 });
  await checkpoint('02-target-ready', '真实敌人已进入普通攻击范围');

  await page.evaluate(() => window.xlqy_cmd(
    'clickid entity/npc-spawn/debug-preview/bar-monster'));
  for (let waitMs = 0; waitMs <= 15_000; waitMs += 20) {
    const state = await render();
    if (state.player?.action === '攻01' || state.player?.action === '攻02') {
      attackSample = state;
      attackName = state.player.action;
      capturedAttackPhaseMs = state.player.action_phase_ms;
      break;
    }
    await clock.advance(20);
  }
  if (!attackSample) throw new Error('accepted basic attack never entered player 攻01/攻02 action');
  await checkpoint('03-attacking', `服务器接受普通攻击后人物播放${attackName}`);

  for (let logicalMs = 0; logicalMs <= 800; logicalMs += 20) {
    if (logicalMs > 0) await clock.advance(20);
    const state = await render();
    const file = `frame-${String(snapshots.length).padStart(4, '0')}.png`;
    await page.screenshot({ path: resolve(frameDir, file), type: 'png' });
    snapshots.push({
      logicalMs,
      file: `frames/${file}`,
      action: state.player?.action,
      actionFrame: state.player?.action_frame,
      actionPhaseMs: state.player?.action_phase_ms,
      frameUrl: state.player?.frame_url,
      timeline: state.timeline ?? null,
    });
  }
  if (snapshots.at(-1)?.action !== '站立') {
    throw new Error(`attack did not finish at 800ms: ${JSON.stringify(snapshots.at(-1))}`);
  }
  await checkpoint('04-recovered', '攻击动作结束后恢复站立');
} catch (error) {
  fatal = error;
  errors.push(error.stack ?? String(error));
} finally {
  await clock.resume().catch((error) => errors.push(`clock resume: ${error}`));
  await page.close().catch((error) => errors.push(`page close: ${error}`));
  await browser.close();
}

const ready = checkpoints.find((entry) => entry.id === '01-ready');
const attacking = checkpoints.find((entry) => entry.id === '03-attacking');
const recovered = checkpoints.find((entry) => entry.id === '04-recovered');
const timelineBaseSeconds = snapshots[0]?.timeline?.seconds;
const timelineExact = snapshots.length === 41 && snapshots.every((entry) => {
  const expectedPhase = capturedAttackPhaseMs + entry.logicalMs;
  const clockExact = entry.timeline?.paused === true
    && Math.abs((entry.timeline.seconds - timelineBaseSeconds) * 1_000 - entry.logicalMs) < 1;
  if (expectedPhase >= 800) {
    return clockExact && entry.action === '站立'
      && entry.actionFrame == null && entry.actionPhaseMs == null;
  }
  // Generated player frame URLs are plain paths without the old ?a=&f=
  // query, so the frame is read from the typed action projection alone.
  return clockExact && entry.action === attackName
    && entry.actionFrame === Math.floor(expectedPhase / 80)
    && entry.actionPhaseMs === expectedPhase
    && Boolean(entry.frameUrl);
});
const assertions = {
  noHarnessFailure: fatal == null,
  noBrowserErrors: errors.length === 0,
  acceptedAttackUsesOriginalVariant: attacking?.player?.action === attackName
    && (attackName === '攻01' || attackName === '攻02'),
  attackUsesDifferentSpriteFrame: Boolean(attacking?.player?.frame_url)
    && attacking.player.frame_url !== ready?.player?.frame_url,
  exactTwentyMsSnapshot: timelineExact,
  tenSourceFramesAtEightyMsEach: new Set(snapshots
    .filter((entry) => entry.action === attackName)
    .map((entry) => entry.actionFrame)).size === 10,
  actionReturnsToStanding: recovered?.player?.action === '站立',
  nativeLosslessEvidence: checkpoints.length === 4 && snapshots.length === 41,
};
const passed = Object.values(assertions).every(Boolean);
const report = { schemaVersion: 1, suite: 'world/player-action', passed, attackName,
  capturedAttackPhaseMs,
  stepMs: 20, assertions, errors, checkpoints, snapshots };
await writeFile(resolve(outputDir, 'report.json'), `${JSON.stringify(report, null, 2)}\n`);
const esc = (value) => String(value).replaceAll('&', '&amp;').replaceAll('<', '&lt;')
  .replaceAll('>', '&gt;').replaceAll('"', '&quot;');
const cards = checkpoints.map((entry) => `<article><h2>${esc(entry.title)}</h2><img src="${entry.screenshot}" alt="${esc(entry.title)}"><details><summary>查看状态</summary><pre>${esc(JSON.stringify({ player: entry.player, entities: entry.entities }, null, 2))}</pre></details></article>`).join('\n');
await writeFile(resolve(outputDir, 'index.html'), `<!doctype html><html lang="zh-CN"><head><meta charset="utf-8"><base href="./"><title>World / 人物动作 E2E</title><style>:root{color-scheme:dark}body{margin:24px;background:#0d1117;color:#e6edf3;font:14px/1.45 system-ui,sans-serif}.summary{color:${passed ? '#3fb950' : '#f85149'}}.animation{display:block;width:800px;max-width:100%;height:auto;background:#000;image-rendering:pixelated;border:1px solid #30363d}main{display:grid;grid-template-columns:repeat(2,minmax(0,1fr));gap:16px;margin-top:20px}article{padding:14px;background:#161b22;border:1px solid #30363d;border-radius:8px}article img{width:100%;height:auto;background:#000}details{margin-top:12px}pre{white-space:pre-wrap;overflow-wrap:anywhere;max-height:28rem;overflow:auto}</style></head><body><h1>World / 人物动作</h1><p class="summary">${passed ? 'PASS' : 'FAIL'} · 原版 ${esc(attackName)} · 10帧×80ms · 20ms debug-lock GIF</p><img class="animation" src="animation.gif" width="800" height="600" alt="${esc(attackName)} 20ms tick 攻击动画"><main>${cards}</main><details><summary>查看逐 tick typed 状态 · ${snapshots.length}帧</summary><pre>${esc(JSON.stringify(snapshots, null, 2))}</pre></details></body></html>`);
console.log(JSON.stringify({ passed, assertions, errors, outputDir }, null, 2));
if (!passed) process.exitCode = 1;
