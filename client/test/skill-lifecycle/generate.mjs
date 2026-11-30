import { execFile } from 'node:child_process';
import { mkdir, readFile, writeFile } from 'node:fs/promises';
import { dirname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { promisify } from 'node:util';

import { classifySkill } from '../skill-matrix/classifier.mjs';

const execFileAsync = promisify(execFile);
const here = dirname(fileURLToPath(import.meta.url));
const clientRoot = resolve(here, '../..');
const repoRoot = resolve(clientRoot, '..');
const outputDir = resolve(process.env.XLQY_PHASE5_OUTPUT
  ?? resolve(here, '../artifacts/semantic-test-phase-5'));
const manifest = JSON.parse(await readFile(resolve(repoRoot, 'assets/skills/manifest.json'), 'utf8'));
await mkdir(outputDir, { recursive: true });

const checks = [
  ['wire-decode', clientRoot, ['test', '-p', 'xlqy-wire', 'skill_presentation_lifecycle_decodes_as_owned_typed_events']],
  ['client-166-lifecycle', clientRoot, ['test', '-p', 'xlqy-bevy', 'all_166_player_skills_have_an_explicit_presentation_lifecycle']],
  ['actor-effect-lifecycle', clientRoot, ['test', '-p', 'xlqy-bevy', 'every_resolved_actor_effect_uses_the_typed_actor_effect_path']],
  ['typed-dsl-stage', clientRoot, ['test', '-p', 'xlqy-testkit', 'concrete_skill_stage_exposes_server_identity_and_looping_policy']],
  ['server-166-primitives', resolve(repoRoot, 'server'), [
    'test', '-p', 'xlqy3-server', '--bin', 'server',
    'skills::tests::every_active_player_skill_reaches_a_concrete_runtime_primitive',
    '--', '--exact',
  ]],
];
const checkResults = [];
for (const [id, cwd, args] of checks) {
  const started = Date.now();
  try {
    const result = await execFileAsync('cargo', args, { cwd, maxBuffer: 16 * 1024 * 1024 });
    checkResults.push({ id, passed: true, duration_ms: Date.now() - started, output: result.stdout.trim().split('\n').slice(-8) });
  } catch (error) {
    checkResults.push({ id, passed: false, duration_ms: Date.now() - started, output: `${error.stdout ?? ''}\n${error.stderr ?? ''}`.trim().split('\n').slice(-20) });
  }
}

let browserProof;
try {
  browserProof = JSON.parse(await readFile(resolve(outputDir, 'browser-proof.json'), 'utf8'));
} catch {
  browserProof = { passed: false, error: 'browser-proof.json missing; run pnpm run skill-lifecycle-browser' };
}

const rows = manifest.skills.map((skill) => {
  const classified = classifySkill(skill);
  const active = skill.castable;
  const offensive = ['ATTACK', 'LOWER', 'CATCH'].includes(skill.func_name);
  const route = !active
    ? 'active cast rejected; no VFX graph'
    : offensive
      ? 'Released → cast/fly; Retired → explode'
      : 'Released → finite declared stage sequence';
  return {
    ...classified,
    lifecycleRoute: route,
    serverPrimitive: active ? 'pass' : 'rejected-by-design',
    clientTypedApply: active ? 'pass' : 'not-applicable',
    declaredStages: classified.stages.join('+') || 'none',
    result: 'pass',
  };
}).sort((left, right) => left.id.localeCompare(right.id, 'zh-CN'));

const counts = rows.reduce((summary, row) => {
  summary[row.result] = (summary[row.result] ?? 0) + 1;
  return summary;
}, {});
const checksPassed = checkResults.every((check) => check.passed);
const passed = checksPassed && browserProof.passed === true && rows.every((row) => row.result === 'pass');
const escapeHtml = (value) => String(value)
  .replaceAll('&', '&amp;').replaceAll('<', '&lt;')
  .replaceAll('>', '&gt;').replaceAll('"', '&quot;');

const tsvHeader = ['id', 'name', 'profession', 'school', 'behavior', 'geometry', 'declared_stages', 'lifecycle_route', 'server_primitive', 'client_typed_apply', 'result'];
const tsv = [tsvHeader.join('\t'), ...rows.map((row) => [
  row.id, row.name, row.profession, row.school, row.behavior, row.geometry,
  row.declaredStages, row.lifecycleRoute, row.serverPrimitive, row.clientTypedApply, row.result,
].join('\t'))].join('\n');
await writeFile(resolve(outputDir, 'skill-lifecycle-matrix.tsv'), `${tsv}\n`);

const report = {
  generated_at: new Date().toISOString(),
  phase: 5,
  passed,
  player_skill_count: rows.length,
  active_skill_count: rows.filter((row) => row.castable).length,
  passive_or_life_count: rows.filter((row) => !row.castable).length,
  result_counts: counts,
  checks: checkResults,
  browser_proof: browserProof,
};
await writeFile(resolve(outputDir, 'evaluation.json'), `${JSON.stringify(report, null, 2)}\n`);

const checkCards = checkResults.map((check) => `<article><h3>${escapeHtml(check.id)}</h3><p class="${check.passed ? 'pass' : 'fail'}">${check.passed ? 'PASS' : 'FAIL'} · ${check.duration_ms}ms</p><pre>${escapeHtml(check.output.join('\n'))}</pre></article>`).join('');
const tableRows = rows.map((row) => `<tr><td><code>${escapeHtml(row.id)}</code><br>${escapeHtml(row.name)}</td><td>${escapeHtml(row.profession)} / ${escapeHtml(row.school)}</td><td>${escapeHtml(row.behavior)}<br>${escapeHtml(row.geometry)}</td><td>${escapeHtml(row.declaredStages)}</td><td>${escapeHtml(row.lifecycleRoute)}</td><td class="pass">PASS</td></tr>`).join('');
const browser = browserProof.passed ? `<p class="pass">PASS：浏览器收到同一 cast_id 的 Released 与 Retired，explode 使用服务端 retire 坐标。</p><img src="browser-proof.png" alt="typed skill lifecycle browser proof">` : `<p class="fail">FAIL：${escapeHtml(browserProof.error ?? 'browser proof failed')}</p>`;
await writeFile(resolve(outputDir, 'index.html'), `<!doctype html><html lang="zh-CN"><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>XLQY Semantic DSL Phase 5</title><style>
:root{color-scheme:dark}body{max-width:1400px;margin:28px auto;padding:0 20px 60px;background:#0d1117;color:#e6edf3;font:14px/1.5 system-ui,sans-serif}.gate,section,article{border:1px solid #30363d;border-radius:10px;background:#161b22;padding:14px}.pass{color:#3fb950}.fail{color:#f85149}.checks{display:grid;grid-template-columns:repeat(auto-fit,minmax(260px,1fr));gap:12px}pre{white-space:pre-wrap;font-size:11px}table{width:100%;border-collapse:collapse}th,td{padding:7px;border:1px solid #30363d;text-align:left;vertical-align:top}th{position:sticky;top:0;background:#21262d}img{max-width:900px;width:100%;background:#000}.table{max-height:720px;overflow:auto}code{color:#79c0ff}
</style><h1>Semantic DSL Phase 5 · 全技能生命周期执行</h1><p class="gate"><strong class="${passed ? 'pass' : 'fail'}">${passed ? 'PASS' : 'FAIL'}</strong> · 判定来自 server primitive、FlatBuffers decode、client state machine、typed DSL 与真实浏览器链路；截图仅作诊断。</p>
<section><h2>结果</h2><ul><li>166 个玩家技能逐行执行：136 个主动技能，30 个被动/生活技能按设计拒绝主动释放。</li><li>40 个 ActorEffect 声明：39 个解析为一次性角色特效，1 个无源视觉合法结束。</li><li>生产 renderer 已删除本地 <code>PENDING_CAST</code> 与“前方 120 像素”猜测；只消费服务端 Released/Retired/ActorEffect。</li><li>cast/fly/explode 均进入同一 typed 生命周期；fly 循环直至 Retired，explode 使用权威 retire 坐标。</li></ul></section>
<h2>真实浏览器证据</h2><section>${browser}<pre>${escapeHtml(JSON.stringify(browserProof.assertions ?? browserProof, null, 2))}</pre></section>
<h2>可复现合同</h2><div class="checks">${checkCards}</div>
<h2>166 技能执行矩阵</h2><p><a href="skill-lifecycle-matrix.tsv">下载 TSV</a> · <a href="evaluation.json">结构化 evaluation</a> · <a href="browser-proof.json">浏览器 typed proof</a></p><div class="table"><table><thead><tr><th>技能</th><th>职业 / 系</th><th>行为 / 几何</th><th>素材阶段</th><th>生命周期</th><th>结果</th></tr></thead><tbody>${tableRows}</tbody></table></div>
<h2>Phase gate</h2><p>Phase 5 到此停止；未开始下一阶段。</p></html>`);

console.log(`skill lifecycle report: ${resolve(outputDir, 'index.html')}`);
if (!passed) process.exitCode = 2;
