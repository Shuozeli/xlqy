import { execFile } from 'node:child_process';
import { mkdir, writeFile } from 'node:fs/promises';
import { dirname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { promisify } from 'node:util';

import {
  launchScenarioPage,
  readRender,
  renderedFrames,
  sendConsoleCommand,
} from './scenario-review/browser.mjs';
import { createClock } from './scenario-review/clock.mjs';

const execFileAsync = promisify(execFile);
const here = dirname(fileURLToPath(import.meta.url));
const clientRoot = resolve(here, '..');
const outputDir = resolve(process.env.XLQY_SEMANTIC_OUTPUT
  ?? resolve(here, 'artifacts/semantic-test-phase-3'));
const baseUrl = process.env.XLQY_REVIEW_URL ?? 'http://127.0.0.1:8894/';
const serverBase = (process.env.XLQY_SERVER_BASE ?? 'http://127.0.0.1:7003').replace(/\/$/, '');
const skillId = '道家/符术/001';
const stepMs = 10;
const finalActiveMs = 710;
const screenshotTimes = new Set([0, 120, 240, 360, 480, 600, 710]);

const escapeHtml = (value) => String(value)
  .replaceAll('&', '&amp;').replaceAll('<', '&lt;')
  .replaceAll('>', '&gt;').replaceAll('"', '&quot;');

await mkdir(outputDir, { recursive: true });
const session = await launchScenarioPage(baseUrl, 'semantic-cast-skill');
const { browser, page, cdp, errors } = session;
const clock = createClock(page, serverBase);
const frames = [];
const screenshots = [];

try {
  await clock.pause();
  await sendConsoleCommand(page, `cast ${skillId}`);
  await renderedFrames(page);
  await page.waitForFunction((id) => {
    const render = JSON.parse(window.xlqy_render());
    return render.effects?.some((effect) => effect.skill_id === id);
  }, skillId, { timeout: 10_000 });

  for (let logicalMs = 0; logicalMs <= finalActiveMs; logicalMs += stepMs) {
    if (logicalMs > 0) await clock.advance(stepMs);
    const render = await readRender(page);
    const effect = render.effects?.find((candidate) => candidate.skill_id === skillId);
    if (!effect) throw new Error(`effect missing while active at ${logicalMs}ms`);
    frames.push({
      logical_ms: logicalMs,
      render_frame: frames.length + 1,
      effect: {
        skill_id: effect.skill_id,
        phase_ms: effect.phase_ms,
        frame_ms: effect.frame_ms,
        frame_count: effect.frame_count,
        requested_frame: effect.requested_frame,
        displayed_frame: effect.displayed_frame,
        requested_asset_state: effect.requested_asset_state,
        fallback: effect.fallback,
      },
    });
    if (screenshotTimes.has(logicalMs)) {
      const file = `keyframe-${String(logicalMs).padStart(4, '0')}ms.png`;
      const image = await cdp.send('Page.captureScreenshot', {
        format: 'png', fromSurface: true,
        captureBeyondViewport: false, optimizeForSpeed: true,
      });
      await writeFile(resolve(outputDir, file), Buffer.from(image.data, 'base64'));
      screenshots.push({ logicalMs, file, effect: frames.at(-1).effect });
    }
  }
} finally {
  await clock.resume().catch((error) => errors.push(`resume: ${error}`));
  await browser.close();
}

const tracePath = resolve(outputDir, 'browser-trace.tsv');
const traceRows = frames.map(({ logical_ms: logicalMs, render_frame: renderFrame, effect }) => [
  logicalMs, renderFrame, effect.skill_id, effect.phase_ms, effect.frame_ms,
  effect.frame_count, effect.requested_frame, effect.displayed_frame ?? '-',
  effect.requested_asset_state, effect.fallback ?? '-',
].join('\t'));
await writeFile(tracePath, `# logical_ms\trender_frame\tskill_id\tphase_ms\tframe_ms\tframe_count\trequested_frame\tdisplayed_frame\tasset_state\tfallback\n${traceRows.join('\n')}\n`);
const evaluationRun = await execFileAsync('cargo', [
  'run', '--quiet', '-p', 'xlqy-testkit', '--example', 'evaluate_cast_skill', '--', tracePath,
], { cwd: clientRoot, maxBuffer: 4 * 1024 * 1024 });
const evaluation = Object.fromEntries(evaluationRun.stdout.trim().split('\n').map((line) => {
  const separator = line.indexOf('=');
  return [line.slice(0, separator), line.slice(separator + 1)];
}));
evaluation.frame_count = Number(evaluation.frame_count);
evaluation.contract_count = Number(evaluation.contract_count);
evaluation.passed = evaluation.passed === 'true';
evaluation.deliberate_pending_failure_detected = evaluation.deliberate_pending_failure_detected === 'true';
evaluation.first_deliberate_diff = {
  logical_ms: Number(evaluation.first_diff_logical_ms),
  layer: evaluation.first_diff_layer,
  path: evaluation.first_diff_path,
  expected: evaluation.first_diff_expected,
  actual: evaluation.first_diff_actual,
  kind: evaluation.first_diff_kind,
};
const observedStates = [...new Set(frames.map((frame) => frame.effect.requested_asset_state))];
const observedFrames = [...new Set(frames.map((frame) => frame.effect.requested_frame))];
const clockExact = frames.every((frame) => frame.effect.phase_ms === frame.logical_ms);
const passed = evaluation.passed
  && evaluation.deliberate_pending_failure_detected
  && clockExact
  && observedFrames.join(',') === '0,1,2,3,4,5'
  && errors.length === 0;

const cards = screenshots.map(({ logicalMs, file, effect }) => `<article>
  <h3>t=${logicalMs}ms · requested=${effect.requested_frame} · displayed=${effect.displayed_frame ?? 'none'}</h3>
  <p>asset=${escapeHtml(effect.requested_asset_state)} · fallback=${escapeHtml(effect.fallback ?? 'none')}</p>
  <img src="${file}" alt="cast skill at ${logicalMs}ms">
</article>`).join('\n');
const rows = frames.map((frame) => `<tr><td>${frame.logical_ms}</td><td>${frame.effect.phase_ms}</td><td>${frame.effect.requested_frame}</td><td>${frame.effect.displayed_frame ?? '—'}</td><td>${escapeHtml(frame.effect.requested_asset_state)}</td><td>${escapeHtml(frame.effect.fallback ?? '—')}</td></tr>`).join('\n');
const report = {
  generatedAt: new Date().toISOString(),
  scenario: 'combat/cast-skill-frame-selection',
  declaration: { skillId, stage: 'explode', frameCount: 6, frameMs: 120, durationMs: 720 },
  sampling: { stepMs, firstMs: 0, lastActiveMs: finalActiveMs, frameCount: frames.length },
  evaluation,
  clockExact,
  observedFrames,
  observedAssetStates: observedStates,
  errors: [...new Set(errors)],
  passed,
};
await writeFile(resolve(outputDir, 'evaluation.json'), `${JSON.stringify(report, null, 2)}\n`);
await writeFile(resolve(outputDir, 'index.html'), `<!doctype html><html lang="zh-CN"><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<title>XLQY Semantic DSL Phase 3</title><style>
:root{color-scheme:dark}body{max-width:1200px;margin:28px auto;padding:0 20px 60px;background:#0d1117;color:#e6edf3;font:14px/1.5 system-ui,sans-serif}.gate,section,article{border:1px solid #30363d;border-radius:10px;background:#161b22;padding:14px}.pass{color:#3fb950}.fail{color:#f85149}.grid{display:grid;grid-template-columns:repeat(2,minmax(0,1fr));gap:14px}img{width:100%;background:#000}table{width:100%;border-collapse:collapse;font-family:ui-monospace,monospace}th,td{padding:6px;border:1px solid #30363d;text-align:left}th{position:sticky;top:0;background:#21262d}.timeline{max-height:520px;overflow:auto}code{color:#79c0ff}@media(max-width:760px){.grid{grid-template-columns:1fr}}
</style><h1>Semantic DSL Phase 3 · 真实技能动画</h1>
<p class="gate"><strong class="${passed ? 'pass' : 'fail'}">${passed ? 'PASS' : 'FAIL'}</strong> · 浏览器每 10ms 采样，但判定来自 Rust typed contracts；截图仅供诊断，不参与通过条件。</p>
<section><h2>本阶段结果</h2><ul><li>真实声明：乾坤符 explode = 6 × 120ms = 720ms</li><li>${frames.length} 个连续语义帧，逻辑时钟精确：${clockExact}</li><li>观察到请求帧：${observedFrames.join(', ')}</li><li>素材状态：${observedStates.join(', ')}</li><li>负控制：pending 却声称已绘制，被 DSL 检出：${evaluation.deliberate_pending_failure_detected}</li></ul><pre>${escapeHtml(JSON.stringify(evaluation.first_deliberate_diff, null, 2))}</pre></section>
<h2>关键帧截图（诊断证据）</h2><div class="grid">${cards}</div>
<h2>完整 10ms 语义时间线</h2><div class="timeline"><table><thead><tr><th>test ms</th><th>effect phase</th><th>requested</th><th>displayed</th><th>asset</th><th>fallback</th></tr></thead><tbody>${rows}</tbody></table></div>
<h2>Phase gate</h2><p>Phase 3 到此停止；未开始 Phase 4。原始 test transport：<a href="browser-trace.tsv">browser-trace.tsv</a>，结构化判定：<a href="evaluation.json">evaluation.json</a>。</p></html>`);

console.log(`semantic cast-skill report: ${resolve(outputDir, 'index.html')}`);
if (!passed) process.exitCode = 2;
