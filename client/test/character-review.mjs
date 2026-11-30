import { mkdir, writeFile } from 'node:fs/promises';
import { resolve } from 'node:path';
import { chromium } from 'playwright';

const baseUrl = process.env.XLQY_REVIEW_URL ?? 'http://127.0.0.1:8894/';
const outputDir = resolve(process.env.XLQY_REVIEW_OUTPUT ?? 'artifacts/character-review/latest');
const viewport = { width: 1280, height: 800 };
const sleep = (ms) => new Promise((resolveSleep) => setTimeout(resolveSleep, ms));
const escapeHtml = (value) => String(value)
  .replaceAll('&', '&amp;')
  .replaceAll('<', '&lt;')
  .replaceAll('>', '&gt;')
  .replaceAll('"', '&quot;');

await mkdir(outputDir, { recursive: true });
const browser = await chromium.launch({
  headless: true,
  args: [
    '--no-sandbox',
    '--enable-unsafe-swiftshader',
    '--use-angle=swiftshader',
    '--ignore-gpu-blocklist',
  ],
});
const page = await browser.newPage({ viewport });
const cdp = await page.context().newCDPSession(page);
const errors = [];
page.on('console', (message) => {
  if (message.type() === 'error') errors.push(message.text());
});
page.on('pageerror', (error) => errors.push(`pageerror: ${error}`));

const stamp = Date.now();
const url = new URL(baseUrl);
url.searchParams.set('account', `character-review-${stamp}`);
url.searchParams.set('password', 'dev');
url.searchParams.set('char', `测${String(stamp).slice(-7)}`);
url.searchParams.set('character-review', String(stamp));
await page.goto(url.toString(), { waitUntil: 'domcontentloaded', timeout: 60_000 });
await page.waitForFunction(() => window.xlqy_ready === true, null, { timeout: 90_000 });
await page.waitForFunction(() => {
  try {
    const render = JSON.parse(window.xlqy_render());
    return render.frame_rendered === true
      && render.map?.cells_drawn > 0
      && render.player?.sprite_drawn === true;
  } catch {
    return false;
  }
}, null, { timeout: 90_000 });
await page.waitForFunction(() => document.getElementById('boot') == null, null, { timeout: 10_000 });

const dispatch = (command) => page.evaluate((value) => window.xlqy_ui(value), command);
const readRender = () => page.evaluate(() => JSON.parse(window.xlqy_render()));
const readUi = () => page.evaluate(() => JSON.parse(window.xlqy_ui_state()));
const waitCharacter = (predicateSource, argument = null) => page.waitForFunction(
  ({ source, argument: expected }) => {
    const character = JSON.parse(window.xlqy_render()).window?.character;
    return character != null && Function('character', 'expected', `return (${source})`)(character, expected);
  },
  { source: predicateSource, argument },
  { timeout: 10_000 },
);

await dispatch('open:Character');
await waitCharacter('character.pending.every((value) => value === 0)');
await sleep(800);

const shots = [];
async function capture(id, title, file) {
  const render = await readRender();
  const uiState = await readUi();
  // Bevy continuously renders its canvas, so Playwright's high-level
  // screenshot stability wait can time out even though the requested frame is
  // complete. Capture the current compositor surface directly.
  const screenshot = await cdp.send('Page.captureScreenshot', {
    format: 'png',
    fromSurface: true,
    captureBeyondViewport: false,
  });
  await writeFile(resolve(outputDir, file), screenshot.data, 'base64');
  shots.push({
    id,
    title,
    file,
    character: render.window.character,
    pendingAlloc: uiState.pending_alloc,
  });
}

await capture('default', '默认角色属性', '01-default.png');
const before = shots[0].character;
if (before.potential < 1) throw new Error(`test character has no allocatable point: ${before.potential}`);

await dispatch('alloc:力');
await waitCharacter('character.pending[0] === 1 && character.confirm_visible === true');
await sleep(300);
await capture('staged', '暂存力量 +1', '02-staged.png');

await dispatch('cancelalloc');
await waitCharacter('character.pending.every((value) => value === 0) && character.confirm_visible === false');
await sleep(300);
await capture('cancelled', '取消后恢复', '03-cancelled.png');

await dispatch('alloc:力');
await waitCharacter('character.pending[0] === 1');
await dispatch('confirmalloc');
await waitCharacter(
  'character.pending.every((value) => value === 0) && character.stats[0] === expected',
  before.stats[0] + 1,
);
await sleep(500);
await capture('confirmed', '确定后服务端回写', '04-confirmed.png');

const assertions = {
  characterWindowRendered: shots.every((shot) => shot.character != null),
  sourceProfession: ['', '释家', '道家', '儒家'].includes(before.profession),
  stagedLocally: shots[1].character.pending[0] === 1
    && shots[1].character.stats[0] === before.stats[0],
  cancelRestored: shots[2].character.pending.every((value) => value === 0)
    && shots[2].character.stats[0] === before.stats[0],
  serverConfirmed: shots[3].character.pending.every((value) => value === 0)
    && shots[3].character.stats[0] === before.stats[0] + 1,
  noConsoleErrors: errors.length === 0,
};
const passed = Object.values(assertions).every(Boolean);
const generatedAt = new Date().toISOString();
const cards = shots.map((shot) => `<article><h2>${escapeHtml(shot.title)}</h2>
  <p>力量=${shot.character.stats[0]} · 暂存=${shot.character.pending[0]} · 潜能=${shot.character.potential}</p>
  <img src="${escapeHtml(shot.file)}" alt="${escapeHtml(shot.title)}"></article>`).join('\n');
const checks = Object.entries(assertions).map(([name, ok]) =>
  `<li class="${ok ? 'pass' : 'fail'}">${ok ? '✓' : '✗'} ${escapeHtml(name)}</li>`).join('');
await writeFile(resolve(outputDir, 'index.html'), `<!doctype html><html lang="zh-CN"><meta charset="utf-8">
<title>XLQY 角色属性 E2E</title><style>body{margin:24px;background:#0d1117;color:#e6edf3;font:14px/1.5 system-ui,sans-serif}main{display:grid;grid-template-columns:repeat(2,minmax(0,1fr));gap:18px}article{padding:14px;background:#161b22;border:1px solid #30363d;border-radius:10px}img{width:100%;border-radius:6px}.pass{color:#3fb950}.fail{color:#f85149}p{color:#9da7b3}</style>
<h1>原版角色属性窗口</h1><p>${generatedAt} · 所有操作由 window.xlqy_ui Console Command 驱动，没有鼠标点击。</p>
<ul>${checks}</ul><main>${cards}</main></html>`);
const report = { generatedAt, url: url.toString(), viewport, passed, assertions, shots, errors };
await writeFile(resolve(outputDir, 'report.json'), `${JSON.stringify(report, null, 2)}\n`);
console.log(JSON.stringify(report, null, 2));
await browser.close();
if (!passed) process.exitCode = 1;
