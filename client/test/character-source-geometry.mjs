import { mkdir, writeFile } from 'node:fs/promises';
import { resolve } from 'node:path';
import { chromium } from 'playwright';

const configuredUrl = process.env.XLQY_REVIEW_URL;
if (!configuredUrl) throw new Error('XLQY_REVIEW_URL is required');

const outputDir = resolve(
  process.env.XLQY_REVIEW_OUTPUT ?? 'artifacts/character-source-geometry/latest',
);
const mode = process.env.XLQY_DIFF_MODE ?? 'audit';
if (!['audit', 'gate'].includes(mode)) throw new Error(`invalid XLQY_DIFF_MODE: ${mode}`);
const escapeHtml = (value) => String(value)
  .replaceAll('&', '&amp;').replaceAll('<', '&lt;')
  .replaceAll('>', '&gt;').replaceAll('"', '&quot;');

const targetUrl = new URL(configuredUrl);
const fixtureStamp = Date.now();
targetUrl.searchParams.set('account', `character-geometry-${fixtureStamp}`);
targetUrl.searchParams.set('password', 'dev');
targetUrl.searchParams.set('char', `形${String(fixtureStamp).slice(-7)}`);

await mkdir(outputDir, { recursive: true });
const browser = await chromium.launch({
  headless: true,
  args: ['--no-sandbox', '--enable-unsafe-swiftshader', '--use-angle=swiftshader', '--ignore-gpu-blocklist'],
});
const page = await browser.newPage({ viewport: { width: 800, height: 600 } });
const cdp = await page.context().newCDPSession(page);
const browserErrors = [];
page.on('pageerror', (error) => browserErrors.push(`pageerror: ${error.message}`));
page.on('console', (message) => {
  if (message.type() === 'error') browserErrors.push(message.text());
});

await page.goto(targetUrl.toString(), { waitUntil: 'domcontentloaded', timeout: 120_000 });
await page.waitForFunction(() => window.xlqy_ready === true, null, { timeout: 120_000 });
await page.waitForFunction(() => {
  try {
    const render = JSON.parse(window.xlqy_render());
    return render.renderer === 'bevy-native'
      && render.actor_count > 0
      && render.map?.cells_drawn > 0
      && render.player?.sprite_drawn === true;
  } catch {
    return false;
  }
}, null, { timeout: 120_000 });

await page.evaluate(() => {
  const windows = ['Character', 'Inventory', 'Skill', 'LifeSkill', 'Task', 'TaskQuery', 'Nearby', 'Team', 'Friend', 'Trade', 'UserData', 'Assistant', 'System'];
  windows.forEach((name) => window.xlqy_ui?.(`close:${name}`));
  window.xlqy_ui?.('open:Character');
});
await page.waitForFunction(() => {
  try {
    const render = JSON.parse(window.xlqy_render());
    const report = render.ui_source_geometry_diffs?.character;
    const root = render.ui_trace?.nodes?.find((node) => node.id === 'window.Character');
    return report?.checked_nodes > 0 && root?.rect?.width > 0 && root?.rect?.height > 0;
  } catch {
    return false;
  }
}, null, { timeout: 30_000 });
await page.waitForFunction(() => {
  try {
    const nodes = JSON.parse(window.xlqy_render()).ui_trace?.nodes ?? [];
    const images = nodes.filter((node) =>
      (node.id === 'window.Character' || node.id.startsWith('character.'))
      && node.components?.image_present);
    return images.length > 0
      && images.every((node) => node.components.image_asset_state !== 'Loading');
  } catch {
    return false;
  }
}, null, { timeout: 30_000 });

const render = await page.evaluate(() => JSON.parse(window.xlqy_render()));
const screenshot = await cdp.send('Page.captureScreenshot', {
  format: 'png',
  fromSurface: true,
  captureBeyondViewport: false,
});
await writeFile(resolve(outputDir, 'character.png'), screenshot.data, 'base64');
await browser.close();

const report = render.ui_source_geometry_diffs.character;
const characterNodes = render.ui_trace.nodes.filter((node) =>
  node.id === 'window.Character'
    || node.id.startsWith('window.Character.')
    || node.id.startsWith('character.'));
const byChannel = Object.fromEntries(
  Object.entries(Object.groupBy(report.diffs, (diff) => diff.channel))
    .map(([channel, diffs]) => [channel, diffs.length]),
);
const textOverflow = characterNodes.filter((node) => {
  const size = node.components?.text_layout_size;
  return node.components?.text_present && node.rect && size
    && (size[0] > node.rect.width || size[1] > node.rect.height);
}).map((node) => ({
  nodeId: node.id,
  text: node.components.text_value,
  box: [node.rect.width, node.rect.height],
  glyphLayout: node.components.text_layout_size,
}));
const payload = {
  schemaVersion: 1,
  tool: 'xlqy-source-geometry-diff',
  mode,
  generatedAt: new Date().toISOString(),
  targetUrl: targetUrl.toString(),
  browserErrors: [...new Set(browserErrors)],
  summary: {
    passed: report.passed,
    checkedNodes: report.checked_nodes,
    actualNodesInScope: characterNodes.length,
    diffCount: report.diffs.length,
    diffsByChannel: byChannel,
    textOverflowCount: textOverflow.length,
  },
  diffs: report.diffs,
  textOverflow,
  actualTree: { logicalSize: render.ui_trace.logical_size, nodes: characterNodes },
};
await writeFile(resolve(outputDir, 'report.json'), `${JSON.stringify(payload, null, 2)}\n`);

const rows = report.diffs.map((diff) => `<tr>
  <td>${escapeHtml(diff.node_id)}</td><td>${escapeHtml(diff.channel)}</td>
  <td><code>${escapeHtml(diff.expected)}</code></td><td><code>${escapeHtml(diff.actual)}</code></td>
  <td>${escapeHtml(diff.provenance)}</td>
</tr>`).join('\n');
const channelCards = Object.entries(byChannel)
  .map(([channel, count]) => `<span>${escapeHtml(channel)} <b>${count}</b></span>`).join('');
const errorItems = payload.browserErrors.map((error) => `<li>${escapeHtml(error)}</li>`).join('');
const overflowRows = textOverflow.map((item) => `<tr>
  <td>${escapeHtml(item.nodeId)}</td><td>${escapeHtml(item.text)}</td>
  <td><code>${escapeHtml(JSON.stringify(item.box))}</code></td>
  <td><code>${escapeHtml(JSON.stringify(item.glyphLayout))}</code></td>
</tr>`).join('\n');
await writeFile(resolve(outputDir, 'index.html'), `<!doctype html><html lang="zh-CN"><head>
<meta charset="utf-8"><base href="./"><meta name="viewport" content="width=device-width,initial-scale=1">
<title>角色属性面板几何红单</title><style>
:root{color-scheme:dark}body{margin:24px;background:#0d1117;color:#e6edf3;font:14px/1.5 system-ui,sans-serif}h1,h2{margin:0 0 12px}.note{max-width:1000px;color:#9da7b3}.summary{display:flex;gap:10px;flex-wrap:wrap;margin:16px 0 24px}.summary span{padding:8px 11px;border:1px solid #30363d;border-radius:7px;background:#161b22}.fail{color:#ff7b72}img{display:block;width:min(800px,100%);border:1px solid #30363d;background:#000;margin:12px 0 28px}table{width:100%;border-collapse:collapse}th,td{padding:7px;border:1px solid #30363d;text-align:left;vertical-align:top}th{position:sticky;top:0;background:#161b22}code{white-space:pre-wrap;color:#a5d6ff}
</style></head><body><h1>角色属性面板几何红单</h1>
<p class="note">expected 来自原版 C++ 固定 800×600 坐标、原版素材 canvas 与鼠标命中区域；actual 来自 Bevy 完成布局后的 ECS 节点。这里不使用 golden image 或像素截图判定。</p>
<div class="summary"><span class="${report.passed ? '' : 'fail'}">${report.passed ? 'PASS' : 'AUDIT RED'}</span><span>检查节点 <b>${report.checked_nodes}</b></span><span>差异 <b>${report.diffs.length}</b></span>${channelCards}<span>文字溢出 <b>${textOverflow.length}</b></span><span>浏览器错误 <b>${payload.browserErrors.length}</b></span></div>
<h2>当前画面（仅供人审阅）</h2><img src="character.png" alt="当前角色属性面板">
${errorItems ? `<h2>浏览器错误</h2><ul>${errorItems}</ul>` : ''}
<h2>真实字形溢出</h2><table><thead><tr><th>节点</th><th>文本</th><th>节点框（百分之一像素）</th><th>字形布局（百分之一像素）</th></tr></thead><tbody>${overflowRows}</tbody></table>
<h2>字段级红单</h2><table><thead><tr><th>节点</th><th>几何通道</th><th>原版预期</th><th>Bevy 实际</th><th>依据</th></tr></thead><tbody>${rows}</tbody></table>
</body></html>`);

console.log(JSON.stringify({ outputDir, ...payload.summary, browserErrors: payload.browserErrors }, null, 2));
if (payload.browserErrors.length > 0 || (mode === 'gate' && !report.passed)) process.exitCode = 1;
