import { execFile } from 'node:child_process';
import { mkdir, readFile, rm, writeFile } from 'node:fs/promises';
import { promisify } from 'node:util';
import { resolve } from 'node:path';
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
  throw new Error('complete resource showcase browser environment is incomplete');
}

const outputDir = resolve(process.env.XLQY_BROWSER_OUTPUT
  ?? 'artifacts/resources/complete-showcase/latest');
const timeout = Number.parseInt(process.env.XLQY_READY_TIMEOUT_MS ?? '45000', 10);
await rm(outputDir, { recursive: true, force: true });
await mkdir(outputDir, { recursive: true });

const gathering = JSON.parse(await readFile(
  new URL('../../data/gathering/catalogue.json', import.meta.url),
  'utf8',
));
const peeling = JSON.parse(await readFile(
  new URL('../../data/gathering/peeling.json', import.meta.url),
  'utf8',
));
const sourceCategory = (id) => gathering.categories.find((category) => category.id === id);
const declaredModes = [
  {
    id: 'dig',
    title: '挖矿',
    account: 'showcase-warrior-male-acct',
    character: '资源武男',
    skillId: '生活/挖矿',
    actorAction: '采矿',
    interaction: 'dig',
    tables: sourceCategory('dig').tables,
    accent: '#d8b468',
  },
  {
    id: 'gather',
    title: '摘取',
    account: 'showcase-warrior-male-acct',
    character: '资源武男',
    skillId: '生活/采集',
    actorAction: '采集',
    interaction: 'gather',
    tables: sourceCategory('gather').tables,
    accent: '#8fd18a',
  },
  {
    id: 'peel',
    title: '剥取',
    account: 'showcase-warrior-male-acct',
    character: '资源武男',
    skillId: '生活/剥取',
    actorAction: '采集',
    interaction: 'item',
    tables: peeling.category.tables,
    accent: '#d99595',
  },
];
const requestedMode = process.env.XLQY_SHOWCASE_MODE;
const modes = requestedMode
  ? declaredModes.filter((mode) => mode.id === requestedMode)
  : declaredModes;
if (modes.length === 0) throw new Error(`unknown resource showcase mode ${requestedMode}`);

const origin = { map: '天乾', x: 1878, y: 892 };
const browser = await chromium.connectOverCDP(cdpUrl);
const results = [];

function playerUrl(mode) {
  const url = new URL(reviewUrl);
  for (const [key, value] of [
    ['account', mode.account],
    ['password', password],
    ['char', mode.character],
    ['debug-simulation', '1'],
    ['ws-url', wsUrl],
    ['server-http-base', serverBase],
  ]) url.searchParams.set(key, value);
  return url.toString();
}

function showcaseUrl(mode, index) {
  const url = new URL('/debug/simulation/resources/showcase', serverBase);
  for (const [key, value] of [
    ['map', origin.map],
    ['x', String(origin.x)],
    ['y', String(origin.y)],
    ['mode', mode.id],
    ['index', String(index)],
  ]) url.searchParams.set(key, value);
  return url;
}

async function arrangeShowcase(mode, index) {
  const response = await fetch(showcaseUrl(mode, index), { method: 'POST' });
  if (!response.ok) {
    throw new Error(`showcase arrange ${mode.id}/${index} failed: ${response.status} ${await response.text()}`);
  }
}

async function renderState(page) {
  return page.evaluate(() => JSON.parse(window.xlqy_render()));
}

async function waitFor(page, predicate, waitMs = 4_000) {
  const startedAt = Date.now();
  while (Date.now() - startedAt < waitMs) {
    const state = await renderState(page);
    if (predicate(state)) return state;
    await new Promise((done) => setTimeout(done, 25));
  }
  return renderState(page);
}

function targetId(mode, index) {
  return `entity/npc-spawn/debug-resource-showcase/${mode.id}/${String(index).padStart(3, '0')}`;
}

async function targetPointer(page, id) {
  const observed = await page.evaluate((target) => {
    const state = JSON.parse(window.xlqy_render());
    const entity = state.entities?.find((candidate) => candidate.id === target);
    if (!entity) throw new Error(`missing focused showcase entity ${target}`);
    // Aim at the body: KmObj::PtInObj's box is m_Y-80..m_Y with strict bounds
    // (object_selection.rs), so the feet row itself can fall through to the ground.
    return { x: 400 + entity.screen_x, y: 300 + entity.screen_y - 24 };
  }, id);
  const canvas = page.locator('#game');
  const bounds = await canvas.boundingBox();
  if (!bounds) throw new Error('resource showcase canvas has no bounds');
  const scale = Math.min(bounds.width / 800, bounds.height / 600);
  return {
    canvas,
    logical: observed,
    position: {
      x: (bounds.width - 800 * scale) / 2 + observed.x * scale,
      y: (bounds.height - 600 * scale) / 2 + observed.y * scale,
    },
  };
}

async function showOverlay(page, details) {
  await page.evaluate((value) => {
    let overlay = document.getElementById('xlqy-resource-showcase-overlay');
    if (!overlay) {
      overlay = document.createElement('section');
      overlay.id = 'xlqy-resource-showcase-overlay';
      Object.assign(overlay.style, {
        position: 'fixed',
        left: '14px',
        top: '34px',
        zIndex: '2147483647',
        width: '350px',
        padding: '10px 13px',
        color: '#f6f0dd',
        background: 'linear-gradient(180deg, rgba(20,24,22,.94), rgba(8,12,11,.88))',
        border: '1px solid rgba(210,190,135,.8)',
        boxShadow: '0 3px 18px rgba(0,0,0,.55)',
        font: '600 14px/1.5 -apple-system, BlinkMacSystemFont, "PingFang SC", sans-serif',
        pointerEvents: 'none',
        whiteSpace: 'pre-wrap',
      });
      document.body.appendChild(overlay);
    }
    overlay.style.borderColor = value.accent;
    overlay.textContent = `${value.title} ${value.index}/${value.total} · ${value.name}\n`
      + `需要生活技能等级：${value.requiredLevel}\n`
      + `可能获得：${value.rewards.join('、')}\n`
      + `${value.phase}${value.outcome ? `：${value.outcome}` : ''}`;
    document.getElementById('boot')?.remove();
  }, details);
}

function safeFilename(name) {
  return name.replaceAll('/', '_').replaceAll('\\', '_');
}

function concatPath(path) {
  return path.replaceAll("'", "'\\''");
}

async function makeGif(mode, frames) {
  const concatFile = resolve(outputDir, `${mode.id}.ffconcat`);
  const lines = ['ffconcat version 1.0'];
  for (const frame of frames) {
    lines.push(`file '${concatPath(frame.path)}'`);
    lines.push(`duration ${frame.duration}`);
  }
  lines.push(`file '${concatPath(frames.at(-1).path)}'`);
  await writeFile(concatFile, `${lines.join('\n')}\n`);
  const gifPath = resolve(outputDir, `${mode.id}-${mode.title}-all.gif`);
  await runFile('ffmpeg', [
    '-hide_banner', '-loglevel', 'error', '-y',
    '-f', 'concat', '-safe', '0', '-i', concatFile,
    '-vf', 'fps=10,scale=640:-1:flags=lanczos,split[s0][s1];[s0]palettegen=max_colors=128[p];[s1][p]paletteuse=dither=bayer',
    gifPath,
  ]);
  return gifPath;
}

for (const mode of modes) {
  // Arrange
  await arrangeShowcase(mode, 0);
  const context = await browser.newContext({
    viewport: { width: 800, height: 600 },
    deviceScaleFactor: 1,
  });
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
  await page.goto(pinLocale(playerUrl(mode)), { waitUntil: 'domcontentloaded', timeout });
  await page.waitForFunction(({ character, firstTarget }) => {
    try {
      const state = JSON.parse(window.xlqy_render());
      return window.xlqy_ready === true
        && state.hud?.name === character
        && state.frame_rendered === true
        && state.map?.cells_drawn > 0
        && state.entities?.some((entity) => entity.id === firstTarget);
    } catch { return false; }
  }, { character: mode.character, firstTarget: targetId(mode, 0) }, { timeout });
  await waitForActorAssets(page, { timeout, label: `${mode.character} resource-showcase E2E actor asset gate` });
  await page.evaluate(() => window.xlqy_debug?.(true));
  const clock = createClock(page, serverBase);
  await clock.pause();
  const evidenceDir = resolve(outputDir, mode.id);
  await mkdir(evidenceDir, { recursive: true });
  const frames = [];
  const resources = [];

  for (const [index, table] of mode.tables.entries()) {
    if (index > 0) await arrangeShowcase(mode, index);
    const id = targetId(mode, index);
    const expectedRewards = table.entries
      .filter((entry) => !entry.is_level)
      .map((entry) => entry.name);
    const before = await waitFor(page, (state) => state.entities?.some((entity) =>
      entity.id === id
      && entity.world_x === origin.x + 64
      && entity.world_y === origin.y
      && entity.has_sprite === true
      && entity.rendered_as === 'sprite'
      && (mode.id === 'peel'
        ? entity.kind === 'corpse'
          && ['passive_attack', 'active_attack'].includes(entity.interaction)
        : entity.interaction === mode.interaction)));
    const entity = before.entities?.find((candidate) => candidate.id === id);
    const pointer = await targetPointer(page, id);
    await pointer.canvas.hover({ position: pointer.position });
    await renderedFrames(page);

    // Act: drive the real resource pointer and source five-second timer.
    const sequenceBefore = before.last_action_seq;
    await pointer.canvas.click({ position: pointer.position, delay: 40 });
    const preparing = await waitFor(page, (state) =>
      state.last_action_seq > sequenceBefore
        && state.last_action?.reason === 'preparing'
        && state.cast_preparation?.skill_id === mode.skillId
        && state.cast_preparation?.actor_action === mode.actorAction
        && state.player?.action === mode.actorAction
        && state.player?.action_phase === 'resource-loop');
    await clock.advance(400);
    await renderedFrames(page);
    const earlyPreparation = await renderState(page);
    await showOverlay(page, {
      title: mode.title,
      index: index + 1,
      total: mode.tables.length,
      name: table.name,
      requiredLevel: table.required_level,
      rewards: expectedRewards,
      phase: '动作',
      outcome: `${mode.actorAction}循环 · 读条 ${Math.round(earlyPreparation.cast_preparation.fraction * 100)}%`,
      accent: mode.accent,
    });
    const stem = `${String(index + 1).padStart(2, '0')}-${safeFilename(table.name)}`;
    const preparingPath = resolve(evidenceDir, `${stem}-preparing.png`);
    await page.screenshot({ path: preparingPath, type: 'png' });
    frames.push({ path: preparingPath, duration: 0.24 });

    await clock.advance(2_600);
    await renderedFrames(page);
    const midPreparation = await renderState(page);
    await showOverlay(page, {
      title: mode.title,
      index: index + 1,
      total: mode.tables.length,
      name: table.name,
      requiredLevel: table.required_level,
      rewards: expectedRewards,
      phase: '动作',
      outcome: `${mode.actorAction}循环 · 读条 ${Math.round(midPreparation.cast_preparation.fraction * 100)}%`,
      accent: mode.accent,
    });
    const midPath = resolve(evidenceDir, `${stem}-mid-preparation.png`);
    await page.screenshot({ path: midPath, type: 'png' });
    frames.push({ path: midPath, duration: 0.24 });

    await clock.advance(2_000);
    const completed = await waitFor(page, (state) =>
      state.last_action_seq > preparing.last_action_seq
        && [3, 4].includes(state.last_action?.result_code));
    const outcome = completed.last_action?.result_code === 3
      ? `获得 ${completed.last_action.item_name} ×${completed.last_action.quantity}`
      : '本次没有获得物品';
    await showOverlay(page, {
      title: mode.title,
      index: index + 1,
      total: mode.tables.length,
      name: table.name,
      requiredLevel: table.required_level,
      rewards: expectedRewards,
      phase: '结果',
      outcome,
      accent: mode.accent,
    });
    await renderedFrames(page);
    const completedPath = resolve(evidenceDir, `${stem}-completed.png`);
    await page.screenshot({ path: completedPath, type: 'png' });
    frames.push({ path: completedPath, duration: 0.52 });

    // Assert
    const assertions = {
      exactFocusedResource: entity?.name === table.name
        && entity?.world_x === origin.x + 64
        && entity?.world_y === origin.y,
      originalSpriteRendered: entity?.has_sprite === true
        && entity?.rendered_as === 'sprite'
        && Boolean(entity?.frame_url),
      typedInteraction: mode.id === 'peel'
        ? entity?.kind === 'corpse'
          && ['passive_attack', 'active_attack'].includes(entity?.interaction)
        : entity?.interaction === mode.interaction,
      realPointerDistance: entity?.screen_x === 64 && entity?.screen_y === 0,
      accepted: preparing.last_action?.target_id === id
        && preparing.last_action?.result_code === 1
        && preparing.last_action?.reason === 'preparing',
      originalActorAction: earlyPreparation.cast_preparation?.skill_id === mode.skillId
        && earlyPreparation.cast_preparation?.duration_ms === 5_000
        && earlyPreparation.cast_preparation?.actor_action === mode.actorAction
        && earlyPreparation.player?.action === mode.actorAction
        && earlyPreparation.player?.action_phase === 'resource-loop',
      originalReadBarAdvances: earlyPreparation.cast_preparation?.fraction > 0
        && earlyPreparation.cast_preparation?.fraction < 0.2
        && midPreparation.cast_preparation?.fraction > 0.5
        && midPreparation.cast_preparation?.fraction < 0.7,
      actorFrameLoops: Number.isInteger(earlyPreparation.player?.action_frame)
        && Number.isInteger(midPreparation.player?.action_frame)
        && earlyPreparation.player?.action_frame !== midPreparation.player?.action_frame,
      completedAfterFiveSeconds: completed.last_action?.target_id === id
        && [3, 4].includes(completed.last_action?.result_code),
      noMovement: JSON.stringify(preparing.player?.confirmed) === JSON.stringify(before.player?.confirmed)
        && preparing.player?.moving === false,
    };
    resources.push({
      index,
      name: table.name,
      requiredLevel: table.required_level,
      expectedRewards,
      observed: completed.last_action,
      assertions,
      passed: Object.values(assertions).every(Boolean),
    });
  }

  const gif = await makeGif(mode, frames);
  await clock.resume().catch((error) => errors.push(`clock resume: ${error}`));
  await context.close();
  results.push({
    mode: mode.id,
    title: mode.title,
    skillId: mode.skillId,
    gif,
    resourceCount: resources.length,
    passed: errors.length === 0 && resources.every((resource) => resource.passed),
    resources,
    errors,
  });
}

await browser.close();
const passed = results.every((result) => result.passed);
await writeFile(resolve(outputDir, 'report.json'), `${JSON.stringify({
  schemaVersion: 1,
  suite: 'resources/complete-showcase',
  passed,
  totalResources: results.reduce((total, result) => total + result.resourceCount, 0),
  results,
}, null, 2)}\n`);
process.stdout.write(`${JSON.stringify({
  passed,
  totalResources: results.reduce((total, result) => total + result.resourceCount, 0),
  modes: results.map(({ mode, title, resourceCount, passed: ok, gif, errors }) => ({
    mode, title, resourceCount, passed: ok, gif, errors,
  })),
}, null, 2)}\n`);
if (!passed) process.exitCode = 1;
