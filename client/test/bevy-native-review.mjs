import { mkdir, writeFile } from 'node:fs/promises';
import { resolve } from 'node:path';
import { chromium } from 'playwright';
import { installCdpTargetFilter } from './scenario-review/cdp-target-filter.mjs';

installCdpTargetFilter();

const baseUrl = process.env.XLQY_REVIEW_URL;
if (!baseUrl) throw new Error('XLQY_REVIEW_URL is required');
const outputDir = resolve(process.env.XLQY_REVIEW_OUTPUT ?? 'artifacts/bevy-native/latest');
const readyTimeoutMs = Number(process.env.XLQY_REVIEW_TIMEOUT_MS ?? 120_000);
const readiness = process.env.XLQY_REVIEW_READINESS ?? 'full';
const viewport = { width: 1280, height: 800 };
const allCases = [
  ['world', '世界、地图、角色与 HUD', null],
  ['character', '角色属性', 'Character'],
  ['inventory', '装备与 1000 格背包', 'Inventory'],
  ['skills', '战斗技能', 'Skill'],
  ['life-skills', '生活技能', 'LifeSkill'],
  ['trade', '交易', 'Trade'],
  ['guild', '帮派', 'Guild'],
  ['tasks', '任务日志', 'Task'],
  ['assistant', '服务端仙侣助手', 'Assistant'],
];
const requestedCases = new Set(
  (process.env.XLQY_REVIEW_CASES ?? '')
    .split(',')
    .map((value) => value.trim())
    .filter(Boolean),
);
const cases = requestedCases.size === 0
  ? allCases
  : allCases.filter(([id]) => requestedCases.has(id));
if (cases.length === 0) {
  throw new Error(`XLQY_REVIEW_CASES selected no known cases: ${[...requestedCases].join(',')}`);
}
const windows = ['Character', 'Inventory', 'Skill', 'LifeSkill', 'Task', 'TaskQuery', 'Nearby', 'Team', 'Friend', 'Trade', 'UserData', 'Storage', 'NpcSearch', 'Shop', 'Guild', 'Assistant', 'System'];
const escapeHtml = (value) => String(value)
  .replaceAll('&', '&amp;').replaceAll('<', '&lt;')
  .replaceAll('>', '&gt;').replaceAll('"', '&quot;');

await mkdir(outputDir, { recursive: true });
const browser = process.env.XLQY_CDP_URL
  ? await chromium.connectOverCDP(process.env.XLQY_CDP_URL)
  : await chromium.launch({
      headless: true,
      args: ['--no-sandbox', '--enable-unsafe-swiftshader', '--use-angle=swiftshader', '--ignore-gpu-blocklist'],
    });
const context = process.env.XLQY_CDP_URL
  ? browser.contexts()[0]
  : await browser.newContext({ viewport });
const errors = [];
const networkFailures = [];

const results = [];
for (const [id, title, windowId] of cases) {
  // A fresh renderer per case keeps the review harness deterministic even on
  // software WebGL hosts, where retaining six full-map compositor captures in
  // one GPU process can crash the page after the first capture.
  const page = await context.newPage();
  await page.setViewportSize(viewport);
  page.on('pageerror', (error) => errors.push(`${id}: pageerror: ${error.message}`));
  page.on('console', (message) => {
    if (message.type() === 'error') errors.push(`${id}: ${message.text()}`);
  });
  page.on('response', (response) => {
    if (response.status() >= 400) {
      networkFailures.push({ case: id, status: response.status(), url: response.url() });
    }
  });
  page.on('requestfailed', (request) => {
    networkFailures.push({
      case: id,
      error: request.failure()?.errorText ?? 'request failed',
      url: request.url(),
    });
  });
  await page.goto(baseUrl, { waitUntil: 'domcontentloaded', timeout: 120_000 });
  try {
    await page.waitForFunction(() => window.xlqy_ready === true, null, { timeout: readyTimeoutMs });
    await page.waitForFunction((mode) => {
      try {
        const render = JSON.parse(window.xlqy_render());
        if (mode === 'hud') {
          const ids = new Set(render.semantic_ids ?? []);
          return render.renderer === 'bevy-native'
            && render.actor_count > 0
            && render.hud?.name
            && ['hud.top', 'hud.top.life', 'hud.top.thew', 'hud.top.mana', 'hud.top.dander']
              .every((id) => ids.has(id));
        }
        return render.renderer === 'bevy-native'
          && render.actor_count > 0
          && render.map?.name
          && render.world_visual_count > 0
          && render.actor_sprites?.failed === 0
          && render.actor_sprites?.loaded === render.actor_count;
      } catch { return false; }
    }, readiness, { timeout: readyTimeoutMs });
  } catch (error) {
    const diagnostic = await page.evaluate(() => ({
      ready: window.xlqy_ready ?? null,
      ui: window.xlqy_ui_state?.() ?? null,
      render: window.xlqy_render?.() ?? null,
      boot: document.getElementById('boot')?.textContent ?? null,
    }));
    await writeFile(resolve(outputDir, `${id}-startup-diagnostic.json`), `${JSON.stringify({ diagnostic, errors, networkFailures }, null, 2)}\n`);
    await page.screenshot({ path: resolve(outputDir, `${id}-startup-diagnostic.png`) });
    throw error;
  }
  await page.waitForFunction(() => document.getElementById('boot') == null, null, { timeout: 15_000 });
  await page.evaluate((names) => names.forEach((name) => window.xlqy_ui?.(`close:${name}`)), windows);
  if (windowId) await page.evaluate((name) => window.xlqy_ui?.(`open:${name}`), windowId);
  await page.waitForTimeout(600);
  if (readiness !== 'hud') {
    await page.waitForFunction(() => {
      const render = JSON.parse(window.xlqy_render());
      return render.actor_sprites?.failed === 0
        && render.actor_sprites?.loaded === render.actor_count;
    }, null, { timeout: 30_000 });
  }
  const state = await page.evaluate(() => ({
    ui: JSON.parse(window.xlqy_ui_state()),
    render: JSON.parse(window.xlqy_render()),
  }));
  const file = `${String(results.length + 1).padStart(2, '0')}-${id}.png`;
  // Capture the compositor output directly; Playwright's high-level path can
  // return a black bitmap for accelerated WASM canvas frames.
  const cdp = await page.context().newCDPSession(page);
  const screenshot = await cdp.send('Page.captureScreenshot', {
    format: 'png',
    captureBeyondViewport: false,
    fromSurface: true,
  });
  await writeFile(resolve(outputDir, file), Buffer.from(screenshot.data, 'base64'));
  results.push({ id, title, file, state });
  await page.close();
}

const cards = results.map(({ title, file, state }) => `<article>
  <h2>${escapeHtml(title)}</h2>
  <img src="${escapeHtml(file)}" alt="${escapeHtml(title)}">
  <details><summary>typed state snapshot</summary><pre>${escapeHtml(JSON.stringify(state, null, 2))}</pre></details>
</article>`).join('\n');
const report = {
  generatedAt: new Date().toISOString(),
  baseUrl,
  viewport,
  cases: results,
  consoleErrors: [...new Set(errors)],
  networkFailures,
};
await writeFile(resolve(outputDir, 'report.json'), `${JSON.stringify(report, null, 2)}\n`);
await writeFile(resolve(outputDir, 'index.html'), `<!doctype html><html lang="zh-CN"><head>
<meta charset="utf-8"><base href="./"><title>XLQY Bevy 原生迁移验收</title>
<style>body{margin:24px;background:#10151b;color:#e9edf5;font:14px/1.5 system-ui,sans-serif}main{display:grid;grid-template-columns:repeat(2,minmax(0,1fr));gap:18px}article{padding:12px;border:1px solid #33404b;border-radius:10px;background:#18212a}img{width:100%;height:auto;background:#000}pre{white-space:pre-wrap;overflow:auto;max-height:360px;color:#b8d8d2}h1,h2{margin-top:0}.meta{color:#9aabb8}</style></head><body>
<h1>XLQY Bevy 原生迁移验收</h1><p class="meta">${escapeHtml(report.generatedAt)} · ${viewport.width}×${viewport.height} · typed state + screenshots（非 golden）</p>
<main>${cards}</main></body></html>`);
console.log(JSON.stringify({ outputDir, cases: results.length, consoleErrors: report.consoleErrors }, null, 2));
await browser.close();
