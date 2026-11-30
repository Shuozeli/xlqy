import { execFile } from 'node:child_process';
import { mkdir, rm, writeFile } from 'node:fs/promises';
import { resolve } from 'node:path';
import { promisify } from 'node:util';
import { chromium } from 'playwright';
import { installCdpTargetFilter } from './scenario-review/cdp-target-filter.mjs';

installCdpTargetFilter();
import { waitForActorAssets } from './e2e/actor-asset-gate.mjs';
import { createClock } from './scenario-review/clock.mjs';
import { renderedFrames } from './scenario-review/browser.mjs';
import { pinLocale } from './e2e/page-url.mjs';

const runFile = promisify(execFile);
const reviewUrl = process.env.XLQY_REVIEW_URL;
const wsUrl = process.env.XLQY_SCENARIO_WS_URL;
const serverBase = process.env.XLQY_SCENARIO_SERVER_HTTP_BASE;
const password = process.env.XLQY_PASSWORD;
const cdpUrl = process.env.XLQY_CDP_URL ?? 'http://127.0.0.1:9222';
if (![reviewUrl, wsUrl, serverBase, password].every(Boolean)) {
  throw new Error('resource actor variant browser environment is incomplete');
}

const outputDir = resolve(process.env.XLQY_BROWSER_OUTPUT
  ?? 'artifacts/resources/complete-showcase/actor-variants');
const timeout = Number.parseInt(process.env.XLQY_READY_TIMEOUT_MS ?? '45000', 10);
await rm(outputDir, { recursive: true, force: true });
await mkdir(outputDir, { recursive: true });

const origin = { map: '天乾', x: 1878, y: 892 };
const variants = [
  { id: 'warrior-male', label: '武士男', account: 'showcase-warrior-male-acct', character: '资源武男' },
  { id: 'warrior-female', label: '武士女', account: 'showcase-warrior-female-acct', character: '资源武女' },
  { id: 'taoist-male', label: '道士男', account: 'showcase-taoist-male-acct', character: '资源道男' },
  { id: 'taoist-female', label: '道士女', account: 'showcase-taoist-female-acct', character: '资源道女' },
  { id: 'scholar-male', label: '法师男', account: 'showcase-scholar-male-acct', character: '资源儒男' },
  { id: 'scholar-female', label: '法师女', account: 'showcase-scholar-female-acct', character: '资源儒女' },
];
const modes = [
  { id: 'dig', title: '挖矿', skillId: '生活/挖矿', actorAction: '采矿', accent: '#d8b468' },
  { id: 'gather', title: '摘取', skillId: '生活/采集', actorAction: '采集', accent: '#8fd18a' },
  { id: 'peel', title: '剥取', skillId: '生活/剥取', actorAction: '采集', accent: '#d99595' },
];

function playerUrl(variant) {
  const url = new URL(reviewUrl);
  for (const [key, value] of [
    ['account', variant.account],
    ['password', password],
    ['char', variant.character],
    ['debug-simulation', '1'],
    ['ws-url', wsUrl],
    ['server-http-base', serverBase],
  ]) url.searchParams.set(key, value);
  return url.toString();
}

function showcaseUrl(mode) {
  const url = new URL('/debug/simulation/resources/showcase', serverBase);
  for (const [key, value] of [
    ['map', origin.map], ['x', String(origin.x)], ['y', String(origin.y)],
    ['mode', mode.id], ['index', '0'],
  ]) url.searchParams.set(key, value);
  return url;
}

function targetId(mode) {
  return `entity/npc-spawn/debug-resource-showcase/${mode.id}/000`;
}

async function arrange(mode) {
  const response = await fetch(showcaseUrl(mode), { method: 'POST' });
  if (!response.ok) throw new Error(`arrange ${mode.id} failed: ${response.status} ${await response.text()}`);
}

async function renderState(page) {
  return page.evaluate(() => JSON.parse(window.xlqy_render()));
}

async function waitFor(page, predicate, waitMs = 5_000) {
  const deadline = Date.now() + waitMs;
  while (Date.now() < deadline) {
    const state = await renderState(page);
    if (predicate(state)) return state;
    await new Promise((done) => setTimeout(done, 25));
  }
  const state = await renderState(page);
  throw new Error(`timed out with render ${JSON.stringify({
    player: state.player,
    lastActionSeq: state.last_action_seq,
    lastAction: state.last_action,
    castPreparation: state.cast_preparation,
    target: state.entities?.find((entity) => entity.id.includes('debug-resource-showcase')),
  })}`);
}

async function clickTarget(page, id) {
  const point = await page.evaluate((target) => {
    const state = JSON.parse(window.xlqy_render());
    const entity = state.entities?.find((candidate) => candidate.id === target);
    if (!entity) throw new Error(`missing target ${target}`);
    // Aim at the body: KmObj::PtInObj's box is m_Y-80..m_Y with strict bounds
    // (object_selection.rs), so the feet row itself can fall through to the ground.
    return { x: 400 + entity.screen_x, y: 300 + entity.screen_y - 24 };
  }, id);
  const canvas = page.locator('#game');
  const bounds = await canvas.boundingBox();
  if (!bounds) throw new Error('game canvas has no bounds');
  const scale = Math.min(bounds.width / 800, bounds.height / 600);
  const position = {
    x: (bounds.width - 800 * scale) / 2 + point.x * scale,
    y: (bounds.height - 600 * scale) / 2 + point.y * scale,
  };
  await canvas.hover({ position });
  await renderedFrames(page);
  await canvas.click({ position, delay: 40 });
}

async function showOverlay(page, mode, variant, fraction, frame) {
  await page.evaluate((details) => {
    let overlay = document.getElementById('xlqy-resource-variant-overlay');
    if (!overlay) {
      overlay = document.createElement('section');
      overlay.id = 'xlqy-resource-variant-overlay';
      Object.assign(overlay.style, {
        position: 'fixed', left: '14px', top: '34px', zIndex: '2147483647',
        minWidth: '290px', padding: '10px 13px', color: '#f6f0dd',
        background: 'rgba(9,13,12,.9)', border: '1px solid',
        boxShadow: '0 3px 18px rgba(0,0,0,.55)',
        font: '600 14px/1.5 -apple-system, BlinkMacSystemFont, "PingFang SC", sans-serif',
        pointerEvents: 'none', whiteSpace: 'pre-wrap',
      });
      document.body.appendChild(overlay);
    }
    overlay.style.borderColor = details.accent;
    overlay.textContent = `${details.mode} · ${details.variant}\n`
      + `原版人物动作：${details.action} · 帧 ${details.frame}\n`
      + `原版读条：${Math.round(details.fraction * 100)}% / 5 秒`;
    document.getElementById('boot')?.remove();
  }, {
    mode: mode.title,
    variant: variant.label,
    action: mode.actorAction,
    accent: mode.accent,
    fraction,
    frame,
  });
}

function concatEscape(path) {
  return path.replaceAll("'", "'\\''");
}

async function makeGif(mode, frames) {
  const concatFile = resolve(outputDir, `${mode.id}.ffconcat`);
  const lines = ['ffconcat version 1.0'];
  for (const frame of frames) {
    lines.push(`file '${concatEscape(frame)}'`, 'duration 0.28');
  }
  lines.push(`file '${concatEscape(frames.at(-1))}'`);
  await writeFile(concatFile, `${lines.join('\n')}\n`);
  const gif = resolve(outputDir, `${mode.id}-${mode.title}-six-actors.gif`);
  await runFile('ffmpeg', [
    '-hide_banner', '-loglevel', 'error', '-y', '-f', 'concat', '-safe', '0', '-i', concatFile,
    '-vf', 'fps=10,scale=640:-1:flags=lanczos,split[s0][s1];[s0]palettegen=max_colors=128[p];[s1][p]paletteuse=dither=bayer',
    gif,
  ]);
  return gif;
}

const browser = await chromium.connectOverCDP(cdpUrl);
const report = [];
for (const mode of modes) {
  const modeFrames = [];
  const observations = [];
  for (const variant of variants) {
    // Arrange
    await arrange(mode);
    const context = await browser.newContext({ viewport: { width: 800, height: 600 }, deviceScaleFactor: 1 });
    const page = await context.newPage();
    const cdp = await context.newCDPSession(page);
    await cdp.send('Network.enable');
    await cdp.send('Network.setCacheDisabled', { cacheDisabled: true });
    const errors = [];
    page.on('pageerror', (error) => errors.push(`pageerror: ${error}`));
    page.on('console', (message) => {
      if (message.type() === 'error' && !message.text().startsWith('Failed to load resource:')) {
        errors.push(`console: ${message.text()}`);
      }
    });
    await page.goto(pinLocale(playerUrl(variant)), { waitUntil: 'domcontentloaded', timeout });
    const id = targetId(mode);
    await page.waitForFunction(({ character, target }) => {
      try {
        const state = JSON.parse(window.xlqy_render());
        return window.xlqy_ready === true
          && state.hud?.name === character
          && state.frame_rendered === true
          && state.map?.cells_drawn > 0
          && state.entities?.some((entity) => entity.id === target && entity.has_sprite);
      } catch { return false; }
    }, { character: variant.character, target: id }, { timeout });
    await waitForActorAssets(page, { timeout, label: `${variant.character} resource-variant E2E actor asset gate` });
    await page.evaluate(() => window.xlqy_debug?.(true));
    const clock = createClock(page, serverBase);
    await clock.pause();
    const before = await renderState(page);

    // Act
    await clickTarget(page, id);
    const preparing = await waitFor(page, (state) =>
      state.last_action_seq > before.last_action_seq
        && state.last_action?.target_id === id
        && state.last_action?.reason === 'preparing'
        && state.cast_preparation?.skill_id === mode.skillId
        && state.cast_preparation?.actor_action === mode.actorAction
        && state.cast_preparation?.duration_ms === 5_000
        && state.player?.action === mode.actorAction
        && state.player?.action_phase === 'resource-loop');
    const retainedFrames = [];
    const preparationStates = [];
    for (const delta of [400, 800, 800, 1_200, 1_200]) {
      await clock.advance(delta);
      await renderedFrames(page);
      const state = await renderState(page);
      preparationStates.push(state);
      await showOverlay(page, mode, variant, state.cast_preparation.fraction, state.player.action_frame);
      const path = resolve(outputDir, `${mode.id}-${variant.id}-${String(retainedFrames.length).padStart(2, '0')}.png`);
      await page.screenshot({ path, type: 'png' });
      retainedFrames.push(path);
      modeFrames.push(path);
    }
    await clock.advance(600);
    const completed = await waitFor(page, (state) =>
      state.last_action_seq > preparing.last_action_seq && [3, 4].includes(state.last_action?.result_code));

    // Assert
    const afterCompletion = await renderState(page);
    const actionFrames = preparationStates.map((state) => state.player?.action_frame);
    const fractions = preparationStates.map((state) => state.cast_preparation?.fraction);
    const assertions = {
      noBrowserErrors: errors.length === 0,
      retainedNativeSequence: retainedFrames.length === 5,
      originalDuration: preparing.cast_preparation?.duration_ms === 5_000,
      originalAction: preparing.player?.action === mode.actorAction,
      actionFramesObserved: actionFrames.every(Number.isInteger),
      actionRemainsInSourceLoop: preparationStates.every((state) =>
        state.player?.action === mode.actorAction
          && state.player?.action_phase === 'resource-loop'
          && state.player?.sprite_drawn === true),
      readBarAdvances: fractions.every((fraction, index) => Number.isFinite(fraction)
        && fraction > (index === 0 ? 0 : fractions[index - 1])),
      completionClearsReadBar: afterCompletion.cast_preparation == null,
    };
    observations.push({
      mode: mode.id,
      variant: variant.id,
      character: variant.character,
      actorAction: mode.actorAction,
      firstFrameUrl: preparing.player?.frame_url,
      actionFrames,
      fractions,
      preparingFrames: retainedFrames.length,
      completed: [3, 4].includes(completed.last_action?.result_code),
      assertions,
      passed: Object.values(assertions).every(Boolean),
      errors,
    });
    await context.close();
  }
  const uniqueActorSprites = new Set(observations.map((entry) => entry.firstFrameUrl)).size;
  const gif = await makeGif(mode, modeFrames);
  report.push({
    mode: mode.id,
    title: mode.title,
    actorAction: mode.actorAction,
    gif,
    uniqueActorSprites,
    passed: uniqueActorSprites === 6 && observations.every((entry) => entry.passed),
    observations,
  });
}

await browser.close();
const passed = report.every((entry) => entry.passed);
await writeFile(resolve(outputDir, 'report.json'), `${JSON.stringify({
  schemaVersion: 1,
  suite: 'resources/source-action-six-actor-matrix',
  passed,
  report,
}, null, 2)}\n`);
process.stdout.write(`${JSON.stringify({
  passed,
  modes: report.map(({ mode, title, actorAction, gif, uniqueActorSprites, passed: ok }) => ({
    mode, title, actorAction, gif, uniqueActorSprites, passed: ok,
  })),
}, null, 2)}\n`);
if (!passed) process.exitCode = 1;
