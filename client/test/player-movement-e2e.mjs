import { chromium } from 'playwright';
import { mkdir, writeFile } from 'node:fs/promises';
import { resolve } from 'node:path';

const baseUrl = process.env.XLQY_REVIEW_URL;
if (!baseUrl) throw new Error('XLQY_REVIEW_URL is required');
const outputDir = resolve(process.env.XLQY_REVIEW_OUTPUT ?? 'artifacts/player-movement/latest');
const viewport = { width: 1280, height: 800 };
await mkdir(outputDir, { recursive: true });

const browser = await chromium.launch({
  headless: true,
  args: ['--no-sandbox', '--enable-unsafe-swiftshader', '--use-angle=swiftshader', '--ignore-gpu-blocklist'],
});
const page = await browser.newPage({ viewport });
const consoleLines = [];
const browserErrors = [];
const pageErrors = [];
const networkFailures = [];
const httpErrors = [];
page.on('console', (message) => {
  consoleLines.push(message.text());
  if (message.type() === 'error') browserErrors.push(message.text());
});
page.on('pageerror', (error) => {
  pageErrors.push(error.message);
  browserErrors.push(error.message);
});
page.on('requestfailed', (request) => networkFailures.push({
  url: request.url(),
  error: request.failure()?.errorText ?? 'request failed',
}));
page.on('response', (response) => {
  if (response.status() >= 400) httpErrors.push({ url: response.url(), status: response.status() });
});

const state = () => page.evaluate(() => JSON.parse(window.xlqy_render()));
const point = (render) => ({ x: render.player.predicted[0], y: render.player.predicted[1] });
const distance = (left, right) => Math.hypot(left.x - right.x, left.y - right.y);
const sleep = (ms) => new Promise((done) => setTimeout(done, ms));

async function waitReady() {
  await page.waitForFunction(() => {
    try {
      const render = JSON.parse(window.xlqy_render());
      return window.xlqy_ready === true
        && render.map?.ready === true
        && render.actor_count > 0
        && Boolean(render.player?.name)
        && render.player?.sprite_drawn === true;
    } catch { return false; }
  }, null, { timeout: 120_000 });
}

async function waitForMovementFrom(before, timeoutMs = 4_000) {
  const deadline = Date.now() + timeoutMs;
  let latest = await state();
  let renderedMoving = false;
  while (Date.now() < deadline) {
    latest = await state();
    renderedMoving ||= latest.player.moving === true;
    if (distance(point(latest), before) >= 24) return { render: latest, renderedMoving };
    await sleep(50);
  }
  return { render: latest, renderedMoving };
}

async function waitForSettled(timeoutMs = 10_000) {
  const deadline = Date.now() + timeoutMs;
  let latest = await state();
  while (Date.now() < deadline) {
    latest = await state();
    const predicted = point(latest);
    const confirmed = { x: latest.player.confirmed[0], y: latest.player.confirmed[1] };
    if (!latest.player.moving && !latest.player.run_active && distance(predicted, confirmed) <= 4) {
      return latest;
    }
    await sleep(50);
  }
  return latest;
}

async function commandMove() {
  const candidates = [[256, 0], [-256, 0], [0, 128], [0, -128], [256, 128], [-256, -128]];
  const attempts = [];
  for (const [dx, dy] of candidates) {
    const beforeRender = await state();
    const before = point(beforeRender);
    const destination = [Math.round(before.x + dx), Math.round(before.y + dy)];
    const logStart = consoleLines.length;
    await page.evaluate(([x, y]) => window.xlqy_cmd(`walk ${x} ${y}`), destination);
    const observed = await waitForMovementFrom(before);
    if (distance(point(observed.render), before) >= 24) {
      const settled = await waitForSettled();
      const movementLogs = consoleLines.slice(logStart)
        .filter((line) => line.includes('[fbs] move-result:'));
      attempts.push({ before, destination, after: point(observed.render), settled: point(settled), movementLogs });
      return {
        before,
        after: point(observed.render),
        settled: point(settled),
        movementLogs,
        renderedMoving: observed.renderedMoving,
        attempts,
      };
    }
    const movementLogs = consoleLines.slice(logStart)
      .filter((line) => line.includes('[fbs] move-result:'));
    attempts.push({ before, destination, after: point(observed.render), movementLogs });
  }
  throw new Error(`no command movement candidate advanced the player\n${JSON.stringify(attempts, null, 2)}`);
}

async function pointerMove() {
  const candidates = [[180, 0], [-180, 0], [0, 110], [0, -110], [150, 90], [-150, -90]];
  const attempts = [];
  for (const [logicalX, logicalY] of candidates) {
    const beforeRender = await state();
    const before = point(beforeRender);
    const scale = Math.min(viewport.width / 800, viewport.height / 600);
    const screenX = viewport.width / 2 + logicalX * scale;
    const screenY = viewport.height / 2 + logicalY * scale;
    const logStart = consoleLines.length;
    await page.mouse.click(screenX, screenY);
    const observed = await waitForMovementFrom(before);
    if (distance(point(observed.render), before) >= 24) {
      const settled = await waitForSettled();
      const movementLogs = consoleLines.slice(logStart)
        .filter((line) => line.includes('[fbs] move-result:'));
      attempts.push({ before, screen: [screenX, screenY], after: point(observed.render), settled: point(settled), movementLogs });
      return {
        before,
        after: point(observed.render),
        settled: point(settled),
        movementLogs,
        renderedMoving: observed.renderedMoving,
        attempts,
      };
    }
    const movementLogs = consoleLines.slice(logStart)
      .filter((line) => line.includes('[fbs] move-result:'));
    attempts.push({ before, screen: [screenX, screenY], after: point(observed.render), movementLogs });
  }
  throw new Error(`no real pointer movement candidate advanced the player\n${JSON.stringify(attempts, null, 2)}`);
}

let failure = null;
let report;
try {
  await page.goto(baseUrl, { waitUntil: 'domcontentloaded', timeout: 120_000 });
  await waitReady();
  await page.evaluate(() => window.xlqy_debug?.(true));
  await page.screenshot({ path: resolve(outputDir, '01-ready.png') });
  const command = await commandMove();
  await page.screenshot({ path: resolve(outputDir, '02-command-moved.png') });
  await sleep(5_000);
  const pointer = await pointerMove();
  await page.screenshot({ path: resolve(outputDir, '03-pointer-moved-after-idle.png') });
  const final = await state();
  const confirmed = { x: final.player.confirmed[0], y: final.player.confirmed[1] };
  const predicted = point(final);
  const assertions = {
    commandMoved: distance(command.before, command.after) >= 24,
    commandRenderedMovement: command.renderedMoving,
    pointerMovedAfterIdle: distance(pointer.before, pointer.after) >= 24,
    pointerRenderedMovement: pointer.renderedMoving,
    serverAcceptedCheckpoints: [...command.movementLogs, ...pointer.movementLogs]
      .some((line) => line.includes('accepted=true')),
    predictionConfirmed: distance(predicted, confirmed) <= 4,
    noPageErrors: pageErrors.length === 0,
    noNetworkFailures: networkFailures.length === 0,
  };
  report = {
    schemaVersion: 1,
    generatedAt: new Date().toISOString(),
    passed: Object.values(assertions).every(Boolean),
    baseUrl,
    driver: 'typed console movement + real browser pointer',
    assertions,
    command,
    pointer,
    final: { predicted, confirmed, moving: final.player.moving, runActive: final.player.run_active },
    browserErrors,
    pageErrors,
    networkFailures,
    httpErrors,
    consoleTail: consoleLines.slice(-80),
  };
  if (!report.passed) throw new Error(`movement assertions failed: ${JSON.stringify(assertions)}`);
} catch (error) {
  failure = error;
  report ??= {
    schemaVersion: 1,
    generatedAt: new Date().toISOString(),
    passed: false,
    baseUrl,
    error: error.stack ?? String(error),
    browserErrors,
    pageErrors,
    networkFailures,
    httpErrors,
    consoleTail: consoleLines.slice(-80),
  };
} finally {
  await writeFile(resolve(outputDir, 'report.json'), `${JSON.stringify(report, null, 2)}\n`);
  await browser.close();
}

console.log(JSON.stringify(report, null, 2));
if (failure) throw failure;
