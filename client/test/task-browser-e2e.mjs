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
const taskTitle = '【启缘篇】消灭害虫';
if (![reviewUrl, wsUrl, serverHttpBase, account, password, character].every(Boolean)) {
  throw new Error('task browser fixture environment is incomplete');
}

const outputDir = resolve(process.env.XLQY_BROWSER_OUTPUT ?? 'artifacts/task-browser-e2e/latest');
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

const render = () => page.evaluate(() => JSON.parse(window.xlqy_render()));
const uiState = () => page.evaluate(() => JSON.parse(window.xlqy_ui_state()));
const nextFrames = () => page.evaluate(() => new Promise((done) => {
  requestAnimationFrame(() => requestAnimationFrame(done));
}));
const playerPoint = (value) => ({
  x: value.player?.predicted?.[0] ?? 0,
  y: value.player?.predicted?.[1] ?? 0,
});
const distance = (left, right) => Math.hypot(left.x - right.x, left.y - right.y);
const url = new URL(reviewUrl);
url.searchParams.set('account', account);
url.searchParams.set('password', password);
url.searchParams.set('char', character);
url.searchParams.set('debug-simulation', '1');
url.searchParams.set('ws-url', wsUrl);
url.searchParams.set('server-http-base', serverHttpBase);

async function waitReady() {
  await page.waitForFunction((name) => {
    try {
      const value = JSON.parse(window.xlqy_render());
      return window.xlqy_ready === true && value.hud?.name === name
        && value.map?.cells_drawn > 0 && value.sprites_ready > 0;
    } catch { return false; }
  }, character, { timeout });
  await waitForActorAssets(page, { timeout, label: 'task E2E actor asset gate' });
  await page.evaluate(() => window.xlqy_debug?.(true));
}

async function pointerSemantic(id, action = 'click') {
  const logicalCenter = await page.evaluate((semanticId) => {
    const node = (JSON.parse(window.xlqy_render()).ui_trace?.nodes ?? [])
      .find((entry) => entry.id === semanticId);
    if (!node?.visible || !node.rect) throw new Error(`missing pointer target ${semanticId}`);
    return [
      (node.rect.x + node.rect.width / 2) / 100,
      (node.rect.y + node.rect.height / 2) / 100,
    ];
  }, id);
  const canvas = page.locator('#game');
  const bounds = await canvas.boundingBox();
  if (!bounds) throw new Error('game canvas has no pointer bounds');
  const scale = Math.min(bounds.width / 800, bounds.height / 600);
  const position = {
    x: (bounds.width - 800 * scale) / 2 + logicalCenter[0] * scale,
    y: (bounds.height - 600 * scale) / 2 + logicalCenter[1] * scale,
  };
  await canvas.hover({ position });
  await nextFrames();
  if (action !== 'hover') {
    await canvas.click({
      position,
      button: action === 'right-click' ? 'right' : 'left',
      delay: 50,
    });
    await nextFrames();
  }
  actions.push({ pointerTarget: id, action, logicalCenter });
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
  // The rows of the task list are painted text, the lines below it are nodes
  // with a text of their own.
  const traceText = (value.ui_trace?.nodes ?? []).filter((node) => node.visible)
    .flatMap((node) => [node.components?.text_value, ...(node.paint ?? [])
      .filter((paint) => paint.kind === 'text').map((paint) => paint.value)])
    .filter(Boolean);
  checkpoints.push({
    id,
    screenshot,
    tasks: value.tasks,
    player: value.player,
    dialogue: value.dialogue,
    ui: await uiState(),
    state: await page.evaluate(() => JSON.parse(window.xlqy_state())),
    uiText: await page.evaluate(() => window.xlqy_ui_text()),
    traceText,
    semanticIds: value.semantic_ids,
    overflow: overflow(value),
  });
}

let fatal = null;
let navigationStart = null;
try {
  await page.goto(pinLocale(url.toString()), { waitUntil: 'domcontentloaded', timeout });
  await waitReady();
  await page.waitForFunction((title) => JSON.parse(window.xlqy_render()).tasks
    .some((task) => task.title === title && task.status === '进行中'), taskTitle, { timeout });
  await pointerSemantic('hud.action.task');
  await page.waitForFunction(() => JSON.parse(window.xlqy_render()).semantic_ids
    .includes('window.Task'), null, { timeout });
  await pointerSemantic('tasks.row.0');
  await checkpoint('00-active-authoritative-task');

  // Original SearchTask: open the ordered TaskNPC list, select 严老汉's
  // active 消灭害虫 row, then invoke SmallMap::SearchNpc local navigation.
  await pointerSemantic('tasks.action.1');
  await page.waitForFunction(() => {
    const value = JSON.parse(window.xlqy_render());
    return value.semantic_ids.includes('window.TaskQuery')
      && value.semantic_ids.includes('task-query.row.3')
      && window.xlqy_ui_text().includes('严老汉')
      && window.xlqy_ui_text().includes('【启缘篇】消灭害虫');
  }, null, { timeout });
  await pointerSemantic('task-query.row.3');
  await checkpoint('00a-source-task-query');
  navigationStart = playerPoint(await render());
  await pointerSemantic('task-query.auto-find');
  await page.waitForFunction(({ x, y }) => {
    const value = JSON.parse(window.xlqy_render());
    const point = value.player?.predicted ?? [x, y];
    return !value.semantic_ids.includes('window.TaskQuery')
      && Math.hypot(point[0] - x, point[1] - y) >= 24;
  }, navigationStart, { timeout: 10_000 });
  await checkpoint('00b-source-task-autofind');

  await pointerSemantic('tasks.action.0');
  await page.waitForFunction(() => JSON.parse(window.xlqy_ui_state()).modal
    === 'Confirm:确定重置该任务吗？', null, { timeout });
  await checkpoint('01-source-reset-confirmation');
  await pointerSemantic('modal.cancel');
  if (!(await render()).tasks.some((task) => task.title === taskTitle)) {
    throw new Error('cancelled reset mutated authoritative task state');
  }
  await checkpoint('02-reset-cancelled-no-mutation');

  await pointerSemantic('tasks.action.2');
  await page.waitForTimeout(250);
  await nextFrames();
  await checkpoint('03-source-hint-command');
  if ((await render()).dialogue != null) {
    for (let step = 0; step < 12 && (await render()).dialogue != null; step += 1) {
      const idsNow = new Set((await render()).semantic_ids);
      await pointerSemantic(idsNow.has('dialogue.choice.0')
        ? 'dialogue.choice.0' : 'dialogue.continue');
      await page.waitForTimeout(100);
    }
    await page.waitForFunction(() => JSON.parse(window.xlqy_render()).dialogue == null, null, { timeout });
  }

  await pointerSemantic('tasks.action.0');
  await pointerSemantic('modal.confirm');
  await checkpoint('04-reset-submit-observed');
  await page.waitForFunction((title) => !JSON.parse(window.xlqy_render()).tasks
    .some((task) => task.title === title), taskTitle, { timeout: 10_000 });
  await checkpoint('05-reset-confirmed-authoritative-removal');
  await pointerSemantic('tasks.action.0');
  await page.waitForTimeout(250);
  if ((await uiState()).modal != null) {
    throw new Error('empty task selection opened a reset confirmation');
  }
  await checkpoint('05a-empty-reset-rejected');

  await page.reload({ waitUntil: 'domcontentloaded', timeout });
  await waitReady();
  await page.waitForFunction((title) => !JSON.parse(window.xlqy_render()).tasks
    .some((task) => task.title === title), taskTitle, { timeout });
  await pointerSemantic('hud.action.task');
  await checkpoint('06-client-reconnect-preserves-reset');
  await pointerSemantic('window.Task.close');
  await page.waitForFunction(() => !JSON.parse(window.xlqy_render()).semantic_ids
    .includes('window.Task'), null, { timeout });
  await checkpoint('07-source-close-control');
} catch (error) {
  fatal = error;
  errors.push(error.stack ?? String(error));
} finally {
  await context.close().catch(() => {});
  await browser.close();
}

const ids = new Set(checkpoints.map((entry) => entry.id));
const assertions = {
  noHarnessFailure: fatal == null,
  noBrowserErrors: errors.length === 0,
  activeTaskProjected: checkpoints.find((entry) => entry.id === '00-active-authoritative-task')
    ?.tasks.some((task) => task.title === taskTitle && task.status === '进行中') === true,
  originalTaskHierarchyProjected: (() => {
    const text = checkpoints.find((entry) => entry.id === '00-active-authoritative-task')?.traceText ?? [];
    return text.includes('▾ 未完成任务') && text.includes('▾ 新手任务')
      && text.includes('▾ 已完成任务') && !text.some((line) => line.includes('[进行中]'));
  })(),
  sourceTaskPresentationProjected: (() => {
    const text = checkpoints.find((entry) => entry.id === '00-active-authoritative-task')?.traceText ?? [];
    return text.includes(`〖${taskTitle}〗`) && text.includes('任务要求：')
      && text.some((line) => line.includes('严老汉'))
      && text.some((line) => line.includes('花蝴蝶'))
      && text.some((line) => line.includes('(0 / 20) (未完成)'))
      && text.includes('描述：');
  })(),
  sourceConfirmationExact: checkpoints.find((entry) => entry.id === '01-source-reset-confirmation')
    ?.ui.modal === 'Confirm:确定重置该任务吗？',
  cancelPreservesTask: checkpoints.find((entry) => entry.id === '02-reset-cancelled-no-mutation')
    ?.tasks.some((task) => task.title === taskTitle) === true,
  hintControlCovered: ids.has('03-source-hint-command'),
  queryCatalogueProjected: checkpoints.find((entry) => entry.id === '00a-source-task-query')
    ?.uiText.includes('严老汉') === true
    && checkpoints.find((entry) => entry.id === '00a-source-task-query')
      ?.uiText.includes('【启缘篇】消灭害虫') === true,
  activeQueryRowMarkedTaken: checkpoints.find((entry) => entry.id === '00a-source-task-query')
    ?.uiText.includes('已接') === true,
  autoFindClosesAndMoves: (() => {
    const entry = checkpoints.find((checkpoint) => checkpoint.id === '00b-source-task-autofind');
    return entry != null && navigationStart != null
      && !entry.semanticIds.includes('window.TaskQuery')
      && distance(playerPoint(entry), navigationStart) >= 24;
  })(),
  resetRemovesTask: checkpoints.find((entry) => entry.id === '05-reset-confirmed-authoritative-removal')
    ?.tasks.some((task) => task.title === taskTitle) === false,
  clientReconnectPreservesReset: checkpoints.find((entry) => entry.id === '06-client-reconnect-preserves-reset')
    ?.tasks.some((task) => task.title === taskTitle) === false,
  closeControlCovered: ids.has('07-source-close-control'),
  emptyResetRejected: checkpoints.find((entry) => entry.id === '05a-empty-reset-rejected')
    ?.ui.modal == null,
  actualPointerControlsCovered: [
    'hud.action.task', 'tasks.row.0', 'tasks.action.0', 'tasks.action.1',
    'tasks.action.2', 'task-query.row.3', 'task-query.auto-find',
    'modal.cancel', 'modal.confirm', 'window.Task.close',
  ].every((target) => actions.some((entry) => entry.pointerTarget === target)),
  noSemanticCommandShortcuts: actions.every((entry) => entry.pointerTarget != null),
  originalControlsPresent: checkpoints.some((entry) =>
    ['tasks.action.0', 'tasks.action.1', 'tasks.action.2', 'window.Task.close']
      .every((id) => entry.semanticIds.includes(id))),
  originalQueryControlsPresent: checkpoints.some((entry) =>
    ['window.TaskQuery.close', 'task-query.row.3', 'task-query.auto-find']
      .every((id) => entry.semanticIds.includes(id))),
  noTextOverflow: checkpoints.every((entry) => entry.overflow.length === 0),
};
const passed = Object.values(assertions).every(Boolean);
const report = { schemaVersion: 1, passed, transport: 'binary FlatBuffers WebSocket',
  screenshotScale: '800x600 native logical viewport, DPR 1', assertions, errors, actions, checkpoints };
await writeFile(resolve(outputDir, 'report.json'), `${JSON.stringify(report, null, 2)}\n`);
const cards = checkpoints.map((entry) => `<article><h2>${entry.id}</h2><img src="${entry.screenshot}" alt="${entry.id}"><pre>${JSON.stringify({ tasks: entry.tasks, dialogue: entry.dialogue, modal: entry.ui.modal, traceText: entry.traceText, uiText: entry.uiText }, null, 2)}</pre></article>`).join('\n');
await writeFile(resolve(outputDir, 'index.html'), `<!doctype html><html lang="zh-CN"><head><meta charset="utf-8"><base href="./"><title>任务 HUD 生产 E2E</title><style>:root{color-scheme:dark}body{margin:24px;background:#0d1117;color:#e6edf3;font:14px/1.45 system-ui,sans-serif}.summary{color:${passed ? '#3fb950' : '#f85149'}}main{display:grid;grid-template-columns:repeat(2,minmax(0,1fr));gap:16px}article{padding:14px;background:#161b22;border:1px solid #30363d;border-radius:8px}img{width:100%;height:auto;image-rendering:pixelated;background:#000}pre{white-space:pre-wrap;overflow-wrap:anywhere}</style></head><body><h1>任务 HUD · 真实生产 FlatBuffers E2E</h1><p class="summary">${passed ? 'PASS' : 'FAIL'} · actual HUD pointers → query/autofind → reset cancel → hint → reset confirm/reject → reconnect</p><main>${cards}</main></body></html>`);
console.log(JSON.stringify({ passed, assertions, errors, outputDir }, null, 2));
if (!passed) process.exitCode = 1;
