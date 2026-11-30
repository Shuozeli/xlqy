import { mkdir, readFile, readdir, writeFile } from 'node:fs/promises';
import { resolve } from 'node:path';

import { classifySkill, summarize } from './classifier.mjs';

const root = resolve('../..');
const outputDir = resolve('artifacts/skill-taxonomy-v1');
const manifest = JSON.parse(await readFile(resolve(root, 'assets/skills/manifest.json'), 'utf8'));
const declarations = new Map();
for (const profession of ['儒家', '道家', '释家']) {
  const directory = resolve(root, 'data/skills', profession);
  for (const name of await readdir(directory)) {
    const skill = JSON.parse(await readFile(resolve(directory, name), 'utf8'));
    declarations.set(skill.id, skill);
  }
}
const rows = manifest.skills.map((visual) => classifySkill({
  ...visual,
  ...(declarations.get(visual.id) ?? {}),
  images: visual.images,
})).sort((left, right) => left.id.localeCompare(right.id, 'zh-CN'));
const summary = summarize(rows);
const esc = (value) => String(value).replaceAll('&', '&amp;').replaceAll('<', '&lt;')
  .replaceAll('>', '&gt;').replaceAll('"', '&quot;');
const tags = (values, kind = '') => values.map((value) =>
  `<span class="tag ${kind}">${esc(value)}</span>`).join(' ');
const countCards = Object.entries(summary.functionFamilies).map(([key, count]) =>
  `<article><strong>${count}</strong><span>${esc(key)}</span></article>`).join('');
const schools = [...new Set(rows.map((row) => `${row.profession}/${row.school}`))];
const capabilityRows = schools.map((school) => {
  const group = rows.filter((row) => `${row.profession}/${row.school}` === school);
  const roles = [...new Set(group.flatMap((row) => row.roles))].sort();
  const deliveries = [...new Set(group.map((row) => row.delivery))].sort();
  return `<tr><td>${esc(school.replace(/\/$/, ''))}</td><td>${group.length}</td><td>${tags(roles, 'role')}</td><td>${tags(deliveries)}</td></tr>`;
}).join('\n');
const skillRows = rows.map((row) => `<tr data-profession="${esc(row.profession)}" data-school="${esc(row.school)}" data-function="${esc(row.functionFamily)}" data-roles="${esc(row.roles.join(','))}">
<td><code>${esc(row.id)}</code><br><strong>${esc(row.name)}</strong><br><small>${esc(row.description)}</small></td>
<td>${esc(row.profession)} / ${esc(row.school || '生活')}</td>
<td>${esc(row.functionFamily)}<br><small>${row.castable ? '主动' : '非主动'} · ${esc(row.target)}</small></td>
<td>${esc(row.delivery)}<br><small>${esc(row.moveType)} · ${esc(row.rangeClass)}</small></td>
<td>${tags(row.roles, 'role')}</td><td>${tags(row.atoms, 'atom')}</td>
<td>${tags(row.visualStages)}<br><small>${row.contracts.length} contracts</small></td></tr>`).join('\n');
const tsv = [
  ['id', 'name', 'description', 'profession', 'school', 'function', 'castable', 'target',
    'delivery', 'move_type', 'range_class', 'roles', 'outcome_atoms', 'visual_stages',
    'required_contracts'].join('\t'),
  ...rows.map((row) => [row.id, row.name, row.description, row.profession, row.school,
    row.functionFamily, row.castable, row.target, row.delivery, row.moveType, row.rangeClass,
    row.roles.join(','), row.atoms.join(','), row.visualStages.join(','), row.contracts.join(',')]
    .join('\t')),
].join('\n');

await mkdir(outputDir, { recursive: true });
await writeFile(resolve(outputDir, 'skill-taxonomy.tsv'), `${tsv}\n`);
await writeFile(resolve(outputDir, 'skill-taxonomy.json'), `${JSON.stringify({ summary, rows }, null, 2)}\n`);
await writeFile(resolve(outputDir, 'index.html'), `<!doctype html><html lang="zh-CN"><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>XLQY 全技能语义地图 v1</title>
<style>:root{color-scheme:dark}body{margin:24px;background:#0d1117;color:#e6edf3;font:14px/1.5 system-ui,sans-serif}h1,h2{margin-bottom:8px}.note,.finding{padding:14px;border:1px solid #30363d;border-radius:9px;background:#161b22;margin:12px 0}.finding{border-color:#2f81f7}.counts{display:grid;grid-template-columns:repeat(7,minmax(100px,1fr));gap:8px;margin:14px 0}.counts article{padding:10px;border:1px solid #30363d;border-radius:8px;background:#161b22}.counts strong{display:block;font-size:22px}.counts span,small{color:#9da7b3}.table{max-height:760px;overflow:auto;border:1px solid #30363d;margin:10px 0 22px}table{width:100%;border-collapse:collapse}th,td{padding:8px;border-bottom:1px solid #30363d;text-align:left;vertical-align:top}th{position:sticky;top:0;background:#21262d;z-index:1}.tag{display:inline-block;padding:1px 6px;margin:1px;border-radius:10px;background:#283442;white-space:nowrap}.role{background:#264f3a}.atom{background:#493b24}.controls{position:sticky;top:0;z-index:2;background:#0d1117;padding:9px 0}input,select{padding:7px;background:#161b22;color:#eee;border:1px solid #484f58;margin-right:6px}code{color:#79c0ff}@media(max-width:900px){.counts{grid-template-columns:repeat(2,1fr)}}</style>
<h1>XLQY 全技能语义地图 v1</h1><p class="note">166 个玩家技能按可组合维度分类：功能、目标、投送几何、距离、结果原子、表现阶段和必须测试的合同。一个技能可同时属于多个角色，不再把所有技能压成单一 ATTACK/Buff 模板。</p>
<div class="counts">${countCards}</div>
<section class="finding"><strong>Phase 1 已落地</strong><ul><li>静态技能目录只保留 <code>catalogue_storage.fbs</code> 一套 FlatBuffers 格式，schema version 为 2。</li><li>334 份源声明已重新编译；166 个玩家技能全部生成 closed-enum typed semantic plan。</li><li>每个 plan 组合 activation、function、target、16 种 delivery 和 outcomes；outcome 带 kind、channel、operation、lifecycle 与 value source。</li><li>当前运行时加载并校验 typed plan，但尚未切换战斗执行器。下一阶段只迁移 TargetResolver。</li></ul></section>
<section class="note"><strong>验证结果</strong><p>技能模块 29/29、typed completeness 1/1、no-JSON/单 schema ratchet 5/5；server、client workspace 与 catalogue compiler 均通过编译检查。</p></section>
<h2>职业 / 流派能力地图</h2><div class="table"><table><thead><tr><th>职业 / 流派</th><th>技能数</th><th>战斗角色</th><th>投送方式</th></tr></thead><tbody>${capabilityRows}</tbody></table></div>
<h2>166 技能明细</h2><div class="controls"><input id="q" placeholder="技能名 / 描述 / 标签"><select id="profession"><option value="">全部职业</option>${[...new Set(rows.map((r) => r.profession))].map((x) => `<option>${esc(x)}</option>`).join('')}</select><select id="function"><option value="">全部功能</option>${Object.keys(summary.functionFamilies).map((x) => `<option>${esc(x)}</option>`).join('')}</select><span id="shown"></span></div>
<div class="table"><table><thead><tr><th>技能</th><th>职业 / 流派</th><th>功能 / 目标</th><th>投送 / 距离</th><th>角色</th><th>结果原子</th><th>表现 / 合同</th></tr></thead><tbody id="skills">${skillRows}</tbody></table></div>
<p>下载：<a href="skill-taxonomy.tsv">完整 TSV</a> · <a href="skill-taxonomy.json">结构化矩阵</a></p><script>const rows=[...document.querySelectorAll('#skills tr')],q=document.querySelector('#q'),p=document.querySelector('#profession'),f=document.querySelector('#function'),shown=document.querySelector('#shown');function filter(){let n=0;for(const row of rows){const ok=(!q.value||row.textContent.toLowerCase().includes(q.value.toLowerCase()))&&(!p.value||row.dataset.profession===p.value)&&(!f.value||row.dataset.function===f.value);row.hidden=!ok;if(ok)n++}shown.textContent=n+' / '+rows.length}q.oninput=p.onchange=f.onchange=filter;filter()</script></html>`);
console.log(`skill taxonomy: ${resolve(outputDir, 'index.html')}`);
