import { mkdir, rm, writeFile } from 'node:fs/promises';
import { resolve } from 'node:path';
import { chromium } from 'playwright';
import { waitForActorAssets } from './e2e/actor-asset-gate.mjs';
import { pinLocale } from './e2e/page-url.mjs';

const reviewUrl = process.env.XLQY_REVIEW_URL;
const wsUrl = process.env.XLQY_SCENARIO_WS_URL;
const serverHttpBase = process.env.XLQY_SCENARIO_SERVER_HTTP_BASE;
const account = process.env.XLQY_ACCOUNT;
const password = process.env.XLQY_PASSWORD;
const character = process.env.XLQY_CHARACTER;
if (!reviewUrl || !wsUrl || !serverHttpBase || !account || !password || !character) {
  throw new Error('dialogue input browser fixture environment is incomplete');
}

const outputDir = resolve(process.env.XLQY_BROWSER_OUTPUT ?? 'artifacts/dialogue-input-browser-e2e/latest');
const timeout = Number.parseInt(process.env.XLQY_READY_TIMEOUT_MS ?? '90000', 10);
await rm(outputDir, { recursive: true, force: true });
await mkdir(outputDir, { recursive: true });

const browser = await chromium.launch({
  headless: true,
  executablePath: process.env.XLQY_CHROMIUM_PATH || undefined,
  args: ['--no-sandbox', '--enable-unsafe-swiftshader', '--use-angle=swiftshader'],
});
const context = await browser.newContext({
  viewport: { width: 800, height: 600 },
  deviceScaleFactor: 1,
});
const page = await context.newPage();
const errors = [];
const actions = [];
const checkpoints = [];
page.on('pageerror', (error) => errors.push(String(error)));
page.on('console', (message) => {
  if (message.type() === 'error' && !message.text().startsWith('Failed to load resource:')) {
    errors.push(message.text());
  }
});

const url = new URL(reviewUrl);
url.searchParams.set('account', account);
url.searchParams.set('password', password);
url.searchParams.set('char', character);
url.searchParams.set('debug-simulation', '1');
url.searchParams.set('ws-url', wsUrl);
url.searchParams.set('server-http-base', serverHttpBase);

const render = () => page.evaluate(() => JSON.parse(window.xlqy_render()));
const uiState = () => page.evaluate(() => JSON.parse(window.xlqy_ui_state()));
const nextFrames = () => page.evaluate(() => new Promise((done) => {
  requestAnimationFrame(() => requestAnimationFrame(done));
}));

async function waitReady() {
  await page.waitForFunction((name) => {
    try {
      const value = JSON.parse(window.xlqy_render());
      return window.xlqy_ready === true && value.hud?.name === name
        && value.map?.cells_drawn > 0 && value.sprites_ready > 0;
    } catch { return false; }
  }, character, { timeout });
  await waitForActorAssets(page, { timeout, label: 'dialogue E2E actor asset gate' });
  await page.evaluate(() => window.xlqy_debug?.(true));
}

async function scenarioAction(command) {
  actions.push({ driver: 'typed-scenario-action', command });
  await page.evaluate((value) => window.xlqy_ui(value), command);
  await nextFrames();
}

async function pointer(id, command) {
  const center = await page.evaluate((semanticId) => {
    const node = (JSON.parse(window.xlqy_render()).ui_trace?.nodes ?? [])
      .find((entry) => entry.id === semanticId);
    if (!node?.visible || !node.rect) throw new Error(`missing pointer target ${semanticId}`);
    return [(node.rect.x + node.rect.width / 2) / 100,
      (node.rect.y + node.rect.height / 2) / 100];
  }, id);
  const canvas = page.locator('#game');
  const bounds = await canvas.boundingBox();
  if (!bounds) throw new Error('dialogue game canvas has no pointer bounds');
  const scale = Math.min(bounds.width / 800, bounds.height / 600);
  const position = {
    x: (bounds.width - 800 * scale) / 2 + center[0] * scale,
    y: (bounds.height - 600 * scale) / 2 + center[1] * scale,
  };
  await canvas.hover({ position });
  await nextFrames();
  await canvas.click({ position, delay: 50 });
  await nextFrames();
  actions.push({ driver: 'real-pointer', command, pointerTarget: id, logicalCenter: center });
}

function overflow(value) {
  return (value.ui_trace?.nodes ?? []).filter((node) => {
    const size = node.components?.text_layout_size;
    return node.visible && node.components?.text_present && node.rect && size
      && (size[0] > node.rect.width || size[1] > node.rect.height);
  }).map((node) => node.id);
}

async function checkpoint(id) {
  for (let attempt = 0; attempt < 4; attempt += 1) {
    await page.waitForTimeout(50);
    await nextFrames();
  }
  const screenshot = `${id}.png`;
  await page.screenshot({ path: resolve(outputDir, screenshot), type: 'png' });
  const value = await render();
  checkpoints.push({
    id,
    screenshot,
    dialogue: value.dialogue,
    inventory: value.inventory_state,
    player: value.player,
    ui: await uiState(),
    semanticIds: value.semantic_ids,
    overflow: overflow(value),
  });
}

const hasItem = (value) => value.inventory_state?.bag?.some((item) => item.name === '奇门遁甲符');
let fatal = null;
try {
  await page.goto(pinLocale(url.toString()), { waitUntil: 'domcontentloaded', timeout });
  await waitReady();
  await pointer('hud.action.inventory', 'open:Inventory');
  if (!hasItem(await render())) throw new Error('declarative 奇门遁甲符 is absent');
  await checkpoint('00-source-item-ready');

  await scenarioAction('use:Bag:0');
  await page.waitForFunction(() => JSON.parse(window.xlqy_render()).dialogue?.kind === 5, null, { timeout });
  const first = await render();
  if (first.dialogue.text !== '输入NPC名称' || first.dialogue.allow_cancel !== true) {
    throw new Error(`unexpected source input prompt ${JSON.stringify(first.dialogue)}`);
  }
  await checkpoint('01-source-input-prompt');

  await pointer('dialogue.input.cancel', 'dialoguecancel');
  await page.waitForFunction(() => JSON.parse(window.xlqy_render()).dialogue == null, null, { timeout });
  if (!hasItem(await render())) throw new Error('input cancel consumed the selected item');
  await checkpoint('02-input-cancel-retains-item');

  const before = (await render()).player.predicted;
  await scenarioAction('use:Bag:0');
  await page.waitForFunction(() => JSON.parse(window.xlqy_render()).dialogue?.kind === 5, null, { timeout });
  await pointer('dialogue.input', 'focus:dialogue.input');
  await page.evaluate(() => window.xlqy_cmd('dialogueinputtext 智者'));
  actions.push({ driver: 'ime-bridge', command: 'dialogueinputtext 智者', composedText: '智者' });
  await nextFrames();
  await pointer('dialogue.input.confirm', 'dialoguesubmit:智者');
  await page.waitForFunction(() => {
    const value = JSON.parse(window.xlqy_render());
    return value.dialogue == null
      && !value.inventory_state?.bag?.some((item) => item.name === '奇门遁甲符');
  }, null, { timeout });
  await checkpoint('03-input-confirm-consumes-item-and-teleports');
  const after = (await render()).player.predicted;
  if (before[0] === after[0] && before[1] === after[1]) {
    throw new Error(`successful 奇门遁甲符 did not move the player from ${before}`);
  }

  await page.reload({ waitUntil: 'domcontentloaded', timeout });
  await waitReady();
  if (hasItem(await render())) throw new Error('consumed item returned after reconnect');
  await pointer('hud.action.inventory', 'open:Inventory');
  await checkpoint('04-reconnect-preserves-input-result');
} catch (error) {
  fatal = error;
  errors.push(error?.stack ?? String(error));
}

const requiredIds = [
  'dialogue.input',
  'dialogue.input.confirm',
  'dialogue.input.cancel',
];
const report = {
  schemaVersion: 1,
  passed: !fatal && errors.length === 0,
  transport: 'binary FlatBuffers WebSocket',
  screenshotScale: '800x600 native logical viewport, DPR 1',
  assertions: {
    noHarnessFailure: fatal == null,
    noBrowserErrors: errors.length === 0,
    sourcePromptExact: checkpoints.some((entry) => entry.id === '01-source-input-prompt'
      && entry.dialogue?.text === '输入NPC名称' && entry.dialogue?.allow_cancel === true),
    cancelRetainsItem: checkpoints.some((entry) => entry.id === '02-input-cancel-retains-item'
      && entry.inventory?.bag?.some((item) => item.name === '奇门遁甲符')),
    submitConsumesItem: checkpoints.some((entry) => entry.id === '03-input-confirm-consumes-item-and-teleports'
      && !entry.inventory?.bag?.some((item) => item.name === '奇门遁甲符')),
    reconnectPreservesResult: checkpoints.some((entry) => entry.id === '04-reconnect-preserves-input-result'
      && !entry.inventory?.bag?.some((item) => item.name === '奇门遁甲符')),
    visibleControlsUseRealPointer: actions.filter((entry) => entry.driver === 'real-pointer').length >= 4,
    chineseImeCompositionExplicit: actions.some((entry) => entry.driver === 'ime-bridge'
      && entry.composedText === '智者'),
    originalControlsPresent: requiredIds.every((id) => checkpoints.some((entry) => entry.semanticIds?.includes(id))),
    noTextOverflow: checkpoints.every((entry) => entry.overflow.length === 0),
  },
  errors,
  actions,
  checkpoints,
};
report.passed = report.passed && Object.values(report.assertions).every(Boolean);
await writeFile(resolve(outputDir, 'report.json'), `${JSON.stringify(report, null, 2)}\n`);
const cards = checkpoints.map((entry) => `<article><h2>${entry.id}</h2><img src="${entry.screenshot}" alt="${entry.id}"><pre>${JSON.stringify({ dialogue: entry.dialogue, inventory: entry.inventory, player: entry.player }, null, 2)}</pre></article>`).join('\n');
await writeFile(resolve(outputDir, 'index.html'), `<!doctype html><meta charset="utf-8"><title>XLQY dialogue input E2E</title><style>body{background:#181818;color:#eee;font-family:sans-serif;margin:20px}article{margin:0 0 32px}img{width:800px;max-width:100%;image-rendering:auto;border:1px solid #555}pre{white-space:pre-wrap;background:#222;padding:12px}</style><h1>XLQY dialogue input E2E — ${report.passed ? 'PASS' : 'FAIL'}</h1><pre>${JSON.stringify(report.assertions, null, 2)}</pre>${cards}`);

await context.close();
await browser.close();
if (!report.passed) process.exitCode = 1;
