import { mkdir } from 'node:fs/promises';
import { resolve } from 'node:path';

import { baxianScenarios } from './baxian-catalog.mjs';
import { writeReport } from './report.mjs';
import { runScenario } from './runner.mjs';

const outputRoot = resolve(
  process.env.XLQY_BAXIAN_OUTPUT ?? 'artifacts/scenario-review/baxian/latest',
);
process.env.XLQY_REPORT_TITLE ??= 'XLQY 八仙任务 E2E';
const baseUrl = process.env.XLQY_REVIEW_URL ?? 'http://127.0.0.1:8894/';
const serverBase = (process.env.XLQY_SERVER_BASE ?? 'http://127.0.0.1:7003').replace(/\/$/, '');
const selectedIds = new Set((process.env.XLQY_BAXIAN_SCENARIOS ?? '').split(',').filter(Boolean));
const selected = baxianScenarios.filter((scenario) =>
  selectedIds.size === 0 || selectedIds.has(scenario.id));

if (selected.length === 0) throw new Error('no matching Baxian scenarios');
await mkdir(outputRoot, { recursive: true });
const results = [];
for (const scenario of selected) {
  console.log(`▶ [${scenario.arc}] ${scenario.id}: ${scenario.title}`);
  const result = await runScenario({ scenario, baseUrl, serverBase, outputRoot });
  results.push(result);
  console.log(`${result.passed ? '✓' : '✗'} ${scenario.id} (${result.frames.length} frames)`);
  if (!result.passed) break;
}
await writeReport(outputRoot, results);
if (results.some((result) => !result.passed)) process.exitCode = 2;
