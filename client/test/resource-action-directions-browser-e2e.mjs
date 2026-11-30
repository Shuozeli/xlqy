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
  throw new Error('resource direction browser environment is incomplete');
}

const outputDir = resolve(process.env.XLQY_BROWSER_OUTPUT
  ?? 'artifacts/resources/complete-showcase/directions');
const timeout = Number.parseInt(process.env.XLQY_READY_TIMEOUT_MS ?? '45000', 10);
await rm(outputDir, { recursive: true, force: true });
await mkdir(outputDir, { recursive: true });

const origin = { map: '天乾', x: 1878, y: 892 };
const directions = [
  { id: 0, label: '南', dx: 0, dy: 32 },
  { id: 1, label: '西南', dx: -64, dy: 32 },
  { id: 2, label: '西', dx: -64, dy: 0 },
  { id: 3, label: '西北', dx: -64, dy: -32 },
  { id: 4, label: '北', dx: 0, dy: -32 },
  { id: 5, label: '东北', dx: 64, dy: -32 },
  { id: 6, label: '东', dx: 64, dy: 0 },
  { id: 7, label: '东南', dx: 64, dy: 32 },
];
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
    ['account', variant.account], ['password', password], ['char', variant.character],
    ['debug-simulation', '1'], ['ws-url', wsUrl], ['server-http-base', serverBase],
  ]) url.searchParams.set(key, value);
  return url.toString();
}

function showcaseUrl(mode, direction) {
  const url = new URL('/debug/simulation/resources/showcase', serverBase);
  for (const [key, value] of [
    ['map', origin.map], ['x', String(origin.x)], ['y', String(origin.y)],
    ['mode', mode.id], ['index', '0'], ['direction', String(direction.id)],
  ]) url.searchParams.set(key, value);
  return url;
}

function targetId(mode) {
  return `entity/npc-spawn/debug-resource-showcase/${mode.id}/000`;
}

async function arrange(mode, direction) {
  const response = await fetch(showcaseUrl(mode, direction), { method: 'POST' });
  if (!response.ok) throw new Error(`arrange ${mode.id}/d${direction.id} failed: ${response.status} ${await response.text()}`);
}

async function renderState(page) {
  return page.evaluate(() => JSON.parse(window.xlqy_render()));
}

// generated/player/<variant>/<action>/<direction>/<frame>/<cloth>/<weapon>.png,
// where <action> is "1" + the UTF-8 hex of the clip name ("0" = standing).
function drawnFrameMatchesPose(player) {
  const parts = String(player?.frame_url ?? '').split('?')[0].split('/');
  const action = player?.action === '站立' || !player?.action
    ? '0'
    : `1${Buffer.from(player.action, 'utf8').toString('hex')}`;
  return parts.at(-5) === action && parts.at(-4) === String(player?.direction);
}

async function waitFor(page, predicate, waitMs = 5_000) {
  const deadline = Date.now() + waitMs;
  while (Date.now() < deadline) {
    await page.evaluate(() => window.xlqy_time?.('advance', 0));
    await renderedFrames(page);
    const state = await renderState(page);
    if (predicate(state)) return state;
  }
  const state = await renderState(page);
  if (predicate(state)) return state;
  throw new Error(`direction wait timed out ${JSON.stringify({
    player: state.player,
    lastActionSeq: state.last_action_seq,
    lastAction: state.last_action,
    castPreparation: state.cast_preparation,
  })}`);
}

async function clickTarget(page, id) {
  const point = await page.evaluate((target) => {
    const state = JSON.parse(window.xlqy_render());
    const entity = state.entities?.find((candidate) => candidate.id === target);
    if (!entity) throw new Error(`missing direction target ${target}`);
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

async function showOverlay(page, mode, variant, direction, state) {
  await page.evaluate((details) => {
    let overlay = document.getElementById('xlqy-resource-direction-overlay');
    if (!overlay) {
      overlay = document.createElement('section');
      overlay.id = 'xlqy-resource-direction-overlay';
      Object.assign(overlay.style, {
        position: 'fixed', left: '14px', top: '34px', zIndex: '2147483647',
        minWidth: '300px', padding: '10px 13px', color: '#f6f0dd',
        background: 'rgba(9,13,12,.9)', border: '1px solid',
        boxShadow: '0 3px 18px rgba(0,0,0,.55)',
        font: '600 14px/1.5 -apple-system, BlinkMacSystemFont, "PingFang SC", sans-serif',
        pointerEvents: 'none', whiteSpace: 'pre-wrap',
      });
      document.body.appendChild(overlay);
    }
    overlay.style.borderColor = details.accent;
    overlay.textContent = `${details.mode} · ${details.variant}\n`
      + `朝向 ${details.direction}（源方向 ${details.directionId}）\n`
      + `${details.action} · 帧 ${details.frame} · 读条 ${details.percent}%`;
    document.getElementById('boot')?.remove();
  }, {
    mode: mode.title,
    variant: variant.label,
    direction: direction.label,
    directionId: direction.id,
    action: mode.actorAction,
    frame: state.player.action_frame,
    percent: Math.round(state.cast_preparation.fraction * 100),
    accent: mode.accent,
  });
}

function concatEscape(path) {
  return path.replaceAll("'", "'\\''");
}

async function makeGif(mode, frames) {
  const concatFile = resolve(outputDir, `${mode.id}.ffconcat`);
  const lines = ['ffconcat version 1.0'];
  for (const frame of frames) lines.push(`file '${concatEscape(frame)}'`, 'duration 0.38');
  lines.push(`file '${concatEscape(frames.at(-1))}'`);
  await writeFile(concatFile, `${lines.join('\n')}\n`);
  const gif = resolve(outputDir, `${mode.id}-${mode.title}-six-actors-eight-directions.gif`);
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
    await arrange(mode, directions[0]);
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
          && state.entities?.some((entity) => entity.id === target && entity.has_sprite);
      } catch { return false; }
    }, { character: variant.character, target: id }, { timeout });
    await waitForActorAssets(page, { timeout, label: `${variant.character} resource-direction E2E actor asset gate` });
    await page.evaluate(() => window.xlqy_debug?.(true));
    const clock = createClock(page, serverBase);
    await clock.pause();
    const directionUrls = new Set();

    for (const direction of directions) {
      // Arrange
      await arrange(mode, direction);
      const arranged = await waitFor(page, (state) => state.entities?.some((entity) =>
        entity.id === id
          && entity.world_x === origin.x + direction.dx
          && entity.world_y === origin.y + direction.dy));
      // Act
      await clickTarget(page, id);
      await clock.advanceClients();
      const preparing = await waitFor(page, (state) => state.cast_preparation != null);
      await clock.advance(1_600);
      // Player frames stream on demand (this harness disables the HTTP
      // cache) and the renderer keeps drawing the last loaded frame until the
      // requested one arrives: the first 剥取 observation after a page load
      // still drew the previous standing frame (action 0, direction 7) while
      // the pose was already 采集 direction 0. Capture once the drawn frame
      // is the current pose's own frame.
      const evidence = await waitFor(page, (state) => state.cast_preparation?.fraction >= 0.3
        && drawnFrameMatchesPose(state.player));
      await showOverlay(page, mode, variant, direction, evidence);
      const path = resolve(outputDir, `${mode.id}-${variant.id}-d${direction.id}.png`);
      await page.screenshot({ path, type: 'png' });
      modeFrames.push(path);
      directionUrls.add(evidence.player.frame_url);
      await clock.advance(3_400);
      const completed = await waitFor(page, (state) =>
        state.last_action_seq > preparing.last_action_seq
          && [3, 4].includes(state.last_action?.result_code)
          && state.cast_preparation == null);

      // Assert
      const assertions = {
        targetAtDirectionVector: arranged.entities?.some((entity) =>
          entity.id === id
            && entity.screen_x === direction.dx
            && entity.screen_y === direction.dy),
        acceptedRealPointer: preparing.last_action?.target_id === id,
        sourceDirection: evidence.player?.direction === direction.id,
        // Generated player frames are plain paths now:
        // generated/player/<variant>/<action>/<direction>/<frame>/<cloth>/<weapon>.png
        directionSpriteRequested: String(evidence.player.frame_url ?? '').split('?')[0].split('/').at(-4)
          === String(direction.id),
        originalAction: evidence.player?.action === mode.actorAction,
        originalReadBar: evidence.cast_preparation?.duration_ms === 5_000,
        completed: [3, 4].includes(completed.last_action?.result_code),
        noBrowserErrors: errors.length === 0,
      };
      observations.push({
        mode: mode.id,
        variant: variant.id,
        character: variant.character,
        direction: direction.id,
        directionLabel: direction.label,
        frameUrl: evidence.player.frame_url,
        assertions,
        passed: Object.values(assertions).every(Boolean),
      });
    }
    for (const entry of observations.slice(-directions.length)) {
      entry.assertions.allEightDirectionSpriteUrls = directionUrls.size === 8;
      entry.passed = Object.values(entry.assertions).every(Boolean);
    }
    await context.close();
  }
  const gif = await makeGif(mode, modeFrames);
  const modeObservations = observations.filter((entry) => entry.mode === mode.id);
  report.push({
    mode: mode.id,
    title: mode.title,
    actorAction: mode.actorAction,
    gif,
    observationCount: modeObservations.length,
    passed: modeObservations.length === 48 && modeObservations.every((entry) => entry.passed),
    observations: modeObservations,
  });
}

await browser.close();
const passed = report.every((entry) => entry.passed);
await writeFile(resolve(outputDir, 'report.json'), `${JSON.stringify({
  schemaVersion: 1,
  suite: 'resources/six-actors-eight-directions',
  passed,
  totalObservations: report.reduce((total, entry) => total + entry.observationCount, 0),
  report,
}, null, 2)}\n`);
process.stdout.write(`${JSON.stringify({
  passed,
  totalObservations: report.reduce((total, entry) => total + entry.observationCount, 0),
  modes: report.map(({ mode, title, actorAction, observationCount, passed: ok, gif }) => ({
    mode, title, actorAction, observationCount, passed: ok, gif,
  })),
}, null, 2)}\n`);
if (!passed) process.exitCode = 1;
