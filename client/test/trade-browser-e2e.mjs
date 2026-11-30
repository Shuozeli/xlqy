import { mkdir, rm, writeFile } from 'node:fs/promises';
import { resolve } from 'node:path';
import { chromium } from 'playwright';
import { waitForActorAssets } from './e2e/actor-asset-gate.mjs';

const reviewUrl = process.env.XLQY_REVIEW_URL;
const wsUrl = process.env.XLQY_SCENARIO_WS_URL;
const serverHttpBase = process.env.XLQY_SCENARIO_SERVER_HTTP_BASE;
const password = process.env.XLQY_PASSWORD;
const mode = process.env.XLQY_TRADE_MODE ?? 'positive';
const fixtures = [
  { role: 'alpha', account: process.env.XLQY_ACCOUNT_A, character: process.env.XLQY_CHARACTER_A },
  { role: 'beta', account: process.env.XLQY_ACCOUNT_B, character: process.env.XLQY_CHARACTER_B },
];
if (!reviewUrl || !wsUrl || !serverHttpBase || !password
  || !fixtures.every((fixture) => fixture.account && fixture.character)) {
  throw new Error('trade browser fixture environment is incomplete');
}

const outputDir = resolve(process.env.XLQY_BROWSER_OUTPUT ?? 'artifacts/trade-browser-e2e/latest');
const timeout = Number.parseInt(process.env.XLQY_READY_TIMEOUT_MS ?? '90000', 10);
await rm(outputDir, { recursive: true, force: true });
await mkdir(outputDir, { recursive: true });

const browser = await chromium.launch({
  headless: true,
  executablePath: process.env.XLQY_CHROMIUM_PATH || undefined,
  args: ['--no-sandbox', '--enable-unsafe-swiftshader', '--use-angle=swiftshader'],
});
const players = new Map();
const errors = [];
const checkpoints = [];
const actions = [];
const hoverObservations = [];
const captureContracts = [];
const render = (player) => player.page.evaluate(() => JSON.parse(window.xlqy_render()));
const uiState = (player) => player.page.evaluate(() => JSON.parse(window.xlqy_ui_state()));
const nextFrames = (player) => player.page.evaluate(() => new Promise((done) => {
  requestAnimationFrame(() => requestAnimationFrame(done));
}));

function playerUrl(fixture) {
  const url = new URL(reviewUrl);
  url.searchParams.set('account', fixture.account);
  url.searchParams.set('password', password);
  url.searchParams.set('char', fixture.character);
  url.searchParams.set('debug-simulation', '1');
  url.searchParams.set('ws-url', wsUrl);
  url.searchParams.set('server-http-base', serverHttpBase);
  return url.toString();
}

async function openPlayer(fixture) {
  const context = await browser.newContext({
    viewport: { width: 800, height: 600 },
    deviceScaleFactor: 1,
  });
  const page = await context.newPage();
  page.on('pageerror', (error) => errors.push(`${fixture.role}: ${error}`));
  page.on('console', (message) => {
    if (message.type() === 'error' && !message.text().startsWith('Failed to load resource:')) {
      errors.push(`${fixture.role}: ${message.text()}`);
    }
  });
  await page.goto(playerUrl(fixture), { waitUntil: 'domcontentloaded', timeout });
  await page.waitForFunction((name) => {
    try {
      const value = JSON.parse(window.xlqy_render());
      return window.xlqy_ready === true
        && value.hud?.name === name
        && value.frame_rendered === true
        && value.map?.cells_drawn > 0
        && value.sprites_ready > 0;
    } catch { return false; }
  }, fixture.character, { timeout });
  await waitForActorAssets(page, { timeout, label: `${fixture.role} trade E2E actor asset gate` });
  await page.evaluate(() => window.xlqy_debug?.(true));
  captureContracts.push(await page.evaluate(() => ({
    width: window.innerWidth,
    height: window.innerHeight,
    devicePixelRatio: window.devicePixelRatio,
  })));
  const player = { ...fixture, page, context };
  players.set(fixture.role, player);
  return player;
}

async function ui(player, command) {
  actions.push({ role: player.role, harnessCommand: command });
  await player.page.evaluate((value) => window.xlqy_ui(value), command);
  await nextFrames(player);
}

async function semanticPosition(player, id) {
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
    center,
    position: {
      x: (bounds.width - 800 * scale) / 2 + center[0] * scale,
      y: (bounds.height - 600 * scale) / 2 + center[1] * scale,
    },
  };
}

async function pointerSemantic(player, id) {
  const target = await semanticPosition(player, id);
  await target.canvas.hover({ position: target.position });
  await nextFrames(player);
  await target.canvas.click({ position: target.position, delay: 50 });
  await nextFrames(player);
  actions.push({ role: player.role, pointerTarget: id, logicalCenter: target.center });
}

async function inputTradeGold(player, value) {
  await pointerSemantic(player, 'trade.self.gold-input');
  await player.page.waitForFunction(() => (JSON.parse(window.xlqy_render()).semantic_ids ?? [])
    .includes('modal.input'), null, { timeout });
  await pointerSemantic(player, 'modal.input');
  // TradeGoldInputRequested always starts with an empty draft.  Control+A is
  // the wrong platform modifier on the Mac build host and prevents egui from
  // receiving the subsequent text reliably.
  await player.page.keyboard.type(String(value));
  await nextFrames(player);
  actions.push({ role: player.role, keyboardInput: String(value), target: 'modal.input' });
  await pointerSemantic(player, 'modal.confirm');
}

async function hoverTradeItem(player, id, evidenceId) {
  const target = await semanticPosition(player, id);
  await target.canvas.hover({ position: target.position });
  await nextFrames(player);
  await player.page.waitForFunction(() => (JSON.parse(window.xlqy_render()).semantic_ids ?? [])
    .includes('trade.tooltip'), null, { timeout });
  const value = await render(player);
  const lines = (value.ui_trace?.nodes ?? [])
    .filter((node) => node.id.startsWith('trade.tooltip.line.'))
    .sort((left, right) => left.id.localeCompare(right.id, undefined, { numeric: true }))
    .map((node) => node.components?.text_value)
    .filter(Boolean);
  const screenshot = `${evidenceId}-${player.role}.png`;
  await player.page.screenshot({ path: resolve(outputDir, screenshot), type: 'png' });
  hoverObservations.push({ role: player.role, target: id, lines, screenshot,
    semanticIds: value.semantic_ids.filter((entry) => entry.startsWith('trade.tooltip')) });
  actions.push({ role: player.role, hoverTarget: id, logicalCenter: target.center });
}

async function selectNearby(player, targetName) {
  await ui(player, 'open:Nearby');
  await player.page.waitForFunction((name) => {
    try {
      return JSON.parse(window.xlqy_render()).window?.nearby?.players
        ?.some((entry) => entry.name === name);
    } catch { return false; }
  }, targetName, { timeout });
  const value = await render(player);
  const index = value.window.nearby.players.findIndex((entry) => entry.name === targetName);
  if (index < 0) throw new Error(`${player.role}: nearby target ${targetName} absent`);
  await ui(player, `nearrow:${index}`);
  await pointerSemantic(player, 'window.Nearby.close');
  await player.page.waitForFunction(() => !JSON.parse(window.xlqy_render()).window?.open
    ?.includes('Nearby'), null, { timeout });
  await player.page.waitForTimeout(200);
  await pointerSemantic(player, 'hud.action.inventory');
  await player.page.waitForFunction(() => (JSON.parse(window.xlqy_render()).semantic_ids ?? [])
    .includes('inventory.bag.0'), null, { timeout });
}

async function waitPrompt(player, actor) {
  await player.page.waitForFunction((name) => {
    try {
      const prompt = JSON.parse(window.xlqy_render()).window?.message_tip;
      return prompt?.kind === 'trade-invitation' && prompt.actor === name;
    } catch { return false; }
  }, actor, { timeout });
}

async function waitTrade(player, expected) {
  await player.page.waitForFunction((wanted) => {
    try {
      const trade = JSON.parse(window.xlqy_render()).window?.trade;
      if (!trade) return false;
      if (wanted.partner != null && trade.partner !== wanted.partner) return false;
      if (wanted.reason != null && trade.reason !== wanted.reason) return false;
      for (const side of ['mine', 'theirs']) {
        if (wanted[side]?.gold != null && trade[side]?.gold !== wanted[side].gold) return false;
        if (wanted[side]?.locked != null && trade[side]?.locked !== wanted[side].locked) return false;
        if (wanted[side]?.confirmed != null && trade[side]?.confirmed !== wanted[side].confirmed) return false;
        for (const [slot, name] of Object.entries(wanted[side]?.items ?? {})) {
          if (trade[side]?.items?.[Number(slot)] !== name) return false;
        }
      }
      return true;
    } catch { return false; }
  }, expected, { timeout });
}

async function waitInventory(player, gold, included, excluded) {
  await player.page.waitForFunction(({ expectedGold, includes, excludes }) => {
    try {
      const value = JSON.parse(window.xlqy_render());
      const names = value.inventory_state?.bag?.map((item) => item.name) ?? [];
      return value.hud?.gold === expectedGold
        && includes.every((name) => names.includes(name))
        && excludes.every((name) => !names.includes(name));
    } catch { return false; }
  }, { expectedGold: gold, includes: included, excludes: excluded }, { timeout });
}

function overflow(value) {
  return (value.ui_trace?.nodes ?? []).filter((node) => {
    const size = node.components?.text_layout_size;
    return node.visible && node.components?.text_present && node.rect && size
      && (size[0] > node.rect.width || size[1] > node.rect.height);
  }).map((node) => node.id);
}

async function checkpoint(id) {
  const state = {};
  for (const player of players.values()) {
    await nextFrames(player);
    const screenshot = `${id}-${player.role}.png`;
    await player.page.screenshot({ path: resolve(outputDir, screenshot), type: 'png' });
    const value = await render(player);
    state[player.role] = {
      screenshot,
      trade: value.window?.trade ?? null,
      inventory: value.inventory_state ?? null,
      gold: value.hud?.gold ?? null,
      prompt: value.window?.message_tip ?? null,
      uiState: await uiState(player),
      semanticIds: (value.semantic_ids ?? []).filter((idValue) => idValue.startsWith('trade.')),
      overflow: overflow(value),
    };
  }
  checkpoints.push({ id, state });
}

async function establishTrade(alpha, beta) {
  await ui(alpha, 'social:交易');
  await waitPrompt(beta, alpha.character);
  await pointerSemantic(beta, 'message-tip.accept');
  await Promise.all([
    waitTrade(alpha, { partner: beta.character }),
    waitTrade(beta, { partner: alpha.character }),
  ]);
  await Promise.all([
    alpha.page.waitForFunction(() => JSON.parse(window.xlqy_render()).window?.open?.includes('Trade'), null, { timeout }),
    beta.page.waitForFunction(() => JSON.parse(window.xlqy_render()).window?.open?.includes('Trade'), null, { timeout }),
  ]);
}

async function offerAndPrice(alpha, beta) {
  await pointerSemantic(alpha, 'inventory.bag.0');
  await pointerSemantic(alpha, 'trade.self.slot.5');
  await Promise.all([
    waitTrade(alpha, { mine: { items: { 5: '止血散' } } }),
    waitTrade(beta, { theirs: { items: { 5: '止血散' } } }),
  ]);
  await pointerSemantic(beta, 'inventory.bag.1');
  await pointerSemantic(beta, 'trade.self.slot.9');
  await Promise.all([
    waitTrade(beta, { mine: { items: { 9: '馒头' } } }),
    waitTrade(alpha, { theirs: { items: { 9: '馒头' } } }),
  ]);
  await inputTradeGold(alpha, 400);
  await Promise.all([
    waitTrade(alpha, { mine: { gold: 400 } }),
    waitTrade(beta, { theirs: { gold: 400 } }),
  ]);
  await inputTradeGold(beta, 125);
  await Promise.all([
    waitTrade(beta, { mine: { gold: 125 } }),
    waitTrade(alpha, { theirs: { gold: 125 } }),
  ]);
}

let fatal = null;
try {
  const alpha = await openPlayer(fixtures[0]);
  const beta = await openPlayer(fixtures[1]);
  await Promise.all([
    selectNearby(alpha, beta.character),
    selectNearby(beta, alpha.character),
  ]);

  if (mode === 'negative') {
    await establishTrade(alpha, beta);
    await inputTradeGold(alpha, 11);
    await Promise.all([
      waitTrade(alpha, { partner: beta.character, reason: 'insufficient-trade-gold', mine: { gold: 0 } }),
      waitTrade(beta, { partner: alpha.character, reason: 'insufficient-trade-gold', theirs: { gold: 0 } }),
    ]);
    await checkpoint('00-insufficient-gold-rejected');

    await pointerSemantic(alpha, 'inventory.bag.0');
    await pointerSemantic(alpha, 'trade.self.slot.0');
    await Promise.all([
      waitTrade(alpha, { mine: { items: { 0: '金鳞刀' } } }),
      waitTrade(beta, { theirs: { items: { 0: '金鳞刀' } } }),
    ]);
    await pointerSemantic(alpha, 'trade.action.lock');
    await pointerSemantic(beta, 'trade.action.lock');
    await Promise.all([
      waitTrade(alpha, { mine: { locked: true }, theirs: { locked: true } }),
      waitTrade(beta, { mine: { locked: true }, theirs: { locked: true } }),
    ]);
    await pointerSemantic(alpha, 'trade.action.confirm');
    await pointerSemantic(beta, 'trade.action.confirm');
    await Promise.all([
      waitTrade(alpha, { partner: '', reason: 'partner-inventory-full' }),
      waitTrade(beta, { partner: '', reason: 'partner-inventory-full' }),
      waitInventory(alpha, 10, ['金鳞刀'], []),
      waitInventory(beta, 100, ['馒头'], ['金鳞刀']),
    ]);
    const betaAfterCapacity = await render(beta);
    if (betaAfterCapacity.inventory_state?.bag?.length !== 200) {
      throw new Error(`full receiver lost capacity state: ${betaAfterCapacity.inventory_state?.bag?.length}`);
    }
    await checkpoint('01-capacity-rejected-atomic');

    await establishTrade(alpha, beta);
    await checkpoint('02-active-before-disconnect');
    players.delete(alpha.role);
    await alpha.context.close();
    await waitTrade(beta, { partner: '', reason: 'partner-disconnected' });
    await waitInventory(beta, 100, ['馒头'], ['金鳞刀']);
    await checkpoint('03-partner-disconnect-cleanup');
  } else {

  await ui(alpha, 'social:交易');
  await waitPrompt(beta, alpha.character);
  await checkpoint('00-invitation');
  await pointerSemantic(beta, 'message-tip.reject');
  await beta.page.waitForFunction(() => JSON.parse(window.xlqy_render()).window?.message_tip == null, null, { timeout });
  await checkpoint('01-rejected');

  await establishTrade(alpha, beta);
  await checkpoint('02-accepted-original-panel');
  await offerAndPrice(alpha, beta);
  await checkpoint('03-sparse-items-and-gold');
  await hoverTradeItem(alpha, 'trade.self.slot.5', '03a-own-item-hover');
  await hoverTradeItem(alpha, 'trade.partner.slot.9', '03b-partner-item-hover');
  await hoverTradeItem(beta, 'trade.self.slot.9', '03c-own-item-hover');
  await hoverTradeItem(beta, 'trade.partner.slot.5', '03d-partner-item-hover');

  // Exercise removal/re-add through the same slot-click reducer used by the
  // actual bag and trade cells.
  await pointerSemantic(alpha, 'trade.self.slot.5');
  await pointerSemantic(alpha, 'inventory.bag.2');
  await waitTrade(alpha, { mine: { items: { 5: null } } });
  await pointerSemantic(alpha, 'inventory.bag.0');
  await pointerSemantic(alpha, 'trade.self.slot.5');
  await waitTrade(alpha, { mine: { items: { 5: '止血散' } } });

  await pointerSemantic(alpha, 'trade.action.lock');
  await Promise.all([
    waitTrade(alpha, { mine: { locked: true } }),
    waitTrade(beta, { theirs: { locked: true } }),
  ]);
  await inputTradeGold(beta, 126);
  await Promise.all([
    waitTrade(alpha, { mine: { locked: false }, theirs: { gold: 126 } }),
    waitTrade(beta, { theirs: { locked: false }, mine: { gold: 126 } }),
  ]);
  await pointerSemantic(alpha, 'trade.action.lock');
  await waitTrade(alpha, { mine: { locked: true } });
  await pointerSemantic(alpha, 'trade.action.lock');
  await waitTrade(alpha, { mine: { locked: false } });
  await checkpoint('04-lock-invalidation-and-unlock');

  await pointerSemantic(alpha, 'trade.action.cancel');
  await Promise.all([
    waitTrade(alpha, { partner: '' }),
    waitTrade(beta, { partner: '' }),
    waitInventory(alpha, 10000, ['止血散'], ['馒头']),
    waitInventory(beta, 10000, ['馒头'], ['止血散']),
  ]);
  await checkpoint('05-cancelled-no-mutation');

  await establishTrade(alpha, beta);
  await offerAndPrice(alpha, beta);
  await pointerSemantic(alpha, 'trade.action.lock');
  await Promise.all([
    waitTrade(alpha, { mine: { locked: true } }),
    waitTrade(beta, { theirs: { locked: true } }),
  ]);
  await pointerSemantic(beta, 'trade.action.lock');
  await Promise.all([
    waitTrade(alpha, { mine: { locked: true }, theirs: { locked: true } }),
    waitTrade(beta, { mine: { locked: true }, theirs: { locked: true } }),
  ]);
  await checkpoint('06-both-locked');
  await pointerSemantic(alpha, 'trade.action.confirm');
  await Promise.all([
    waitTrade(alpha, { mine: { confirmed: true } }),
    waitTrade(beta, { theirs: { confirmed: true } }),
  ]);
  await pointerSemantic(beta, 'trade.action.confirm');
  await Promise.all([
    waitInventory(alpha, 9725, ['馒头'], ['止血散']),
    waitInventory(beta, 10275, ['止血散'], ['馒头']),
  ]);
  await checkpoint('07-completed-atomic-exchange');
  await Promise.all([
    pointerSemantic(alpha, 'window.Trade.close'),
    pointerSemantic(beta, 'window.Trade.close'),
  ]);
  await Promise.all([...players.values()].map((player) => player.page.waitForFunction(() =>
    JSON.parse(window.xlqy_render()).window?.trade == null, null, { timeout })));
  await checkpoint('08-close-control');
  }
} catch (error) {
  fatal = error;
  errors.push(error.stack ?? String(error));
  try {
    await checkpoint('fatal-state');
  } catch (captureError) {
    errors.push(`fatal checkpoint: ${captureError.stack ?? String(captureError)}`);
  }
} finally {
  await Promise.all([...players.values()].map((player) => player.context.close().catch(() => {})));
  await browser.close();
}

const ids = new Set(checkpoints.map((entry) => entry.id));
const assertions = {
  noHarnessFailure: fatal == null,
  noBrowserErrors: errors.length === 0,
  ...(mode === 'negative' ? {
    insufficientGoldRejected: ids.has('00-insufficient-gold-rejected'),
    fullCapacityRejectedAtomically: ids.has('01-capacity-rejected-atomic'),
    activeSessionCapturedBeforeDisconnect: ids.has('02-active-before-disconnect'),
    partnerDisconnectCleanedUp: ids.has('03-partner-disconnect-cleanup'),
  } : {
    rejectionCovered: ids.has('01-rejected'),
    sparseOfferAndGoldCovered: ids.has('03-sparse-items-and-gold'),
    removeReaddLockInvalidationUnlockCovered: ids.has('04-lock-invalidation-and-unlock'),
    cancellationRollbackCovered: ids.has('05-cancelled-no-mutation'),
    bothLockedCovered: ids.has('06-both-locked'),
    atomicCompletionCovered: ids.has('07-completed-atomic-exchange'),
    closeControlCovered: ids.has('08-close-control'),
  }),
  originalTradeControlsPresent: checkpoints.some((entry) => Object.values(entry.state).every((state) =>
    ['trade.action.lock', 'trade.action.confirm', 'trade.action.cancel', 'trade.self.gold-input']
      .every((id) => state.semanticIds.includes(id)))),
  tradeSurfaceUsesActualPointerAndKeyboard: actions.some((entry) => entry.pointerTarget === 'trade.action.lock')
    && actions.some((entry) => entry.pointerTarget === 'trade.action.confirm')
    && actions.some((entry) => entry.pointerTarget === 'trade.self.gold-input')
    && actions.some((entry) => entry.keyboardInput != null),
  bothTradeGridsExposeOriginalItemHover: mode === 'negative' || (hoverObservations.length === 4
    && hoverObservations.every((entry) => entry.semanticIds.includes('trade.tooltip')
      && entry.lines.length > 0)
    && hoverObservations.some((entry) => entry.target.includes('.self.'))
    && hoverObservations.some((entry) => entry.target.includes('.partner.'))),
  nativeEightHundredBySixHundredEvidence: captureContracts.length === 2
    && captureContracts.every((entry) => entry.width === 800 && entry.height === 600
      && entry.devicePixelRatio === 1),
  noTextOverflow: checkpoints.every((entry) =>
    Object.values(entry.state).every((state) => state.overflow.length === 0)),
};
const passed = Object.values(assertions).every(Boolean);
const report = {
  schemaVersion: 1,
  mode,
  passed,
  transport: 'binary FlatBuffers WebSocket',
  screenshotScale: '800x600 DPR 1',
  assertions,
  errors,
  actions,
  hoverObservations,
  captureContracts,
  checkpoints,
};
await writeFile(resolve(outputDir, 'report.json'), `${JSON.stringify(report, null, 2)}\n`);
const cards = checkpoints.flatMap((entry) => Object.entries(entry.state).map(([role, state]) =>
  `<article><h2>${entry.id} · ${role}</h2><img src="${state.screenshot}" alt="${entry.id} ${role}"><pre>${JSON.stringify({ trade: state.trade, inventory: state.inventory, gold: state.gold, prompt: state.prompt, semanticIds: state.semanticIds }, null, 2)}</pre></article>`)).join('\n');
const hoverCards = hoverObservations.map((entry) =>
  `<article><h2>${entry.target} · ${entry.role} · hover</h2><img src="${entry.screenshot}" alt="${entry.target} ${entry.role} hover"><pre>${JSON.stringify({ lines: entry.lines, semanticIds: entry.semanticIds }, null, 2)}</pre></article>`).join('\n');
await writeFile(resolve(outputDir, 'index.html'), `<!doctype html><html lang="zh-CN"><head><meta charset="utf-8"><base href="./"><title>交易双浏览器 E2E</title><style>:root{color-scheme:dark}body{margin:24px;background:#0d1117;color:#e6edf3;font:14px/1.45 system-ui,sans-serif}.summary{color:${passed ? '#3fb950' : '#f85149'}}main{display:grid;grid-template-columns:repeat(2,minmax(0,1fr));gap:16px}article{padding:14px;background:#161b22;border:1px solid #30363d;border-radius:8px}img{width:100%;height:auto;background:#000}pre{white-space:pre-wrap;overflow-wrap:anywhere}</style></head><body><h1>交易双浏览器 FlatBuffers E2E</h1><p class="summary">${passed ? 'PASS' : 'FAIL'} · ${mode === 'negative' ? '余额不足 → 容量不足原子回滚 → 断线清理' : '邀请拒绝/接受 → 物品/金币 → hover → 锁定失效/解锁 → 取消回滚 → 双确认原子成交'}</p><main>${cards}${hoverCards}</main></body></html>`);
console.log(JSON.stringify({ passed, assertions, errors, outputDir }, null, 2));
if (!passed) process.exitCode = 1;
