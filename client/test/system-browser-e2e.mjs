import { mkdir, rm, writeFile } from 'node:fs/promises';
import { resolve } from 'node:path';
import { chromium } from 'playwright';
import { installCdpTargetFilter } from './scenario-review/cdp-target-filter.mjs';

installCdpTargetFilter();
import { waitForActorAssets } from './e2e/actor-asset-gate.mjs';

const reviewUrl = process.env.XLQY_REVIEW_URL;
const wsUrl = process.env.XLQY_SCENARIO_WS_URL;
const serverBase = process.env.XLQY_SCENARIO_SERVER_HTTP_BASE;
const account = process.env.XLQY_ACCOUNT;
const password = process.env.XLQY_PASSWORD;
const character = process.env.XLQY_CHARACTER;
if (![reviewUrl, wsUrl, serverBase, account, password, character].every(Boolean)) {
  throw new Error('system browser fixture environment is incomplete');
}

const outputDir = resolve(process.env.XLQY_BROWSER_OUTPUT ?? 'artifacts/hud/system/latest');
const timeout = Number.parseInt(process.env.XLQY_READY_TIMEOUT_MS ?? '90000', 10);
await rm(outputDir, { recursive: true, force: true });
await mkdir(outputDir, { recursive: true });

// The dedicated Chrome over CDP (`tools/e2e/headless-chrome.sh start`), never a bundled or
// headless browser; this run owns only its own isolated context.
const cdpEndpoint = process.env.XLQY_CDP_URL ?? process.env.XLQY_CDP ?? 'http://127.0.0.1:9223';
const browser = await chromium.connectOverCDP(cdpEndpoint);
const context = await browser.newContext({ viewport: { width: 800, height: 600 }, deviceScaleFactor: 1 });
const page = await context.newPage();
const cdp = await context.newCDPSession(page);
const errors = [];
const actions = [];
const checkpoints = [];
page.on('pageerror', (error) => errors.push(`pageerror: ${error}`));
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
url.searchParams.set('server-http-base', serverBase);
url.searchParams.set('locale', 'zh');
if (process.env.XLQY_STATIC_ASSET_BASE) url.searchParams.set('asset-base', process.env.XLQY_STATIC_ASSET_BASE);
await page.goto(url.toString(), { waitUntil: 'domcontentloaded', timeout });
await page.waitForFunction((name) => {
  try {
    const value = JSON.parse(window.xlqy_render());
    return window.xlqy_ready === true && value.hud?.name === name
      && value.map?.cells_drawn > 0 && value.player?.sprite_drawn === true
      && value.system_effects?.minimap_visible === true
      && value.system_effects?.local_name_visible === true
      && value.system_effects?.local_life_visible === true;
  } catch { return false; }
}, character, { timeout });
await waitForActorAssets(page, { timeout, label: 'system E2E actor asset gate' });
await page.evaluate(() => window.xlqy_debug?.(true));

const render = () => page.evaluate(() => JSON.parse(window.xlqy_render()));
const uiState = () => page.evaluate(() => JSON.parse(window.xlqy_ui_state()));
const frames = () => page.evaluate(() => new Promise((done) => {
  requestAnimationFrame(() => requestAnimationFrame(done));
}));

async function pointerSemantic(id) {
  const center = await page.evaluate((semanticId) => {
    const node = (JSON.parse(window.xlqy_render()).ui_trace?.nodes ?? [])
      .find((entry) => entry.id === semanticId);
    if (!node?.visible || !node.rect) throw new Error(`missing pointer target ${semanticId}`);
    return [(node.rect.x + node.rect.width / 2) / 100, (node.rect.y + node.rect.height / 2) / 100];
  }, id);
  const canvas = page.locator('#game');
  const bounds = await canvas.boundingBox();
  if (!bounds) throw new Error('game canvas has no pointer bounds');
  const scale = Math.min(bounds.width / 800, bounds.height / 600);
  const position = {
    x: (bounds.width - 800 * scale) / 2 + center[0] * scale,
    y: (bounds.height - 600 * scale) / 2 + center[1] * scale,
  };
  await canvas.hover({ position });
  await frames();
  await canvas.click({ position, delay: 50 });
  await frames();
  actions.push({ pointerTarget: id, logicalCenter: center });
}

async function pointerWorld(x, y, label) {
  const canvas = page.locator('#game');
  const bounds = await canvas.boundingBox();
  if (!bounds) throw new Error('game canvas has no pointer bounds');
  const scale = Math.min(bounds.width / 800, bounds.height / 600);
  const position = {
    x: (bounds.width - 800 * scale) / 2 + x * scale,
    y: (bounds.height - 600 * scale) / 2 + y * scale,
  };
  await canvas.hover({ position });
  await frames();
  const coveringInteractions = await page.evaluate(([logicalX, logicalY]) =>
    (JSON.parse(window.xlqy_render()).ui_trace?.nodes ?? [])
      .filter((node) => node.visible && node.interaction && node.rect
        && logicalX >= node.rect.x / 100
        && logicalX <= (node.rect.x + node.rect.width) / 100
        && logicalY >= node.rect.y / 100
        && logicalY <= (node.rect.y + node.rect.height) / 100)
      .map((node) => node.id), [x, y]);
  await canvas.click({ position, delay: 50 });
  await frames();
  const after = await page.evaluate(() => ({
    open: JSON.parse(window.xlqy_render()).window.open,
    player: JSON.parse(window.xlqy_render()).player,
  }));
  actions.push({ worldPointer: label, logicalPoint: [x, y], coveringInteractions, after });
}

// The redesigned 系统设置 tabs; every Option.cpp checkbox is on exactly one.
const tabs = ['display', 'sound', 'game', 'language'];
const tabControls = {
  display: ['system.zoom.100', 'system.zoom.70', 'system.screen.windowed', 'system.screen.fullscreen'],
  sound: [],
  game: [],
  language: ['system.locale.zh', 'system.locale.en'],
};
// A world point left of the sheet (source x 150..650), clear of the HUD.
const worldPoint = [90, 330];
const tabToggles = {};

async function waitOption(index, checked) {
  await page.waitForFunction(([i, value]) =>
    JSON.parse(window.xlqy_ui_state()).system.options[i].checked === value, [index, checked], { timeout });
}

async function waitSemantic(id) {
  await page.waitForFunction((semanticId) =>
    JSON.parse(window.xlqy_render()).semantic_ids.includes(semanticId), id, { timeout });
}

async function waitLocaleRow(text) {
  await page.waitForFunction((value) => JSON.stringify(
    (JSON.parse(window.xlqy_render()).ui_trace?.nodes ?? [])
      .find((node) => node.id === 'system.locale')?.paint ?? []).includes(value), text, { timeout });
}

function tabOptions(entry) {
  return entry.semanticIds.filter((id) => /^system\.option\.\d+$/.test(id))
    .map((id) => Number(id.slice('system.option.'.length)));
}

function option(system, index) {
  return system.options[index]?.checked;
}

function overflow(value) {
  return (value.ui_trace?.nodes ?? []).filter((node) => {
    const size = node.components?.text_layout_size;
    return (node.id === 'window.System' || node.id.startsWith('system.'))
      && node.visible && node.components?.text_present && node.rect && size
      && (size[0] > node.rect.width || size[1] > node.rect.height);
  }).map((node) => node.id);
}

async function checkpoint(id, title) {
  await frames();
  const value = await render();
  const state = await uiState();
  const screenshot = `${id}.png`;
  const png = await cdp.send('Page.captureScreenshot', {
    format: 'png', fromSurface: true, captureBeyondViewport: false,
    clip: { x: 0, y: 0, width: 800, height: 600, scale: 1 },
  });
  await writeFile(resolve(outputDir, screenshot), png.data, 'base64');
  checkpoints.push({
    id, title, screenshot, open: value.window.open, system: state.system,
    effects: value.system_effects, player: value.player,
    semanticIds: value.semantic_ids, overflow: overflow(value),
  });
}

let report;
try {
  const initial = await render();
  const initialMarkerCount = initial.system_effects.minimap_entity_count;
  await pointerSemantic('hud.action.system');
  await page.waitForFunction(() => JSON.parse(window.xlqy_render()).window.open.includes('System'), null, { timeout });
  await checkpoint('00-tab-display', '系统设置 · 画面（画面缩放、显示模式与显示选项）');

  // 声音: toggle 音乐开关 off and back on with real clicks.
  await pointerSemantic('system.section.sound');
  await waitSemantic('system.option.4');
  await checkpoint('00-tab-sound', '系统设置 · 声音');
  await pointerSemantic('system.option.4');
  await waitOption(4, false);
  await pointerSemantic('system.option.4');
  await waitOption(4, true);
  tabToggles.sound = true;

  await pointerSemantic('system.section.game');
  await waitSemantic('system.option.21');
  await checkpoint('00-tab-game', '系统设置 · 游戏');

  // 语言: switch to English and back; the row shows the current value.
  await pointerSemantic('system.section.language');
  await waitSemantic('system.locale.en');
  await checkpoint('00-tab-language', '系统设置 · 语言');
  await pointerSemantic('system.locale.en');
  await waitLocaleRow('English');
  await pointerSemantic('system.locale.zh');
  await waitLocaleRow('中文');
  tabToggles.language = true;

  await pointerSemantic('system.section.display');
  await waitSemantic('system.option.13');
  await pointerSemantic('system.option.13');
  await page.waitForFunction(() => {
    const state = JSON.parse(window.xlqy_ui_state());
    const value = JSON.parse(window.xlqy_render());
    return state.system.options[13].checked === false
      && value.system_effects.minimap_visible === true
      && value.system_effects.minimap_entity_count === 0;
  }, null, { timeout });
  tabToggles.display = true;
  await checkpoint('01-minimap-entities-off', '关闭小地图 NPC/人物标记，主角标记保留');

  await pointerSemantic('system.option.24');
  await page.waitForFunction(() => JSON.parse(window.xlqy_render()).system_effects?.minimap_visible === false, null, { timeout });
  await checkpoint('02-minimap-off', '关闭小地图后地图和全部标记消失');

  await pointerSemantic('system.option.9');
  await pointerSemantic('system.option.8');
  await page.waitForFunction(() => {
    const effects = JSON.parse(window.xlqy_render()).system_effects;
    return effects.local_name_visible === false && effects.local_life_visible === false;
  }, null, { timeout });
  await checkpoint('03-player-overlays-off', '人物名称与生命显示选项作用于世界覆盖层');

  await pointerSemantic('system.screen.windowed');
  await page.waitForFunction(() => JSON.parse(window.xlqy_ui_state()).system.screen_mode === 'Windowed', null, { timeout });
  await pointerSemantic('system.screen.fullscreen');
  await page.waitForFunction(() => JSON.parse(window.xlqy_ui_state()).system.screen_mode === 'Fullscreen', null, { timeout });

  // Restore visible presentation options, then cover the negative branch of
  // Option.cpp's “移动关闭窗口” on the 游戏 tab. Source: a ground click always
  // runs; the option only decides whether CloseAllWindow follows it.
  await pointerSemantic('system.option.8');
  await pointerSemantic('system.option.9');
  await pointerSemantic('system.option.24');
  await pointerSemantic('system.option.13');
  await pointerSemantic('system.section.game');
  await waitSemantic('system.option.21');
  await pointerSemantic('system.option.21');
  await waitOption(21, false);
  tabToggles.game = true;
  const blockedStart = (await render()).player.predicted;
  await pointerWorld(worldPoint[0], worldPoint[1], 'close-windows-disabled');
  await page.waitForTimeout(600);
  const blockedEnd = (await render()).player.predicted;
  await checkpoint('04-move-close-disabled', '关闭“移动关闭窗口”时，世界点击不关闭系统设置');

  // Re-enable it while the panel is still open. The exact same world pointer
  // now closes System and starts a real movement request.
  await pointerSemantic('system.option.21');
  await waitOption(21, true);
  const movingStart = (await render()).player.predicted;
  await pointerWorld(worldPoint[0], worldPoint[1] - 60, 'close-windows-enabled');
  await page.waitForFunction(({ x, y }) => {
    const value = JSON.parse(window.xlqy_render());
    const point = value.player.predicted;
    return !value.window.open.includes('System') && Math.hypot(point[0] - x, point[1] - y) > 4;
  }, { x: movingStart[0], y: movingStart[1] }, { timeout: 10_000 });
  await checkpoint('05-move-closes-system', '开启“移动关闭窗口”后，同一点关闭面板并移动');

  await pointerSemantic('hud.action.system');
  await pointerSemantic('window.System.close');
  await page.waitForFunction(() => !JSON.parse(window.xlqy_render()).window.open.includes('System'), null, { timeout });
  await checkpoint('06-close-button', '原版关闭按钮使用真实指针关闭');

  const byId = Object.fromEntries(checkpoints.map((entry) => [entry.id, entry]));
  const tabRows = Object.fromEntries(tabs.map((tab) => [tab, byId[`00-tab-${tab}`]]));
  const first = tabRows.display;
  const markerOff = byId['01-minimap-entities-off'];
  const minimapOff = byId['02-minimap-off'];
  const overlaysOff = byId['03-player-overlays-off'];
  const blocked = byId['04-move-close-disabled'];
  const moved = byId['05-move-closes-system'];
  const listed = tabs.flatMap((tab) => tabOptions(tabRows[tab])).sort((a, b) => a - b);
  const assertions = {
    noHarnessFailure: true,
    noBrowserErrors: errors.length === 0,
    actualPointersOnly: actions.length === 26
      && actions.every((entry) => entry.pointerTarget || entry.worldPointer),
    // eee8fb5dd added 发送错误报告 (SystemOption::ErrorReports, index 25,
    // 游戏 tab, default on): the sheet now has 26 Option checkboxes.
    everyOptionOnExactlyOneTab: listed.length === 26 && listed.every((value, index) => value === index),
    sheetControlsOnTheirTabs: tabs.every((tab) => ['window.System', 'window.System.close', 'system.reset',
      ...tabs.map((name) => `system.section.${name}`), ...tabControls[tab]]
      .every((id) => tabRows[tab].semanticIds.includes(id))),
    oneOptionToggledOnEachTab: tabs.every((tab) => tabToggles[tab] === true),
    sourceDefaultsProjected: first.system.options.length === 26
      && option(first.system, 0) === true && option(first.system, 16) === false
      && option(first.system, 24) === true && option(first.system, 25) === true,
    minimapEntityToggleHasVisibleEffect: initialMarkerCount > 0
      && markerOff.effects.minimap_visible === true
      && markerOff.effects.minimap_entity_count === 0
      && markerOff.semanticIds.includes('hud.minimap.player'),
    minimapVisibilityToggleHasVisibleEffect: minimapOff.effects.minimap_visible === false
      && !minimapOff.semanticIds.includes('hud.minimap')
      && !minimapOff.semanticIds.includes('hud.minimap.player'),
    playerOverlayTogglesHaveVisibleEffect: overlaysOff.effects.local_name_visible === false
      && overlaysOff.effects.local_life_visible === false,
    screenModesAreTyped: actions.some((entry) => entry.pointerTarget === 'system.screen.windowed')
      && actions.some((entry) => entry.pointerTarget === 'system.screen.fullscreen'),
    disabledMoveCloseKeepsSystemOpen: blocked.open.includes('System'),
    enabledMoveCloseClosesAndMoves: !moved.open.includes('System')
      && Math.hypot(moved.player.predicted[0] - movingStart[0], moved.player.predicted[1] - movingStart[1]) > 4,
    closeButtonCovered: !byId['06-close-button'].open.includes('System'),
    restoredPresentationOptions: moved.effects.minimap_visible === true
      && moved.effects.local_name_visible === true && moved.effects.local_life_visible === true,
    noTextOverflow: checkpoints.every((entry) => entry.overflow.length === 0),
    nativeEightHundredBySixHundredEvidence: checkpoints.every((entry) => entry.screenshot.endsWith('.png')),
  };
  const passed = Object.values(assertions).every(Boolean);
  report = { schemaVersion: 1, generatedAt: new Date().toISOString(), passed,
    transport: 'binary FlatBuffers WebSocket', screenshotScale: '800x600 DPR 1',
    disabledBranchMotion: Math.hypot(blockedEnd[0] - blockedStart[0], blockedEnd[1] - blockedStart[1]),
    assertions, errors, actions, checkpoints };
  await writeFile(resolve(outputDir, 'report.json'), `${JSON.stringify(report, null, 2)}\n`);
  const checks = Object.entries(assertions)
    .map(([name, ok]) => `<li class="${ok ? 'pass' : 'fail'}">${ok ? '✓' : '✗'} ${name}</li>`).join('');
  const cards = checkpoints.map((entry) => `<section><h2>${entry.title}</h2><img src="${entry.screenshot}" width="800" height="600"><pre>${JSON.stringify({ open: entry.open, effects: entry.effects }, null, 2)}</pre></section>`).join('\n');
  await writeFile(resolve(outputDir, 'index.html'), `<!doctype html><html lang="zh-CN"><meta charset="utf-8"><title>系统设置 HUD E2E</title><style>body{margin:24px;background:#101719;color:#e8dfc4;font:14px/1.5 system-ui,sans-serif}.pass{color:#3fb950}.fail{color:#f85149}section{margin:24px 0;padding:16px;background:#172326}img{image-rendering:pixelated;max-width:100%;height:auto}pre{white-space:pre-wrap}</style><h1>系统设置 HUD · 分页设置真实指针 E2E</h1><ul>${checks}</ul>${cards}</html>`);
  if (!passed) throw new Error(`system HUD E2E failed: ${JSON.stringify(assertions)}`);
} catch (error) {
  errors.push(error.stack ?? String(error));
  if (!report) {
    report = { schemaVersion: 1, passed: false, assertions: { noHarnessFailure: false }, errors, actions, checkpoints };
    await writeFile(resolve(outputDir, 'report.json'), `${JSON.stringify(report, null, 2)}\n`);
  }
  throw error;
} finally {
  await context.close();
  await browser.close();
}
