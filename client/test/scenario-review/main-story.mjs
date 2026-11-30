import { mkdir } from 'node:fs/promises';
import { resolve } from 'node:path';

import { mainStoryScenarios } from './main-story-catalog.mjs';
import { writeReport } from './report.mjs';
import { runScenario } from './runner.mjs';

const outputRoot = resolve(
  process.env.XLQY_MAIN_STORY_OUTPUT ?? 'artifacts/scenario-review/main-story/latest',
);
process.env.XLQY_REPORT_TITLE ??= 'XLQY 主线任务 E2E';
const baseUrl = process.env.XLQY_REVIEW_URL ?? 'http://127.0.0.1:8894/';
const serverBase = (process.env.XLQY_SERVER_BASE ?? 'http://127.0.0.1:7003').replace(/\/$/, '');
const selectedArcs = new Set((process.env.XLQY_MAIN_STORY_ARCS ?? '').split(',').filter(Boolean));
const selectedIds = new Set((process.env.XLQY_MAIN_STORY_SCENARIOS ?? '').split(',').filter(Boolean));
const startStep = Number.parseInt(process.env.XLQY_MAIN_STORY_START_STEP ?? '0', 10);
const selected = mainStoryScenarios.filter((scenario) =>
  (selectedArcs.size === 0 || selectedArcs.has(scenario.arc))
    && (selectedIds.size === 0 || selectedIds.has(scenario.id)))
  .map((scenario) => Number.isInteger(startStep) && startStep > 0
    ? { ...scenario, steps: scenario.steps.slice(startStep) }
    : scenario);

if (selected.length === 0) throw new Error('no matching main-story scenarios');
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
