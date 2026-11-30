import { readFile, readdir, writeFile } from 'node:fs/promises';
import { resolve } from 'node:path';

const outputDir = resolve(process.env.XLQY_SKILL_REPORT_ROOT
  ?? resolve(import.meta.dirname, 'artifacts/skill-behavior-all-166'));
const escapeHtml = (value) => String(value).replaceAll('&', '&amp;')
  .replaceAll('<', '&lt;').replaceAll('>', '&gt;').replaceAll('"', '&quot;');

const directories = (await readdir(outputDir, { withFileTypes: true }))
  .filter((entry) => entry.isDirectory() && /^\d{3}-/.test(entry.name))
  .map((entry) => entry.name)
  .sort((a, b) => Number.parseInt(a, 10) - Number.parseInt(b, 10));
const results = [];
for (const directory of directories) {
  const result = JSON.parse(await readFile(resolve(outputDir, directory, 'trace.json'), 'utf8'));
  results.push({ ...result, directory });
}

const sequence = results.map((result) => Number.parseInt(result.directory, 10));
const missing = Array.from({ length: 166 }, (_, index) => index + 1)
  .filter((index) => !sequence.includes(index));
const duplicates = sequence.filter((index, offset) => sequence.indexOf(index) !== offset);
if (missing.length || duplicates.length || results.length !== 166) {
  throw new Error(`expected exactly 166 unique traces; missing=${missing}; duplicates=${duplicates}`);
}

const summary = {
  generatedAt: new Date().toISOString(),
  sampleCount: results.length,
  totalFrames: results.reduce((total, result) => total + result.frameCount, 0),
  sampling: { stepMs: 20, screenshotStepMs: 20, width: 400, height: 300 },
  passed: results.every((result) => result.passed),
  results: results.map(({ frames: _frames, directory, ...result }) => ({ directory, ...result })),
};
await writeFile(resolve(outputDir, 'summary.json'), `${JSON.stringify(summary, null, 2)}\n`);

const cards = results.map((result, index) => `<article class="${result.passed ? 'pass' : 'fail'}" data-function="${escapeHtml(result.funcName)}" data-profession="${escapeHtml(result.profession)}">
  <h2>${index + 1}. ${escapeHtml(result.name)}</h2>
  <p><code>${escapeHtml(result.skillId)}</code> · ${escapeHtml(result.profession)}/${escapeHtml(result.school)} · ${escapeHtml(result.funcName)} · ${escapeHtml(result.moveType)}</p>
  <img src="${result.directory}/animation.frame-001.png" data-animation="${result.directory}/animation.gif" loading="lazy" alt="${escapeHtml(result.name)} 20ms animation">
  <button type="button" class="animation-toggle">播放动图</button>
  <p>读条 ${result.castDelayMs}ms · 采集 ${result.sampleMs}ms · typed presentation=${result.observedPresentation} · VFX=${result.observedVfx} [${escapeHtml(result.observedStages.join('+') || 'none')}] · missing=[${escapeHtml(result.missingVfxStages.join('+') || 'none')}] · status icon=${result.observedStatus} · 20ms frames=${result.frameCount}</p>
  ${result.errors.length ? `<pre>${escapeHtml(result.errors.join('\n'))}</pre>` : ''}
  <p><a href="${result.directory}/trace.json">typed frame trace</a></p>
</article>`).join('\n');
const functions = [...new Set(results.map((result) => result.funcName))];
const filters = `<nav class="filters"><button data-filter="all">全部 166</button>${['儒家', '道家', '释家', '生活'].map((profession) => `<button data-filter="profession:${profession}">${profession}</button>`).join('')}${functions.map((funcName) => `<button data-filter="function:${funcName}">${funcName}</button>`).join('')}</nav>`;
await writeFile(resolve(outputDir, 'index.html'), `<!doctype html><html lang="zh-CN"><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<title>XLQY 166 技能连续帧审核</title><style>
:root{color-scheme:dark}body{max-width:1500px;margin:24px auto;padding:0 20px 60px;background:#0d1117;color:#e6edf3;font:14px/1.5 system-ui,sans-serif}.gate,article{border:1px solid #30363d;border-radius:10px;background:#161b22;padding:14px}.filters{position:sticky;top:0;z-index:2;padding:8px;background:#0d1117;border-bottom:1px solid #30363d}.grid{display:grid;grid-template-columns:repeat(2,minmax(0,1fr));gap:14px}.pass{border-color:#238636}.fail{border-color:#da3633}img{display:block;width:100%;aspect-ratio:4/3;object-fit:contain;background:#000}button{margin:4px;padding:5px 9px;background:#21262d;color:#e6edf3;border:1px solid #484f58;border-radius:6px;cursor:pointer}code{color:#79c0ff}pre{white-space:pre-wrap;color:#ff7b72}@media(max-width:800px){.grid{grid-template-columns:1fr}}</style>
<h1>166 个玩家技能 · 20ms 连续动图</h1><p class="gate"><strong>${summary.passed ? 'PASS' : 'PARTIAL / FAIL'}</strong> · typed 状态与 400×300 Rust/WASM 画面均每 20ms 采样；每段从按下持续到真实读条和源特效完成。被动与生活技能不会伪造普通施法。</p>
<p>技能 ${results.length} 个，共 ${summary.totalFrames} 帧。<a href="summary.json">汇总状态</a></p>${filters}<main class="grid">${cards}</main>
<script>for(const filter of document.querySelectorAll('[data-filter]'))filter.onclick=()=>{const [kind,value]=filter.dataset.filter.split(':');for(const card of document.querySelectorAll('article'))card.hidden=kind!=='all'&&card.dataset[kind]!==value};for(const button of document.querySelectorAll('.animation-toggle'))button.onclick=()=>{const image=button.parentElement.querySelector('img'),playing=image.src.endsWith('/animation.gif');image.src=playing?image.src.replace('animation.gif','animation.frame-001.png'):image.dataset.animation;button.textContent=playing?'播放动图':'停止动图'};</script></html>`);

console.log(`merged ${results.length} skills; passed=${summary.passed}; frames=${summary.totalFrames}`);
if (!summary.passed) process.exitCode = 2;
