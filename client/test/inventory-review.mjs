import { mkdir, writeFile } from 'node:fs/promises';
import { resolve } from 'node:path';
import { chromium } from 'playwright';

const baseUrl = process.env.XLQY_REVIEW_URL ?? 'http://127.0.0.1:8894/';
const outputDir = resolve(process.env.XLQY_REVIEW_OUTPUT ?? 'artifacts/inventory-review/latest');
const viewport = { width: 1280, height: 800 };
const sleep = (ms) => new Promise((resolveSleep) => setTimeout(resolveSleep, ms));
const escapeHtml = (value) => String(value)
  .replaceAll('&', '&amp;').replaceAll('<', '&lt;')
  .replaceAll('>', '&gt;').replaceAll('"', '&quot;');

await mkdir(resolve(outputDir, 'states'), { recursive: true });
const browser = await chromium.launch({
  headless: true,
  args: ['--no-sandbox', '--enable-unsafe-swiftshader', '--use-angle=swiftshader', '--ignore-gpu-blocklist'],
});
const page = await browser.newPage({ viewport });
const cdp = await page.context().newCDPSession(page);
const errors = [];
page.on('console', (message) => { if (message.type() === 'error') errors.push(message.text()); });
page.on('pageerror', (error) => errors.push(`pageerror: ${error}`));

const stamp = Date.now();
const url = new URL(baseUrl);
url.searchParams.set('account', `inventory-review-${stamp}`);
url.searchParams.set('password', 'dev');
url.searchParams.set('char', `包${String(stamp).slice(-7)}`);
url.searchParams.set('inventory-review', String(stamp));
await page.goto(url.toString(), { waitUntil: 'domcontentloaded', timeout: 60_000 });
await page.waitForFunction(() => window.xlqy_ready === true, null, { timeout: 90_000 });
await page.waitForFunction(() => {
  try {
    const render = JSON.parse(window.xlqy_render());
    return render.frame_rendered === true && render.map?.cells_drawn > 0
      && render.player?.sprite_drawn === true;
  } catch { return false; }
}, null, { timeout: 90_000 });
await page.waitForFunction(() => document.getElementById('boot') == null, null, { timeout: 10_000 });

const dispatch = (command) => page.evaluate((value) => window.xlqy_ui(value), command);
const render = () => page.evaluate(() => JSON.parse(window.xlqy_render()));
const uiState = () => page.evaluate(() => JSON.parse(window.xlqy_ui_state()));
const uiText = () => page.evaluate(() => window.xlqy_ui_text());
const waitInventory = (source) => page.waitForFunction((predicate) => {
  const value = JSON.parse(window.xlqy_render()).window?.inventory;
  return value != null && Function('inventory', `return (${predicate})`)(value);
}, source, { timeout: 10_000 });
const waitCarry = (source) => page.waitForFunction((predicate) => {
  const value = JSON.parse(window.xlqy_ui_state()).carried;
  return Function('carried', `return (${predicate})`)(value);
}, source, { timeout: 10_000 });

await dispatch('open:Inventory');
await waitInventory('inventory.bag_pages === 25 && inventory.bag.length === 40');

const shots = [];
async function capture(id, title, file) {
  // Item textures are requested only once their slots are projected; give the
  // browser a frame budget before capturing the visual artifact.
  await sleep(900);
  const currentRender = await render();
  const currentUi = await uiState();
  const currentText = await uiText();
  // Capture the compositor frame directly. Playwright's high-level screenshot
  // waits for a continuously-rendering Bevy canvas to become stable and can
  // time out even though the requested frame is already complete.
  const screenshot = await cdp.send('Page.captureScreenshot', {
    format: 'png',
    fromSurface: true,
    captureBeyondViewport: false,
  });
  await writeFile(resolve(outputDir, file), screenshot.data, 'base64');
  const uiStateFile = `states/${id}-ui-state.json`;
  const renderStateFile = `states/${id}-render-state.json`;
  const uiTextFile = `states/${id}-ui-text.txt`;
  await Promise.all([
    writeFile(resolve(outputDir, uiStateFile), `${JSON.stringify(currentUi, null, 2)}\n`),
    writeFile(resolve(outputDir, renderStateFile), `${JSON.stringify(currentRender, null, 2)}\n`),
    writeFile(resolve(outputDir, uiTextFile), currentText),
  ]);
  shots.push({
    id,
    title,
    file,
    uiStateFile,
    renderStateFile,
    uiTextFile,
    uiState: currentUi,
    inventory: currentRender.window.inventory,
    carried: currentUi.carried,
  });
}

await capture('default', '原版 8×5 可见区 · 第 1/25 页', '01-default.png');
const initial = shots[0].inventory;
const equipCandidate = initial.bag.find((cell) => cell.item?.name === '雪刃虎');
if (!equipCandidate) throw new Error('fresh character is missing 雪刃虎');
const bagSlot = equipCandidate.index;
const equipSlot = 9;

await dispatch('bagpage:1');
await waitInventory('inventory.bag_page === 1 && inventory.bag[0].index === 40');
await capture('page-two-empty', '第 2/25 页 · 全局槽位 40–79', '02-page-two-empty.png');

await dispatch('bagpage:0');
await waitInventory('inventory.bag_page === 0');
await dispatch(`slotclick:Bag:${bagSlot}`);
await waitCarry(`carried?.source === "Bag:${bagSlot}"`);
await dispatch('bagpage:1');
await waitInventory('inventory.bag_page === 1');
await capture('cross-page-held', '跨页携带 · 切页不丢失光标物品', '03-cross-page-held.png');

await dispatch('slotclick:Bag:40');
await waitCarry('carried == null');
await waitInventory('inventory.bag.find((cell) => cell.index === 40)?.item?.name === "雪刃虎"');
await capture('cross-page-moved', '跨页放下 · 服务端回写到全局槽位 40', '04-cross-page-moved.png');

await dispatch('bagpage:0');
await waitInventory(`inventory.bag_page === 0 && inventory.bag.find((cell) => cell.index === ${bagSlot})?.item == null`);
await capture('source-page-cleared', '返回第 1 页 · 原槽位已由服务端清空', '05-source-page-cleared.png');

await dispatch('sortbag');
await waitInventory('inventory.bag_page === 0 && inventory.bag.some((cell) => cell.item?.name === "雪刃虎")');
await capture('sorted', '底部“整理” · 服务端将跨页物品紧凑回首页', '06-sorted.png');
const sortedSlot = shots.at(-1).inventory.bag.find((cell) => cell.item?.name === '雪刃虎').index;

await dispatch('bagpage:1');
await waitInventory('inventory.bag_page === 1 && inventory.bag.find((cell) => cell.index === 40)?.item == null');
await capture('sorted-page-two-empty', '整理后第 2 页 · 全局槽位 40 已清空', '07-sorted-page-two-empty.png');
await dispatch('bagpage:0');
await waitInventory('inventory.bag_page === 0');

await dispatch(`slotclick:Bag:${sortedSlot}`);
await waitCarry(`carried?.source === "Bag:${sortedSlot}"`);
await dispatch('slotclick:Equip:7');
await waitCarry(`carried?.source === "Bag:${sortedSlot}"`);
await capture('wrong-target', '错误装备槽被拒绝，物品仍由光标持有', '08-wrong-target.png');

await dispatch(`slotclick:Equip:${equipSlot}`);
await waitInventory(`inventory.equip[${equipSlot}]?.name === "雪刃虎"`);
await waitCarry('carried == null');
await capture('equipped', '正确槽位装备并由服务端回写', '09-equipped.png');

await dispatch(`slotclick:Equip:${equipSlot}`);
await waitCarry(`carried?.source === "Equip:${equipSlot}"`);
await dispatch(`slotclick:Bag:${sortedSlot}`);
await waitInventory(`inventory.equip[${equipSlot}] == null && inventory.bag.find((cell) => cell.index === ${sortedSlot})?.item?.name === "雪刃虎"`);
await waitCarry('carried == null');
await capture('unequipped', '卸下装备回到指定背包格', '10-unequipped.png');

const final = shots.at(-1).inventory;
const shot = (id) => shots.find((entry) => entry.id === id);
const assertions = {
  productPagedBag: initial.bag_page === 0 && initial.bag_pages === 25 && initial.bag.length === 40,
  pageUsesGlobalSlots: shot('page-two-empty').inventory.bag[0].index === 40
    && shot('page-two-empty').inventory.bag[39].index === 79,
  sourceAttributes: initial.attributes.length === 6 && initial.attributes.every(Number.isFinite),
  catalogueIcons: initial.bag.filter((cell) => cell.item).every((cell) => cell.item.icon.length > 0),
  incrementalIconsPreserved: [shot('cross-page-moved').inventory, shot('sorted').inventory, final]
    .every((inventory) => inventory.bag.filter((cell) => cell.item)
      .every((cell) => cell.item.icon.length > 0)
      && inventory.equip.filter(Boolean).every((item) => item.icon.length > 0)),
  carrySurvivesPageChange: shot('cross-page-held').carried?.source === `Bag:${bagSlot}`,
  crossPageMoveWrittenByServer: shot('cross-page-moved').inventory.bag[0].item?.name === '雪刃虎'
    && shot('source-page-cleared').inventory.bag.find((cell) => cell.index === bagSlot)?.item == null,
  sortedByServer: shot('sorted').inventory.bag
    .find((cell) => cell.index === sortedSlot)?.item?.name === '雪刃虎'
    && shot('sorted-page-two-empty').inventory.bag[0].item == null,
  wrongTargetRejected: shot('wrong-target').carried?.source === `Bag:${sortedSlot}`,
  equippedByServer: shot('equipped').inventory.equip[equipSlot]?.name === '雪刃虎'
    && shot('equipped').carried == null,
  unequippedByServer: final.equip[equipSlot] == null
    && final.bag.find((cell) => cell.index === sortedSlot)?.item?.name === '雪刃虎',
  completeUiStateCaptured: shots.every((entry) => Array.isArray(entry.uiState.windows)
    && entry.uiState.windows.length >= 16
    && new Set(entry.uiState.windows.map((window) => window.id)).size === entry.uiState.windows.length
    && entry.uiState.windows.find((window) => window.id === 'Inventory')?.tab === entry.inventory.bag_page),
  noConsoleErrors: errors.length === 0,
};
const passed = Object.values(assertions).every(Boolean);
const checks = Object.entries(assertions).map(([name, ok]) =>
  `<li class="${ok ? 'pass' : 'fail'}">${ok ? '✓' : '✗'} ${escapeHtml(name)}</li>`).join('');
const cards = shots.map((entry) => `<article><h2>${escapeHtml(entry.title)}</h2>
  <p>页：${entry.inventory.bag_page + 1}/${entry.inventory.bag_pages} · 光标：${escapeHtml(entry.carried?.name ?? '空')}</p>
  <img src="${escapeHtml(entry.file)}" alt="${escapeHtml(entry.title)}">
  <details open><summary>完整 UI model state</summary><pre>${escapeHtml(JSON.stringify(entry.uiState, null, 2))}</pre></details>
  <details><summary>Typed inventory view state</summary><pre>${escapeHtml(JSON.stringify(entry.inventory, null, 2))}</pre></details>
  <p><a href="${escapeHtml(entry.uiStateFile)}">UI state</a> · <a href="${escapeHtml(entry.renderStateFile)}">完整 render state</a> · <a href="${escapeHtml(entry.uiTextFile)}">文本投影</a></p>
</article>`).join('\n');
const generatedAt = new Date().toISOString();
await writeFile(resolve(outputDir, 'index.html'), `<!doctype html><html lang="zh-CN"><meta charset="utf-8">
<title>XLQY 分页背包 E2E</title><style>body{margin:24px;background:#0d1117;color:#e6edf3;font:14px/1.5 system-ui,sans-serif}main{display:grid;grid-template-columns:minmax(0,1fr);gap:18px;max-width:1400px}article{padding:14px;background:#161b22;border:1px solid #30363d;border-radius:10px}img{width:100%;border-radius:6px}details{margin-top:12px}pre{overflow:auto;max-height:32rem;padding:12px;background:#0d1117;border-radius:6px;color:#b7c3d0}.pass{color:#3fb950}.fail{color:#f85149}p{color:#9da7b3}a{color:#58a6ff}</style>
<h1>1000 格分页背包与装备 E2E</h1><p>${generatedAt} · 原版 8×5 可见区不变，底部新增独立操作栏（上页 / 无边框页码文本 / 下页 / 整理）。所有操作由 window.xlqy_ui Console Command 驱动，没有鼠标点击。每帧附完整 UI state 和 render state。</p>
<ul>${checks}</ul><main>${cards}</main></html>`);
const report = { generatedAt, url: url.toString(), viewport, passed, assertions, shots, errors };
await writeFile(resolve(outputDir, 'report.json'), `${JSON.stringify(report, null, 2)}\n`);
console.log(JSON.stringify(report, null, 2));
await browser.close();
if (!passed) process.exitCode = 1;
