import { mkdir, writeFile } from 'node:fs/promises';
import { resolve } from 'node:path';
import { chromium } from 'playwright';

const configuredUrl = process.env.XLQY_REVIEW_URL;
if (!configuredUrl) throw new Error('XLQY_REVIEW_URL is required');
const targetUrl = new URL(configuredUrl);
const fixtureStamp = Date.now();
targetUrl.searchParams.set('account', `inventory-structure-diff-${fixtureStamp}`);
targetUrl.searchParams.set('password', 'dev');
targetUrl.searchParams.set('char', `构${String(fixtureStamp).slice(-7)}`);
const baseUrl = targetUrl.toString();
const outputDir = resolve(process.env.XLQY_REVIEW_OUTPUT ?? 'artifacts/inventory-structure-diff/latest');
const mode = process.env.XLQY_DIFF_MODE ?? 'audit';
if (!['audit', 'gate'].includes(mode)) throw new Error(`invalid XLQY_DIFF_MODE: ${mode}`);
const escapeHtml = (value) => String(value)
  .replaceAll('&', '&amp;').replaceAll('<', '&lt;')
  .replaceAll('>', '&gt;').replaceAll('"', '&quot;');

await mkdir(outputDir, { recursive: true });
const browser = await chromium.launch({
  headless: true,
  args: ['--no-sandbox', '--enable-unsafe-swiftshader', '--use-angle=swiftshader', '--ignore-gpu-blocklist'],
});
const page = await browser.newPage({ viewport: { width: 800, height: 600 } });
const browserErrors = [];
page.on('pageerror', (error) => browserErrors.push(`pageerror: ${error.message}`));
page.on('console', (message) => {
  if (message.type() === 'error') browserErrors.push(message.text());
});

await page.goto(baseUrl, { waitUntil: 'domcontentloaded', timeout: 120_000 });
await page.waitForFunction(() => window.xlqy_ready === true, null, { timeout: 120_000 });
await page.waitForFunction(() => {
  try {
    const render = JSON.parse(window.xlqy_render());
    return render.renderer === 'bevy-native' && render.actor_count > 0 && render.map?.name;
  } catch {
    return false;
  }
}, null, { timeout: 120_000 });
await page.evaluate(() => {
  const windows = ['Character', 'Inventory', 'Skill', 'LifeSkill', 'Task', 'TaskQuery', 'Nearby', 'Team', 'Friend', 'Trade', 'UserData', 'Assistant', 'System'];
  windows.forEach((name) => window.xlqy_ui?.(`close:${name}`));
  window.xlqy_ui?.('open:Inventory');
});
await page.waitForFunction(() => {
  try {
    const render = JSON.parse(window.xlqy_render());
    const windowNode = render.ui_trace?.nodes?.find((node) => node.id === 'window.Inventory');
    return render.ui_contract_diffs?.inventory?.expected_nodes > 0
      && windowNode?.rect?.width > 0 && windowNode?.rect?.height > 0;
  } catch {
    return false;
  }
}, null, { timeout: 30_000 });

// The visual-composition contract needs one occupied equipment slot. This is
// the same typed click pipeline as the product UI, using the fresh debug
// character's canonical 雪刃虎 at bag slot 11 and pet slot 9. A repeat run is
// idempotent because an already-equipped fixture skips the move.
const initialContract = await page.evaluate(() =>
  JSON.parse(window.xlqy_render()).ui_contract_diffs.inventory);
if (initialContract.expected_nodes === 68) {
  await page.evaluate(() => window.xlqy_ui?.('slotclick:Bag:11'));
  await page.waitForFunction(() => {
    try {
      return JSON.parse(window.xlqy_ui_state()).carried?.source === 'Bag:11';
    } catch {
      return false;
    }
  }, null, { timeout: 10_000 });
  await page.evaluate(() => window.xlqy_ui?.('slotclick:Equip:9'));
  await page.waitForFunction(() => {
    try {
      const report = JSON.parse(window.xlqy_render()).ui_contract_diffs?.inventory;
      return report?.expected_nodes > 68;
    } catch {
      return false;
    }
  }, null, { timeout: 10_000 });
}

await page.waitForFunction(() => {
  try {
    const nodes = JSON.parse(window.xlqy_render()).ui_trace?.nodes ?? [];
    const scopedImages = nodes.filter((node) =>
      (node.id.startsWith('window.Inventory') || node.id.startsWith('inventory.'))
      && node.components?.image_present);
    return scopedImages.length > 0
      && scopedImages.every((node) => node.components.image_asset_state !== 'Loading');
  } catch {
    return false;
  }
}, null, { timeout: 30_000 });

const scenarioChecks = [];
for (const [pageIndex, expectedLabel] of [[1, '第 2 / 5 页'], [4, '第 5 / 5 页']]) {
  await page.evaluate((pageIndex) => window.xlqy_ui?.(`bagpage:${pageIndex}`), pageIndex);
  try {
    await page.waitForFunction((expectedLabel) => {
      try {
        const render = JSON.parse(window.xlqy_render());
        const label = render.ui_trace?.nodes?.find((node) => node.id === 'inventory.page-label');
        return render.ui_contract_diffs?.inventory?.passed === true
          && label?.paint?.[0]?.value === expectedLabel;
      } catch {
        return false;
      }
    }, expectedLabel, { timeout: 10_000 });
  } catch (error) {
    const diagnostic = await page.evaluate(() => {
      const render = JSON.parse(window.xlqy_render());
      return {
        report: render.ui_contract_diffs?.inventory,
        label: render.ui_trace?.nodes?.find((node) => node.id === 'inventory.page-label'),
      };
    });
    throw new Error(`bag page ${pageIndex + 1} failed: ${JSON.stringify(diagnostic)}`, { cause: error });
  }
  scenarioChecks.push({ scenario: `bag-page-${pageIndex + 1}`, passed: true });
}
await page.evaluate(() => window.xlqy_ui?.('sortbag'));
await page.waitForTimeout(500);
await page.waitForFunction(() => {
  try {
    return JSON.parse(window.xlqy_render()).ui_contract_diffs?.inventory?.passed === true;
  } catch {
    return false;
  }
}, null, { timeout: 10_000 });
scenarioChecks.push({ scenario: 'sort-bag', passed: true });
await page.evaluate(() => window.xlqy_ui?.('bagpage:0'));
await page.waitForFunction(() => {
  try {
    const render = JSON.parse(window.xlqy_render());
    const label = render.ui_trace?.nodes?.find((node) => node.id === 'inventory.page-label');
    return render.ui_contract_diffs?.inventory?.passed === true
      && label?.paint?.[0]?.value === '第 1 / 5 页';
  } catch {
    return false;
  }
}, null, { timeout: 10_000 });
scenarioChecks.push({ scenario: 'return-page-1', passed: true });

const render = await page.evaluate(() => JSON.parse(window.xlqy_render()));
await browser.close();
const report = render.ui_contract_diffs.inventory;
const declarationCoverage = render.ui_declaration_coverage?.inventory;
if (!declarationCoverage) throw new Error('inventory declaration coverage report is missing');
const inventoryNodes = render.ui_trace.nodes.filter((node) =>
  node.id.startsWith('window.Inventory') || node.id.startsWith('inventory.'));
const windowNode = inventoryNodes.find((node) => node.id === 'window.Inventory');
if (!windowNode?.rect) throw new Error('resolved inventory window rect is missing');
if (windowNode.rect.width <= 0 || windowNode.rect.width > 80000) {
  throw new Error(`inventory logical normalization is invalid: ${JSON.stringify(windowNode.rect)}`);
}

const payload = {
  schemaVersion: 1,
  tool: 'xlqy-typed-ui-diff',
  mode,
  generatedAt: new Date().toISOString(),
  baseUrl,
  browserErrors: [...new Set(browserErrors)],
  scenarioChecks,
  summary: {
    passed: report.passed,
    expectedNodes: report.expected_nodes,
    actualNodesInScope: report.actual_nodes_in_scope,
    diffCount: report.diffs.length,
    diffsByKind: Object.fromEntries(Object.entries(Object.groupBy(report.diffs, (diff) => diff.kind))
      .map(([kind, values]) => [kind, values.length])),
    declarationCoverage,
    coverage: render.ui_trace.coverage,
  },
  diffs: report.diffs,
  actualTree: { logicalSize: render.ui_trace.logical_size, nodes: inventoryNodes },
};
await writeFile(resolve(outputDir, 'report.json'), `${JSON.stringify(payload, null, 2)}\n`);

const rows = report.diffs.map((diff) => `<tr>
  <td>${escapeHtml(diff.node_id)}</td><td>${escapeHtml(diff.path)}</td>
  <td>${escapeHtml(diff.expected)}</td><td>${escapeHtml(diff.actual)}</td>
  <td>${escapeHtml(diff.kind)}</td><td>${escapeHtml(diff.provenance ?? 'Bevy only')}</td>
</tr>`).join('\n');
const declarationRows = declarationCoverage.diffs.map((diff) => `<tr>
  <td>${escapeHtml(diff.declaration_id)}</td><td>${escapeHtml(diff.expected)}</td>
  <td>${escapeHtml(diff.actual)}</td><td>${escapeHtml(diff.kind)}</td>
</tr>`).join('\n');
const coverageRows = render.ui_trace.coverage.gaps.map((gap) => `<tr>
  <td>${escapeHtml(gap.nearest_semantic_ancestor ?? '(root)')}</td>
  <td>${gap.layout_nodes}</td><td>${gap.paint_nodes}</td><td>${gap.interaction_nodes}</td>
</tr>`).join('\n');
const ownershipRows = render.ui_trace.coverage.ownership_issues.map((issue) => `<tr>
  <td>${escapeHtml(issue.owner_id)}</td><td>${escapeHtml(issue.nearest_semantic_ancestor ?? '(root)')}</td>
  <td>${escapeHtml(issue.role)}</td><td>${escapeHtml(issue.reason)}</td><td>${issue.count}</td>
</tr>`).join('\n');
const treeRows = inventoryNodes.map((node) => `<tr>
  <td>${escapeHtml(node.id)}</td><td>${escapeHtml(node.parent_id ?? '')}</td>
  <td>${escapeHtml(node.kind)}</td><td>${escapeHtml(JSON.stringify(node.rect))}</td>
  <td>${escapeHtml(node.declared_z ?? '')}</td><td>${escapeHtml(node.computed_order ?? '')}</td>
  <td><code>${escapeHtml(JSON.stringify(node.paint))}</code></td>
  <td><code>${escapeHtml(JSON.stringify(node.components))}</code></td>
</tr>`).join('\n');
await writeFile(resolve(outputDir, 'index.html'), `<!doctype html><html lang="zh-CN"><head>
<meta charset="utf-8"><base href="./"><meta name="viewport" content="width=device-width,initial-scale=1">
<title>背包 UI 结构化渲染差异</title><style>
:root{color-scheme:dark}body{margin:24px;background:#0d1117;color:#e6edf3;font:14px/1.5 system-ui,sans-serif}h1,h2{margin:0 0 12px}.summary{display:flex;gap:16px;flex-wrap:wrap;margin:16px 0 28px}.summary span{padding:9px 12px;border:1px solid #30363d;border-radius:7px;background:#161b22}.fail{color:#ff7b72}table{width:100%;border-collapse:collapse;margin-bottom:28px}th,td{padding:7px;border:1px solid #30363d;text-align:left;vertical-align:top}th{position:sticky;top:0;background:#161b22}code{white-space:pre-wrap;color:#a5d6ff}.note{max-width:1000px;color:#9da7b3}
</style></head><body><h1>背包 UI 结构化渲染差异</h1>
<p class="note">本报告没有截图、golden image 或像素比较。expected 来自原版客户端布局、原版素材 manifest 以及已批准的分页工具栏；actual 来自 Bevy 布局完成后的 ECS 节点。</p>
<div class="summary"><span class="${report.passed ? '' : 'fail'}">${report.passed ? 'PASS' : mode === 'audit' ? 'AUDIT FAIL（已捕获差异）' : 'GATE FAIL'}</span><span>mode ${mode}</span><span>expected ${report.expected_nodes}</span><span>actual ${report.actual_nodes_in_scope}</span><span>diffs ${report.diffs.length}</span><span>scenarios ${scenarioChecks.filter((check) => check.passed).length}/${scenarioChecks.length}</span><span>declarations ${declarationCoverage.passed ? 'PASS' : 'FAIL'} ${declarationCoverage.decision_count}/${declarationCoverage.declaration_count}</span><span>semantic ${render.ui_trace.coverage.semantic_nodes}/${render.ui_trace.coverage.total_ui_nodes}</span><span>owned ${render.ui_trace.coverage.owned_nodes}</span><span>unobserved paint ${render.ui_trace.coverage.unobserved_paint_nodes}</span><span>ownership issues ${render.ui_trace.coverage.ownership_issues.length}</span><span>browser errors ${payload.browserErrors.length}</span></div>
<h2>字段级差异</h2><table><thead><tr><th>节点</th><th>字段</th><th>预期</th><th>实际</th><th>类型</th><th>依据</th></tr></thead><tbody>${rows}</tbody></table>
<h2>声明覆盖账本差异</h2><table><thead><tr><th>声明</th><th>预期</th><th>实际</th><th>类型</th></tr></thead><tbody>${declarationRows}</tbody></table>
<h2>未解释节点</h2><table><thead><tr><th>最近语义祖先</th><th>布局</th><th>绘制</th><th>交互</th></tr></thead><tbody>${coverageRows}</tbody></table>
<h2>非法归属</h2><table><thead><tr><th>Owner</th><th>最近语义祖先</th><th>角色</th><th>原因</th><th>数量</th></tr></thead><tbody>${ownershipRows}</tbody></table>
<h2>Bevy 实际渲染树</h2><table><thead><tr><th>节点</th><th>父节点</th><th>类型</th><th>逻辑矩形（百分之一像素）</th><th>声明层级</th><th>实际顺序</th><th>绘制语义</th><th>真实组件</th></tr></thead><tbody>${treeRows}</tbody></table>
</body></html>`);
console.log(JSON.stringify({ outputDir, ...payload.summary, browserErrors: payload.browserErrors }, null, 2));
if (payload.browserErrors.length > 0 || !declarationCoverage.passed || (mode === 'gate' && !report.passed)) {
  process.exitCode = 1;
}
