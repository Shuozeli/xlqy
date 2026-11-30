import { mkdir } from 'node:fs/promises';
import { resolve } from 'node:path';

import { scenarios } from './monster-siege-catalog.mjs';
import { writeReport } from './report.mjs';
import { runScenario } from './runner.mjs';

const outputRoot = resolve(
  process.env.XLQY_MONSTER_SIEGE_OUTPUT
    ?? 'artifacts/scenario-review/monster-siege/latest',
);
process.env.XLQY_REPORT_TITLE ??= 'XLQY 怪物攻城双人 E2E';
const baseUrl = process.env.XLQY_REVIEW_URL;
const serverBase = process.env.XLQY_SERVER_BASE?.replace(/\/$/, '');
if (!baseUrl || !serverBase) {
  throw new Error('XLQY_REVIEW_URL and XLQY_SERVER_BASE are required');
}

await mkdir(outputRoot, { recursive: true });
const results = [];
for (const scenario of scenarios) {
  console.log(`▶ [${scenario.arc}] ${scenario.id}: ${scenario.title}`);
  const result = await runScenario({ scenario, baseUrl, serverBase, outputRoot });
  results.push(result);
  console.log(`${result.passed ? '✓' : '✗'} ${scenario.id} (${result.frames.length} frames)`);
  if (!result.passed) break;
}
await writeReport(outputRoot, results);
if (results.some((result) => !result.passed)) process.exitCode = 2;
