import { mkdir } from 'node:fs/promises';
import { resolve } from 'node:path';

import { scenarios } from './daily-loop-catalog.mjs';
import { writeReport } from './report.mjs';
import { runScenario } from './runner.mjs';

const outputRoot = resolve(
  process.env.XLQY_DAILY_LOOP_OUTPUT
    ?? 'artifacts/scenario-review/daily-loop/latest',
);
process.env.XLQY_REPORT_TITLE ??= 'XLQY 循环任务 E2E';
const baseUrl = process.env.XLQY_REVIEW_URL;
const serverBase = process.env.XLQY_SERVER_BASE?.replace(/\/$/, '');
if (!baseUrl || !serverBase) {
  throw new Error('XLQY_REVIEW_URL and XLQY_SERVER_BASE are required');
}
const selectedIds = new Set(
  (process.env.XLQY_DAILY_LOOP_SCENARIOS ?? '').split(',').filter(Boolean),
);
const selected = scenarios.filter((scenario) =>
  selectedIds.size === 0 || selectedIds.has(scenario.id));

if (selected.length === 0) throw new Error('no matching daily-loop scenarios');
await mkdir(outputRoot, { recursive: true });
const results = [];
for (const scenario of selected) {
  if (scenario.debugDialogueShowcase) {
    const showcase = scenario.debugDialogueShowcase;
    const query = new URLSearchParams({
      source_map: showcase.sourceMap,
      map: showcase.map,
      name: showcase.name,
      x: String(showcase.x),
      y: String(showcase.y),
    });
    const response = await fetch(`${serverBase}/debug/simulation/dialogue/showcase?${query}`, {
      method: 'POST',
    });
    if (!response.ok) {
      throw new Error(`dialogue showcase setup failed: ${response.status} ${await response.text()}`);
    }
  }
  const showcases = scenario.debugCombatShowcases
    ?? (scenario.debugCombatShowcase ? [scenario.debugCombatShowcase] : []);
  for (const [index, showcase] of showcases.entries()) {
    const query = new URLSearchParams({
      map: showcase.map,
      name: showcase.name,
      x: String(showcase.x),
      y: String(showcase.y),
      count: String(showcase.count),
      reset: String(index === 0),
    });
    const response = await fetch(`${serverBase}/debug/simulation/combat/showcase?${query}`, {
      method: 'POST',
    });
    if (!response.ok) {
      throw new Error(`combat showcase setup failed: ${response.status} ${await response.text()}`);
    }
  }
  console.log(`▶ [${scenario.arc}] ${scenario.id}: ${scenario.title}`);
  const result = await runScenario({ scenario, baseUrl, serverBase, outputRoot });
  results.push(result);
  console.log(`${result.passed ? '✓' : '✗'} ${scenario.id} (${result.frames.length} frames)`);
  if (!result.passed) break;
}
await writeReport(outputRoot, results);
if (results.some((result) => !result.passed)) process.exitCode = 2;
