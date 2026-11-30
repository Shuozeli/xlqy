import { mkdir, readFile, writeFile } from 'node:fs/promises';
import { resolve } from 'node:path';

import {
  launchScenarioPage,
  readRender,
  renderedFrames,
  sendConsoleCommand,
} from './scenario-review/browser.mjs';
import { createClock } from './scenario-review/clock.mjs';

const escapeHtml = (value) => String(value)
  .replaceAll('&', '&amp;').replaceAll('<', '&lt;')
  .replaceAll('>', '&gt;').replaceAll('"', '&quot;');

function parseTsv(text) {
  const [header, ...lines] = text.trimEnd().split('\n');
  const columns = header.split('\t');
  return lines.map((line) => Object.fromEntries(
    line.split('\t').map((value, index) => [columns[index], value]),
  ));
}

const outputRoot = resolve(
  process.env.XLQY_BOSS_GALLERY_OUTPUT
    ?? 'artifacts/scenario-review/boss-candidate-gallery-latest',
);
const baseUrl = process.env.XLQY_REVIEW_URL ?? 'http://127.0.0.1:8894/';
const serverBase = (process.env.XLQY_SERVER_BASE ?? 'http://127.0.0.1:7003').replace(/\/$/, '');
const publicBase = (process.env.XLQY_BOSS_GALLERY_BASE ?? '').replace(/\/$/, '');
const includeReviewSuperset = process.env.XLQY_BOSS_GALLERY_INCLUDE_P2 === '1';
const candidateLimit = Number.parseInt(process.env.XLQY_BOSS_GALLERY_LIMIT ?? '', 10);
const candidateNames = new Set(
  (process.env.XLQY_BOSS_GALLERY_NAMES ?? '').split(',').filter(Boolean),
);
const candidatePath = resolve('../../data/monsters/boss_candidates.tsv');
const selectedCandidates = parseTsv(await readFile(candidatePath, 'utf8'))
  .filter((candidate) => includeReviewSuperset
    || candidate.priority !== 'P2-review-superset')
  .filter((candidate) => candidateNames.size === 0 || candidateNames.has(candidate.name));
const candidates = Number.isFinite(candidateLimit)
  ? selectedCandidates.slice(0, candidateLimit)
  : selectedCandidates;

await mkdir(outputRoot, { recursive: true });
const session = await launchScenarioPage(baseUrl, 'boss-candidate-gallery');
const { browser, page, cdp, errors } = session;
const clock = createClock(page, serverBase);
const results = [];

try {
  await clock.pause();
  for (let index = 0; index < candidates.length; index += 1) {
    const candidate = candidates[index];
    const number = String(index + 1).padStart(3, '0');
    const file = `candidate-${number}.png`;
    let failure = null;
    // The browser-to-WASM debug command is an asynchronous queue, while the
    // FlatBuffers snapshot is a separate WebSocket round trip. Re-send until
    // the requested stable template identity is visible instead of treating a
    // delayed frame as a missing actor or missing sprite.
    for (let attempt = 1; attempt <= 8; attempt += 1) {
      await sendConsoleCommand(page, `previewactor ${candidate.template_id}`);
      await renderedFrames(page);
      try {
        await page.waitForFunction((expectedName) => {
          const render = JSON.parse(window.xlqy_render());
          return (render.entities ?? []).some((entity) =>
            entity.id === 'entity/npc-spawn/debug-preview/actor'
              && entity.name === expectedName);
        }, candidate.name, { timeout: 750 });
        failure = null;
        break;
      } catch (error) {
        failure = `preview entity did not arrive after ${attempt} attempts: ${error}`;
      }
    }
    if (!failure) {
      try {
        await page.waitForFunction((expectedName) => {
          const render = JSON.parse(window.xlqy_render());
          return (render.entities ?? []).some((entity) =>
            entity.id === 'entity/npc-spawn/debug-preview/actor'
              && entity.name === expectedName && entity.rendered_as === 'sprite');
        }, candidate.name, { timeout: 10_000 });
      } catch {
        // Preserve dot fallback as an explicit failed render result.
      }
    }
    await renderedFrames(page);
    const render = await readRender(page);
    const actor = (render.entities ?? []).find((entity) =>
      entity.id === 'entity/npc-spawn/debug-preview/actor'
        && entity.name === candidate.name) ?? null;
    const screenshot = await cdp.send('Page.captureScreenshot', {
      format: 'png', fromSurface: true,
      captureBeyondViewport: false, optimizeForSpeed: true,
    });
    await writeFile(resolve(outputRoot, file), Buffer.from(screenshot.data, 'base64'));
    results.push({
      ...candidate,
      file,
      actor,
      rendered: actor?.rendered_as === 'sprite',
      failure,
    });
    console.log(
      `${actor?.rendered_as === 'sprite' ? '✓' : '✗'} ${number}/${candidates.length} ${candidate.name}`,
    );
  }
} finally {
  await clock.resume().catch(() => {});
  await browser.close();
}

const publicUrl = (file) => publicBase ? `${publicBase}/${file}` : file;
const cards = results.map((result) => `
  <article class="${result.rendered ? 'pass' : 'fail'}">
    <h2>${escapeHtml(result.name)}</h2>
    <p>${escapeHtml(result.priority)} · ${escapeHtml(result.entity_kind)} · ${escapeHtml(result.monster_grade)} · Lv.${escapeHtml(result.level)}</p>
    <a href="${escapeHtml(publicUrl(result.file))}"><img loading="lazy" src="${escapeHtml(publicUrl(result.file))}" alt="${escapeHtml(result.name)}"></a>
    <p>${result.rendered ? '✓ sprite' : '✗ dot / missing sprite mapping'} · ${escapeHtml(result.maps || '未静态放置')}</p>
    <details><summary>候选证据</summary><p>${escapeHtml(result.evidence_detail || result.evidence)}</p><code>${escapeHtml(result.template_id)}</code></details>
  </article>`).join('\n');
const passed = results.filter((result) => result.rendered).length;
const html = `<!doctype html><html lang="zh-CN"><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<title>XLQY BOSS 高优先级候选画廊</title><style>
body{margin:24px;background:#0d1117;color:#e6edf3;font:14px/1.5 system-ui,sans-serif}main{display:grid;grid-template-columns:repeat(3,minmax(0,1fr));gap:16px}article{padding:12px;background:#161b22;border:1px solid #30363d;border-radius:10px}article.pass{border-color:#238636}article.fail{border-color:#da3633}h2{margin:0;font-size:18px}p{color:#9da7b3}img{display:block;width:100%;border-radius:6px;background:#000}summary{cursor:pointer}code{font-size:11px;word-break:break-all}@media(max-width:1000px){main{grid-template-columns:repeat(2,minmax(0,1fr))}}@media(max-width:640px){main{grid-template-columns:1fr}}
</style><h1>XLQY BOSS 高优先级候选画廊</h1><p>P0 + P1 共 ${results.length} 个；${passed} 个完整 sprite，${results.length - passed} 个素材映射缺失。候选不等于已确认 BOSS。</p><main>${cards}</main></html>`;
await writeFile(resolve(outputRoot, 'index.html'), html);
await writeFile(resolve(outputRoot, 'report.json'), `${JSON.stringify({
  generatedAt: new Date().toISOString(),
  candidateCount: results.length,
  renderedCount: passed,
  missingSpriteCount: results.length - passed,
  browserErrors: [...new Set(errors)],
  results,
}, null, 2)}\n`);
if (results.some((result) => result.failure)) process.exitCode = 2;
