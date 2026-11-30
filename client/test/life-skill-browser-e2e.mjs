import { mkdir, rm, writeFile } from 'node:fs/promises';
import { resolve } from 'node:path';
import { chromium } from 'playwright';
import { waitForActorAssets } from './e2e/actor-asset-gate.mjs';

const reviewUrl = process.env.XLQY_REVIEW_URL;
const wsUrl = process.env.XLQY_SCENARIO_WS_URL;
const serverBase = process.env.XLQY_SCENARIO_SERVER_HTTP_BASE;
const account = process.env.XLQY_ACCOUNT;
const password = process.env.XLQY_PASSWORD;
const character = process.env.XLQY_CHARACTER;
if (![reviewUrl, wsUrl, serverBase, account, password, character].every(Boolean)) {
  throw new Error('life-skill browser fixture environment is incomplete');
}

const outputDir = resolve(process.env.XLQY_BROWSER_OUTPUT
  ?? 'artifacts/life-skill-browser-e2e/latest');
const timeout = Number.parseInt(process.env.XLQY_READY_TIMEOUT_MS ?? '90000', 10);
await rm(outputDir, { recursive: true, force: true });
await mkdir(outputDir, { recursive: true });

const browser = await chromium.launch({
  headless: true,
  executablePath: process.env.XLQY_CHROMIUM_PATH || undefined,
  args: ['--no-sandbox', '--enable-unsafe-swiftshader', '--use-angle=swiftshader'],
});
const context = await browser.newContext({ viewport: { width: 800, height: 600 }, deviceScaleFactor: 1 });
const page = await context.newPage();
const cdp = await context.newCDPSession(page);
const canvas = page.locator('#game');
const errors = [];
const wireLog = [];
const checkpoints = [];
const actions = [];
const hoverObservations = [];
page.on('pageerror', (error) => errors.push(`pageerror: ${error}`));
page.on('console', (message) => {
  if (message.text().startsWith('[fbs]')) wireLog.push(message.text());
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
url.searchParams.set('server-http-base', serverBase);
await page.goto(url.toString(), { waitUntil: 'domcontentloaded', timeout });
await page.waitForFunction((name) => {
  try {
    const value = JSON.parse(window.xlqy_render());
    return window.xlqy_ready === true && value.hud?.name === name
      && value.frame_rendered === true && value.map?.cells_drawn > 0;
  } catch { return false; }
}, character, { timeout });
await waitForActorAssets(page, { timeout, label: 'life-skill E2E actor asset gate' });
await page.evaluate(() => window.xlqy_debug(true));
const captureContract = await page.evaluate(() => ({
  width: window.innerWidth,
  height: window.innerHeight,
  devicePixelRatio: window.devicePixelRatio,
}));

const nextFrames = () => page.evaluate(() => new Promise((done) => {
  requestAnimationFrame(() => requestAnimationFrame(done));
}));
const semanticPosition = async (id) => {
  const center = await page.evaluate((semanticId) => {
    const node = (JSON.parse(window.xlqy_render()).ui_trace?.nodes ?? [])
      .find((entry) => entry.id === semanticId);
    if (!node?.visible || !node.rect) throw new Error(`missing pointer target ${semanticId}`);
    return [(node.rect.x + node.rect.width / 2) / 100,
      (node.rect.y + node.rect.height / 2) / 100];
  }, id);
  const bounds = await canvas.boundingBox();
  if (!bounds) throw new Error('game canvas has no pointer bounds');
  const scale = Math.min(bounds.width / 800, bounds.height / 600);
  return {
    center,
    position: {
      x: (bounds.width - 800 * scale) / 2 + center[0] * scale,
      y: (bounds.height - 600 * scale) / 2 + center[1] * scale,
    },
  };
};
const pointerSemantic = async (id) => {
  const target = await semanticPosition(id);
  await canvas.hover({ position: target.position });
  await nextFrames();
  await canvas.click({ position: target.position, delay: 50 });
  await nextFrames();
  actions.push({ pointerTarget: id, logicalCenter: target.center });
};
const render = () => page.evaluate(() => JSON.parse(window.xlqy_render()));
const uiState = () => page.evaluate(() => JSON.parse(window.xlqy_ui_state()));
const postClock = async (path) => {
  const response = await fetch(`${serverBase}${path}`, { method: 'POST' });
  if (response.status !== 204) throw new Error(`clock ${path} returned ${response.status}`);
};
const waitLife = (predicate, argument) => page.waitForFunction(({ source, argument: arg }) => {
  try {
    const value = JSON.parse(window.xlqy_render()).window?.life_skill;
    return value != null && Function('life', 'arg', `return (${source})`)(value, arg);
  } catch { return false; }
}, { source: predicate, argument }, { timeout });
const waitCraftQuantityModal = async () => {
  // egui resolves pointer ownership from the previous completed frame. The
  // typed modal state can therefore be observable one frame before its button
  // hit regions are available to Playwright. Wait for two animation frames so
  // this remains a real pointer test instead of racing the immediate-mode UI.
  await nextFrames();
  const modalNodes = (await render()).ui_trace?.nodes ?? [];
  for (const id of ['modal.input', 'modal.confirm', 'modal.cancel']) {
    const node = modalNodes.find((candidate) => candidate.id === id);
    if (!node?.visible || !node.components?.resolved_hit_rect) {
      throw new Error(`modal interaction is not frame-ready: ${id}`);
    }
  }
};
const openCraftQuantityModal = async () => {
  for (let attempt = 0; attempt < 3; attempt += 1) {
    await pointerSemantic('life-skill.execute');
    if ((await uiState()).modal?.startsWith('CraftQuantityInput:')) {
      await waitCraftQuantityModal();
      return;
    }
  }
  const value = await render();
  const recipe = value.window?.life_skill?.recipes?.[value.window.life_skill.selected_recipe];
  throw new Error(`real execute click did not open quantity modal: ${JSON.stringify({
    recipe,
    ui: await uiState(),
  })}`);
};

function overflow(value) {
  return (value.ui_trace?.nodes ?? []).filter((node) => {
    const size = node.components?.text_layout_size;
    return node.visible && node.components?.text_present && node.rect && size
      && (size[0] > node.rect.width || size[1] > node.rect.height);
  }).map((node) => node.id);
}

async function checkpoint(id, title) {
  await nextFrames();
  const value = await render();
  const state = await uiState();
  const screenshot = `${id}.png`;
  const png = await cdp.send('Page.captureScreenshot', {
    format: 'png', fromSurface: true, captureBeyondViewport: false,
    clip: { x: 0, y: 0, width: 800, height: 600, scale: 1 },
  });
  await writeFile(resolve(outputDir, screenshot), png.data, 'base64');
  checkpoints.push({ id, title, screenshot, lifeSkill: value.window?.life_skill, ui: state });
}

await postClock('/debug/simulation/pause');
await pointerSemantic('hud.action.inventory');
await page.waitForFunction(() => (JSON.parse(window.xlqy_render()).semantic_ids ?? [])
  .includes('inventory.bag.0'), null, { timeout });
await pointerSemantic('inventory.bag.0');
await page.waitForFunction(() => JSON.parse(window.xlqy_ui_state()).carried
  ?.source === 'Bag:0', null, { timeout });
await pointerSemantic('hud.action.crafting');
await page.waitForFunction(() => {
  const state = JSON.parse(window.xlqy_ui_state());
  return state.open.includes('LifeSkill') && state.open.includes('Inventory')
    && state.carried?.source === 'Bag:0';
}, null, { timeout });
await pointerSemantic('life-skill.slot.0');
await waitLife('life.slots[0]?.name === "止血草" && life.slots[0]?.quantity === 6');
const materialTarget = await semanticPosition('life-skill.slot.0');
await canvas.hover({ position: materialTarget.position });
await nextFrames();
await page.waitForFunction(() => (JSON.parse(window.xlqy_render()).semantic_ids ?? [])
  .includes('life-skill.tooltip'), null, { timeout });
const materialHoverRender = await render();
const materialHoverLines = (materialHoverRender.ui_trace?.nodes ?? [])
  .filter((node) => node.id.startsWith('life-skill.tooltip.line.'))
  .sort((left, right) => left.id.localeCompare(right.id, undefined, { numeric: true }))
  .map((node) => node.components?.text_value)
  .filter(Boolean);
hoverObservations.push({ target: 'life-skill.slot.0', lines: materialHoverLines,
  screenshot: '00-material-hover.png' });
actions.push({ hoverTarget: 'life-skill.slot.0', logicalCenter: materialTarget.center });
await checkpoint('00-material-hover', '原版 Combined 物品格 hover：显示材料属性');

await pointerSemantic('life-skill.operation.7');
await waitLife('life.selected_operation === 7');
const selected = await render();
const recipeIndex = selected.window.life_skill.recipes
  .findIndex((recipe) => recipe.recipe === '止血散');
if (recipeIndex < 0) throw new Error('typed 止血散 recipe is absent');
await pointerSemantic(`life-skill.recipe.${recipeIndex}`);
await waitLife('life.selected_recipe === arg', recipeIndex);

// Real pointer path: execute -> source quantity prompt -> cancel.
await openCraftQuantityModal();
await pointerSemantic('modal.input');
await page.keyboard.press('Meta+A');
await page.keyboard.type('3');
actions.push({ keyboardInput: '3', target: 'modal.input' });
await pointerSemantic('modal.cancel');
await page.waitForFunction(() => JSON.parse(window.xlqy_ui_state()).modal == null, null, { timeout });
await checkpoint('01-quantity-cancelled', '数量输入取消：不发送制作请求');
const afterCancel = await render();
if (afterCancel.window.life_skill.phase != null) {
  throw new Error(`cancel unexpectedly started crafting: ${afterCancel.window.life_skill.phase}`);
}

// Repeat through real pointer/keyboard input and submit quantity three.
await openCraftQuantityModal();
await pointerSemantic('modal.input');
await page.keyboard.press('Meta+A');
await page.keyboard.type('3');
actions.push({ keyboardInput: '3', target: 'modal.input' });
await pointerSemantic('modal.confirm');
await waitLife('life.phase === "pending" && life.result?.remaining === 3');
await checkpoint('02-pending-three', '提交三件：服务器进入第一段 3 秒等待');

// Original Combined consumes close/list clicks while crafting.
await pointerSemantic('window.LifeSkill.close');
await pointerSemantic('life-skill.operation.0');
await nextFrames();
const locked = await render();
if (!locked.window.open.includes('LifeSkill')
    || locked.window.life_skill.selected_operation !== 7
    || locked.window.life_skill.result?.remaining !== 3) {
  throw new Error(`pending Combined accepted blocked input: ${JSON.stringify(locked.window.life_skill)}`);
}

for (const [remaining, id] of [[2, '03-first-complete'], [1, '04-second-complete'], [0, '05-batch-complete']]) {
  await postClock('/debug/simulation/advance/3000');
  await waitLife('life.result?.remaining === arg && life.result?.output === "止血散"', remaining);
  await checkpoint(id, remaining === 0
    ? '第三件完成：批量状态结束，产物位于原版鼠标光标'
    : `完成一件：剩余 ${remaining} 件并重新开始 3 秒等待`);
}

await page.waitForFunction(() => JSON.parse(window.xlqy_ui_state()).carried
  ?.source === 'Cursor', null, { timeout: 5_000 }).catch(async (error) => {
  throw new Error(`authoritative cursor did not project: ${JSON.stringify({
    inventory: (await render()).inventory_state,
    ui: await uiState(),
    wireLog: wireLog.slice(-20),
    original: error.message,
  })}`);
});
await page.waitForFunction(() => (JSON.parse(window.xlqy_render()).semantic_ids ?? [])
  .includes('inventory.bag.10'), null, { timeout });
await pointerSemantic('inventory.bag.10');
await page.waitForFunction(() => {
  const value = JSON.parse(window.xlqy_render());
  return value.inventory_state?.bag?.some((item) => item.name === '止血散')
    && JSON.parse(window.xlqy_ui_state()).carried == null;
}, null, { timeout });
await checkpoint('06-cursor-to-bag', '服务器光标产物通过 typed MoveItem 放入背包');

const finalRender = await render();
const overflowIds = overflow(finalRender);
const assertions = {
  materialMovedThroughActualHudAndPointer: actions.slice(0, 4)
    .map((entry) => entry.pointerTarget).join(',')
      === 'hud.action.inventory,inventory.bag.0,hud.action.crafting,life-skill.slot.0',
  materialHoverAttributesCovered: materialHoverLines.some((line) => line.includes('止血草'))
    && materialHoverLines.includes('数量 6') && materialHoverLines.length >= 3,
  cancelSentNothing: afterCancel.window.life_skill.phase == null,
  batchCompleted: finalRender.window.life_skill.result?.remaining === 0
    && finalRender.window.life_skill.phase === 'completed',
  materialsConsumed: finalRender.window.life_skill.slots.every((slot) => slot == null),
  cursorOutputMovedToBag: finalRender.inventory_state.bag.some((item) => item.name === '止血散'),
  actualPointerAndKeyboardCovered: actions.some((entry) => entry.pointerTarget === 'life-skill.execute')
    && actions.some((entry) => entry.pointerTarget === 'modal.confirm')
    && actions.some((entry) => entry.pointerTarget === 'inventory.bag.10')
    && actions.filter((entry) => entry.keyboardInput === '3').length === 2,
  nativeEightHundredBySixHundredEvidence: checkpoints.every((entry) => entry.screenshot.endsWith('.png'))
    && captureContract.width === 800 && captureContract.height === 600
    && captureContract.devicePixelRatio === 1,
  noTextOverflow: overflowIds.length === 0,
  noBrowserErrors: errors.length === 0,
};
const passed = Object.values(assertions).every(Boolean);
const report = { schemaVersion: 1, passed, assertions, overflowIds, errors, actions,
  hoverObservations, captureContract, screenshotScale: '800x600 DPR 1', checkpoints };
await writeFile(resolve(outputDir, 'report.json'), `${JSON.stringify(report, null, 2)}\n`);
const cards = checkpoints.map((entry) => `<section><h2>${entry.title}</h2><img src="${entry.screenshot}" width="800" height="600"><pre>${JSON.stringify(entry.lifeSkill?.result ?? null, null, 2)}</pre></section>`).join('\n');
await writeFile(resolve(outputDir, 'index.html'), `<!doctype html><meta charset="utf-8"><title>生活技能真实 E2E</title><style>body{background:#101719;color:#e8dfc4;font-family:sans-serif;margin:24px}section{margin:24px 0;padding:16px;background:#172326}img{image-rendering:pixelated;max-width:100%;height:auto}pre{white-space:pre-wrap}</style><h1>生活技能 Combined · 真实 FlatBuffers E2E</h1><p>passed=${passed}</p>${cards}`);
await browser.close();
if (!passed) throw new Error(`life-skill browser E2E failed: ${JSON.stringify(report)}`);
