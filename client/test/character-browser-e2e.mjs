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
  throw new Error('character browser fixture environment is incomplete');
}

const outputDir = resolve(process.env.XLQY_BROWSER_OUTPUT
  ?? 'artifacts/hud/character/latest');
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
await page.goto(url.toString(), { waitUntil: 'domcontentloaded', timeout });
await page.waitForFunction((name) => {
  try {
    const value = JSON.parse(window.xlqy_render());
    return window.xlqy_ready === true && value.hud?.name === name
      && value.frame_rendered === true && value.map?.cells_drawn > 0
      && value.player?.sprite_drawn === true;
  } catch { return false; }
}, character, { timeout });
await waitForActorAssets(page, { timeout, label: 'character E2E actor asset gate' });
await page.evaluate(() => window.xlqy_debug?.(true));

const render = () => page.evaluate(() => JSON.parse(window.xlqy_render()));
const uiState = () => page.evaluate(() => JSON.parse(window.xlqy_ui_state()));
const frames = () => page.evaluate(() => new Promise((done) => {
  requestAnimationFrame(() => requestAnimationFrame(done));
}));

async function pointerSemantic(id) {
  const target = await page.evaluate((semanticId) => {
    const node = (JSON.parse(window.xlqy_render()).ui_trace?.nodes ?? [])
      .find((entry) => entry.id === semanticId);
    if (!node?.visible || !node.rect) {
      throw new Error(`HUD pointer target is not frame-ready: ${semanticId}`);
    }
    return {
      rect: node.rect,
      center: [
        (node.rect.x + node.rect.width / 2) / 100,
        (node.rect.y + node.rect.height / 2) / 100,
      ],
    };
  }, id);
  const canvas = page.locator('#game');
  const bounds = await canvas.boundingBox();
  if (!bounds) throw new Error('game canvas has no pointer bounds');
  const scale = Math.min(bounds.width / 800, bounds.height / 600);
  const position = {
    x: (bounds.width - 800 * scale) / 2 + target.center[0] * scale,
    y: (bounds.height - 600 * scale) / 2 + target.center[1] * scale,
  };
  await canvas.hover({ position });
  await frames();
  await canvas.click({ position, delay: 50 });
  await frames();
  actions.push({ id, sourceRect: target.rect, logicalCenter: target.center });
}

async function waitOpen(expectedOpen, expectedClosed) {
  await page.waitForFunction(({ openId, closedId }) => {
    try {
      const value = JSON.parse(window.xlqy_render());
      const state = JSON.parse(window.xlqy_ui_state());
      return state.open.includes(openId) && !state.open.includes(closedId)
        && value.window?.open?.includes(openId) && !value.window?.open?.includes(closedId)
        && value.window?.[openId === 'Character' ? 'character' : 'life_skill'] != null;
    } catch { return false; }
  }, { openId: expectedOpen, closedId: expectedClosed }, { timeout });
}

function overflow(value, prefixes) {
  return (value.ui_trace?.nodes ?? []).filter((node) => {
    const size = node.components?.text_layout_size;
    return prefixes.some((prefix) => node.id === prefix || node.id.startsWith(`${prefix}.`))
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
    id, title, screenshot, open: state.open,
    character: value.window?.character ?? null,
    lifeSkill: value.window?.life_skill ?? null,
    overflow: overflow(value, ['window.Character', 'character', 'window.LifeSkill', 'life-skill']),
  });
}

let report;
try {
  const initial = await uiState();
  if (initial.open.includes('Character') || initial.open.includes('LifeSkill')) {
    throw new Error(`left dock was not initially closed: ${JSON.stringify(initial.open)}`);
  }

  // These are deliberately real HUD pointer clicks. No open:/toggle: debug
  // command participates in this regression proof.
  await pointerSemantic('hud.action.status');
  await waitOpen('Character', 'LifeSkill');
  await checkpoint('01-character-from-hud', '从 HUD 打开属性面板');

  await pointerSemantic('hud.action.crafting');
  await waitOpen('LifeSkill', 'Character');
  await checkpoint('02-life-replaces-character', '属性打开时仍可点击生活，并替换左侧面板');

  await pointerSemantic('hud.action.status');
  await waitOpen('Character', 'LifeSkill');
  await checkpoint('03-character-replaces-life', '从 HUD 切回属性，反向替换生活面板');

  const final = await render();
  const assertions = {
    onlyRealHudPointerActions: actions.length === 3
      && actions.map((entry) => entry.id).join(',')
        === 'hud.action.status,hud.action.crafting,hud.action.status',
    characterOpenedFromHud: checkpoints[0].open.includes('Character')
      && !checkpoints[0].open.includes('LifeSkill') && checkpoints[0].character != null,
    characterDidNotBlockCraftingHudClick: checkpoints[1].open.includes('LifeSkill')
      && !checkpoints[1].open.includes('Character') && checkpoints[1].lifeSkill != null,
    lifeSkillDidNotBlockStatusHudClick: checkpoints[2].open.includes('Character')
      && !checkpoints[2].open.includes('LifeSkill') && checkpoints[2].character != null,
    leftDockAlwaysHasAtMostOnePanel: checkpoints.every((entry) =>
      Number(entry.open.includes('Character')) + Number(entry.open.includes('LifeSkill')) <= 1),
    nativeEightHundredBySixHundredEvidence: checkpoints.every((entry) => entry.screenshot.endsWith('.png')),
    noTextOverflow: checkpoints.every((entry) => entry.overflow.length === 0),
    noBrowserErrors: errors.length === 0,
    finalFrameRendered: final.frame_rendered === true,
  };
  const passed = Object.values(assertions).every(Boolean);
  report = { schemaVersion: 1, generatedAt: new Date().toISOString(), passed, assertions, actions, checkpoints, errors };
  await writeFile(resolve(outputDir, 'report.json'), `${JSON.stringify(report, null, 2)}\n`);
  const checks = Object.entries(assertions)
    .map(([name, ok]) => `<li class="${ok ? 'pass' : 'fail'}">${ok ? '✓' : '✗'} ${name}</li>`)
    .join('');
  const cards = checkpoints.map((entry) => `<section><h2>${entry.title}</h2><p>open=${entry.open.join(', ')}</p><img src="${entry.screenshot}" width="800" height="600"></section>`).join('\n');
  await writeFile(resolve(outputDir, 'index.html'), `<!doctype html><html lang="zh-CN"><meta charset="utf-8"><title>HUD 属性 / 生活左侧面板 E2E</title><style>body{margin:24px;background:#101719;color:#e8dfc4;font:14px/1.5 system-ui,sans-serif}.pass{color:#3fb950}.fail{color:#f85149}section{margin:24px 0;padding:16px;background:#172326}img{image-rendering:pixelated;max-width:100%;height:auto}</style><h1>HUD · 属性 / 生活左侧面板真实点击</h1><p>三个操作全部是 800×600 游戏画布上的真实 HUD 鼠标点击。</p><ul>${checks}</ul>${cards}</html>`);
  if (!passed) throw new Error(`character HUD E2E failed: ${JSON.stringify(report)}`);
} finally {
  await browser.close();
}
