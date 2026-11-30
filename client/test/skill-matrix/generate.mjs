import { mkdir, readFile, writeFile } from 'node:fs/promises';
import { resolve } from 'node:path';

import { classifySkill, requiredContracts, summarize } from './classifier.mjs';

const manifestPath = resolve('../../assets/skills/manifest.json');
const outputDir = resolve('artifacts/semantic-test-phase-4');
const manifest = JSON.parse(await readFile(manifestPath, 'utf8'));
const rows = manifest.skills.map(classifySkill).sort((left, right) => left.id.localeCompare(right.id, 'zh-CN'));
const summary = summarize(rows);
const escapeHtml = (value) => String(value)
  .replaceAll('&', '&amp;').replaceAll('<', '&lt;')
  .replaceAll('>', '&gt;').replaceAll('"', '&quot;');
const countCards = Object.entries(summary.behavior).map(([name, count]) =>
  `<article><strong>${count}</strong><span>${escapeHtml(name)}</span></article>`).join('');
const tableRows = rows.map((row) => `<tr data-behavior="${row.behavior}" data-coverage="${row.stageCoverage}">
  <td><code>${escapeHtml(row.id)}</code><br>${escapeHtml(row.name)}</td>
  <td>${escapeHtml(row.profession)} / ${escapeHtml(row.school)}</td>
  <td>${escapeHtml(row.funcName)}<br><small>${escapeHtml(row.behavior)}</small></td>
  <td>${row.castable ? '主动' : '非主动'}<br><small>${escapeHtml(row.target)} / ${escapeHtml(row.geometry)}</small></td>
  <td>${row.stages.map((stage) => `<span class="tag">${stage}</span>`).join(' ') || '—'}<br><small class="${row.stageCoverage}">${escapeHtml(row.stageCoverage)}</small></td>
  <td><code>${escapeHtml(row.testTemplate)}</code><br><small>${requiredContracts(row).length} contracts</small></td>
  <td class="${row.phase3Coverage === 'not-tested' ? 'none' : 'partial'}">${escapeHtml(row.phase3Coverage)}</td>
</tr>`).join('\n');
const activeNoVisual = rows.filter((row) => row.stageCoverage === 'absent');
const unresolvedIcons = rows.filter((row) => row.iconStatus !== 'resolved');
const tsv = [
  ['id', 'name', 'profession', 'school', 'func_name', 'behavior', 'castable', 'target', 'geometry', 'move_type', 'stages', 'stage_coverage', 'visual_route', 'test_template', 'phase3_coverage', 'required_contracts'].join('\t'),
  ...rows.map((row) => [
    row.id, row.name, row.profession, row.school, row.funcName, row.behavior,
    row.castable, row.target, row.geometry, row.moveType, row.stages.join(','),
    row.stageCoverage, row.visualRoute, row.testTemplate, row.phase3Coverage,
    requiredContracts(row).join(','),
  ].join('\t')),
].join('\n');

await mkdir(outputDir, { recursive: true });
await writeFile(resolve(outputDir, 'skill-test-matrix.tsv'), `${tsv}\n`);
await writeFile(resolve(outputDir, 'summary.json'), `${JSON.stringify({
  generatedAt: new Date().toISOString(), summary, activeNoVisual, unresolvedIcons,
}, null, 2)}\n`);
await writeFile(resolve(outputDir, 'index.html'), `<!doctype html><html lang="zh-CN"><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<title>XLQY Semantic DSL Phase 4 · 全技能分类矩阵</title><style>
:root{color-scheme:dark}body{margin:24px;background:#0d1117;color:#e6edf3;font:14px/1.45 system-ui,sans-serif}.gate,.finding{padding:13px;border:1px solid #30363d;border-radius:9px;background:#161b22}.warn{border-color:#d29922;background:#2b230b}.counts{display:grid;grid-template-columns:repeat(7,minmax(100px,1fr));gap:8px;margin:16px 0}.counts article{padding:10px;border:1px solid #30363d;border-radius:8px;background:#161b22}.counts strong{display:block;font-size:22px}.counts span,small{color:#9da7b3}.controls{position:sticky;top:0;padding:10px;background:#0d1117;z-index:2}select,input{padding:7px;margin-right:8px;background:#161b22;color:#eee;border:1px solid #484f58}.table{max-height:720px;overflow:auto;border:1px solid #30363d}table{width:100%;border-collapse:collapse}th,td{padding:7px;border-bottom:1px solid #30363d;text-align:left;vertical-align:top}th{position:sticky;top:0;background:#21262d}.tag{display:inline-block;padding:1px 5px;border-radius:9px;background:#26364a}.complete{color:#3fb950}.partial{color:#d29922}.none,.absent{color:#f85149}.not-applicable{color:#8b949e}code{color:#79c0ff}@media(max-width:900px){.counts{grid-template-columns:repeat(2,1fr)}}
</style><h1>Semantic DSL Phase 4 · 全技能分类矩阵</h1>
<p class="gate"><strong>Phase gate：</strong>本阶段只完成 166 个玩家技能的分类、测试路由和缺口审计；没有把一个攻击技能模板盲目套给 Buff、召唤或生活技能，也尚未开始 Phase 5 批量执行。</p>
<div class="counts">${countCards}</div>
<section class="finding warn"><h2>最重要的发现</h2><ul>
<li>166 个玩家技能：136 主动、18 被动、12 生活技能；13 种服务端行为，全部已分类。</li>
<li>当前客户端只播放 explode。主动技能的已声明 VFX 阶段覆盖：51 complete、20 partial、62 none、3 absent。</li>
<li>Phase 3 只覆盖乾坤符的 explode 纵切；乾坤符还有 fly 阶段，因此也不是完整技能覆盖。</li>
<li>每个技能已经路由到行为专用模板与目标几何模板；不能用截图 golden 作为判定。</li>
<li>服务端 catalogue 的 166 技能/13 函数路由不变量测试通过；这只证明路由完整，不代表每个技能的实际效果 E2E 已覆盖。</li>
</ul></section>
<section class="finding"><h2>异常清单</h2><p>主动但源视觉为空：${activeNoVisual.map((row) => `<code>${escapeHtml(row.id)}</code>`).join('、') || '无'}</p><p>图标未 resolved：${unresolvedIcons.map((row) => `<code>${escapeHtml(row.id)}</code>`).join('、') || '无'}</p></section>
<div class="controls"><input id="q" placeholder="技能 ID / 名称"><select id="behavior"><option value="">全部行为</option>${Object.keys(summary.behavior).map((value) => `<option>${value}</option>`).join('')}</select><select id="coverage"><option value="">全部阶段覆盖</option>${Object.keys(summary.stageCoverage).map((value) => `<option>${value}</option>`).join('')}</select><span id="shown"></span></div>
<div class="table"><table><thead><tr><th>技能</th><th>职业 / 系</th><th>行为</th><th>目标 / 几何</th><th>已声明 VFX / 当前覆盖</th><th>Phase 5 模板</th><th>当前语义 E2E</th></tr></thead><tbody>${tableRows}</tbody></table></div>
<p>下载：<a href="skill-test-matrix.tsv">完整 TSV 矩阵</a> · <a href="summary.json">结构化汇总</a></p>
<script>const rows=[...document.querySelectorAll('tbody tr')],q=document.querySelector('#q'),b=document.querySelector('#behavior'),c=document.querySelector('#coverage'),shown=document.querySelector('#shown');function filter(){let n=0;for(const row of rows){const ok=(!q.value||row.textContent.toLowerCase().includes(q.value.toLowerCase()))&&(!b.value||row.dataset.behavior===b.value)&&(!c.value||row.dataset.coverage===c.value);row.hidden=!ok;if(ok)n++}shown.textContent=n+' / '+rows.length}q.oninput=b.onchange=c.onchange=filter;filter()</script>
</html>`);
console.log(`skill matrix report: ${resolve(outputDir, 'index.html')}`);
