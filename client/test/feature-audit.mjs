import { chromium } from 'playwright';

const url = `http://127.0.0.1:8894/?feature-audit=${Date.now()}`;
const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));
const browser = await chromium.launch({
  headless: true,
  args: [
    '--no-sandbox',
    '--enable-unsafe-swiftshader',
    '--use-angle=swiftshader',
    '--ignore-gpu-blocklist',
  ],
});
const page = await browser.newPage({ viewport: { width: 1280, height: 800 } });
const consoleErrors = [];
page.on('console', (message) => {
  if (message.type() === 'error') consoleErrors.push(message.text());
});
page.on('pageerror', (error) => consoleErrors.push(`pageerror: ${error}`));

const parseHook = async (hook) => page.evaluate((name) => {
  try {
    const value = window[name]?.();
    return typeof value === 'string' ? JSON.parse(value) : value;
  } catch (error) {
    return { __error: String(error) };
  }
}, hook);

await page.goto(url, { waitUntil: 'domcontentloaded', timeout: 60_000 });
await page.waitForFunction(() => window.xlqy_ready === true, null, { timeout: 90_000 });

let render = null;
for (let i = 0; i < 120; i += 1) {
  render = await parseHook('xlqy_render');
  if (render?.camera?.player_x != null && render?.map?.cells_drawn > 0) break;
  await sleep(500);
}

const baseline = {
  render,
  legacyState: await parseHook('xlqy_state'),
  uiState: await parseHook('xlqy_ui_state'),
  uiText: await page.evaluate(() => window.xlqy_ui_text?.() ?? ''),
};

const windows = ['Character', 'Inventory', 'Skill', 'LifeSkill', 'Trade'];
const audits = [];
for (const id of windows) {
  for (const other of windows) {
    await page.evaluate((name) => window.xlqy_ui?.(`close:${name}`), other);
  }
  await page.evaluate((name) => window.xlqy_ui?.(`open:${name}`), id);
  await sleep(800);
  const uiState = await parseHook('xlqy_ui_state');
  const currentRender = await parseHook('xlqy_render');
  const uiText = await page.evaluate(() => window.xlqy_ui_text?.() ?? '');
  const screenshot = `audit-${id.toLowerCase()}.png`;
  await page.screenshot({ path: screenshot, fullPage: false });
  audits.push({
    id,
    stateOpen: uiState?.open?.includes(id) ?? false,
    renderOpen: currentRender?.window?.open?.includes(id) ?? false,
    uiText,
    screenshot,
  });
}

console.log(JSON.stringify({
  url,
  baseline,
  audits,
  consoleErrors: [...new Set(consoleErrors)].slice(0, 30),
}, null, 2));

await browser.close();
