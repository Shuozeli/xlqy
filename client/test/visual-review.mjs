import { mkdir, readFile, writeFile } from 'node:fs/promises';
import { resolve } from 'node:path';
import { chromium } from 'playwright';

const baseUrl = process.env.XLQY_REVIEW_URL ?? 'http://127.0.0.1:8894/';
const outputDir = resolve(process.env.XLQY_REVIEW_OUTPUT ?? 'artifacts/visual-review/latest');
const viewport = { width: 1280, height: 800 };
const windows = ['Character', 'Inventory', 'Skill', 'LifeSkill', 'Trade'];
const shots = [
  { id: 'world', title: '世界与人物', file: '01-world.png' },
  { id: 'character', title: '角色属性', file: '02-character.png', window: 'Character' },
  { id: 'inventory', title: '装备与背包', file: '03-inventory.png', window: 'Inventory' },
  { id: 'skill', title: '技能窗口', file: '04-skill.png', window: 'Skill' },
  { id: 'life-skill', title: '生活技能', file: '05-life-skill.png', window: 'LifeSkill' },
  { id: 'trade', title: '交易栏', file: '06-trade.png', window: 'Trade' },
];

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
const consoleErrors = [];
page.on('console', (message) => {
  if (message.type() === 'error') consoleErrors.push(message.text());
});
page.on('pageerror', (error) => consoleErrors.push(`pageerror: ${error}`));

const readRender = () => page.evaluate(() => {
  try { return JSON.parse(window.xlqy_render?.() ?? 'null'); }
  catch { return null; }
});
const readUiState = () => page.evaluate(() => {
  try { return JSON.parse(window.xlqy_ui_state?.() ?? 'null'); }
  catch { return null; }
});
const dispatchUi = (command) => page.evaluate((value) => window.xlqy_ui?.(value), command);

const reviewUrl = new URL(baseUrl);
reviewUrl.searchParams.set('visual-review', String(Date.now()));
await page.goto(reviewUrl.toString(), { waitUntil: 'domcontentloaded', timeout: 60_000 });
await page.waitForFunction(() => window.xlqy_ready === true, null, { timeout: 90_000 });
await page.waitForFunction(() => {
  try {
    const render = JSON.parse(window.xlqy_render());
    return render.frame_rendered === true
      && render.camera?.player_x != null
      && render.map?.cells_drawn > 0
      && render.player?.sprite_drawn === true
      && render.sprites_ready > 0;
  } catch {
    return false;
  }
}, null, { timeout: 90_000 });
// The HTML boot message intentionally survives the first few seconds while the
// WASM bundle initializes. Never capture it on top of an otherwise-ready frame.
await page.waitForFunction(() => document.getElementById('boot') == null, null, { timeout: 10_000 });
await sleep(1_500);

const initialRender = await readRender();
const profession = initialRender?.hud?.profession;
if (!['', '释家', '道家', '儒家'].includes(profession)) {
  throw new Error(`non-canonical profession label received from FlatBuffers: ${JSON.stringify(profession)}`);
}

const results = [];
for (const shot of shots) {
  for (const id of windows) await dispatchUi(`close:${id}`);
  if (shot.window) {
    await dispatchUi(`open:${shot.window}`);
    await page.waitForFunction((id) => {
      try { return JSON.parse(window.xlqy_ui_state()).open.includes(id); }
      catch { return false; }
    }, shot.window, { timeout: 10_000 });
  }
  await sleep(800);

  const render = await readRender();
  const uiState = await readUiState();
  const path = resolve(outputDir, shot.file);
  await page.screenshot({ path, fullPage: false });
  results.push({
    ...shot,
    path,
    openWindows: uiState?.open ?? [],
    renderedWindows: render?.window?.open ?? [],
    player: render?.player ?? null,
    map: render?.map ?? null,
    hudLoaded: render?.hud != null,
    profession: render?.hud?.profession ?? null,
    windowManifestLoaded: render?.window?.manifest_loaded ?? false,
  });
}

const generatedAt = new Date().toISOString();
const cards = results.map((result) => `
  <article>
    <h2>${escapeHtml(result.title)}</h2>
    <p>${escapeHtml(result.file)} · open=${escapeHtml(result.openWindows.join(', ') || 'none')}</p>
    <img src="${escapeHtml(result.file)}" alt="${escapeHtml(result.title)}">
  </article>`).join('\n');
const reportHtml = `<!doctype html>
<html lang="zh-CN"><meta charset="utf-8">
<title>XLQY 视觉验收</title>
<style>
  body { margin: 24px; color: #e9edf5; background: #11151b; font: 14px/1.5 system-ui, sans-serif; }
  h1 { margin: 0 0 4px; } .meta { color: #9ba7b8; margin: 0 0 20px; }
  main { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 18px; }
  article { padding: 12px; border: 1px solid #303845; border-radius: 10px; background: #181e27; }
  h2 { margin: 0; font-size: 17px; } p { margin: 2px 0 10px; color: #9ba7b8; }
  img { display: block; width: 100%; height: auto; border-radius: 6px; background: #000; }
</style>
<h1>XLQY 视觉验收</h1><p class="meta">${escapeHtml(generatedAt)} · ${viewport.width}×${viewport.height}</p>
<main>${cards}</main></html>`;
await writeFile(resolve(outputDir, 'index.html'), reportHtml);

const overviewCards = await Promise.all(results.map(async (result) => {
  const bytes = await readFile(result.path);
  return cardsForOverview(result, bytes.toString('base64'));
}));
function cardsForOverview(result, base64) {
  return `<article><h2>${escapeHtml(result.title)}</h2><img src="data:image/png;base64,${base64}"></article>`;
}
await page.setContent(`<!doctype html><meta charset="utf-8"><style>
  body { margin: 18px; background: #11151b; color: white; font-family: system-ui, sans-serif; }
  h1 { margin: 0 0 14px; } main { display: grid; grid-template-columns: 1fr 1fr; gap: 14px; }
  article { background: #181e27; border: 1px solid #303845; border-radius: 8px; padding: 9px; }
  h2 { margin: 0 0 7px; font-size: 17px; } img { display: block; width: 100%; }
</style><h1>XLQY 视觉验收</h1><main>${overviewCards.join('')}</main>`, { waitUntil: 'load' });
await page.screenshot({ path: resolve(outputDir, '00-overview.png'), fullPage: true });

const report = {
  generatedAt,
  url: reviewUrl.toString(),
  viewport,
  outputDir,
  results,
  consoleErrors: [...new Set(consoleErrors)],
};
await writeFile(resolve(outputDir, 'report.json'), `${JSON.stringify(report, null, 2)}\n`);
console.log(JSON.stringify(report, null, 2));
await browser.close();
