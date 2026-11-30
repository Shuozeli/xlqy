import { mkdir } from 'node:fs/promises';
import { resolve } from 'node:path';

import { scenarios } from './catalog.mjs';
import { writeReport } from './report.mjs';
import { runScenario } from './runner.mjs';
import { selectScenarioShard } from './sharding.mjs';

const outputRoot = resolve(process.env.XLQY_SCENARIO_OUTPUT ?? 'artifacts/scenario-review/latest');
const baseUrl = process.env.XLQY_REVIEW_URL ?? 'http://127.0.0.1:8894/';
const serverBase = (process.env.XLQY_SERVER_BASE ?? 'http://127.0.0.1:7003').replace(/\/$/, '');
const selectedIds = new Set((process.env.XLQY_SCENARIOS ?? '').split(',').filter(Boolean));
const explicitlySelected = selectedIds.size > 0
  ? scenarios.filter((scenario) => selectedIds.has(scenario.id)) : scenarios;
const shardTotal = Number.parseInt(process.env.XLQY_SHARD_TOTAL ?? '1', 10);
const shardIndex = Number.parseInt(process.env.XLQY_SHARD_INDEX ?? '0', 10);
const shard = selectScenarioShard(explicitlySelected, shardIndex, shardTotal);
const selected = shard.scenarios;
if (selected.length === 0) throw new Error('no matching scenarios');

console.log(`shard ${shardIndex + 1}/${shardTotal}: ${selected.length} scenarios, estimated weight ${shard.weight}`);

await mkdir(outputRoot, { recursive: true });
const results = [];
for (const scenario of selected) {
  console.log(`▶ ${scenario.id}: ${scenario.title}`);
  const setupAttempts = [];
  let result;
  for (let attempt = 1; attempt <= (scenario.maxSetupAttempts ?? 1); attempt += 1) {
    result = await runScenario({ scenario, baseUrl, serverBase, outputRoot });
    setupAttempts.push({
      attempt,
      failure: result.failure,
      start: result.frames[0]?.player?.predicted ?? null,
      visibleNpcNames: result.frames[0]?.entities?.map((entity) => entity.name) ?? [],
    });
    const retryableSetupFailure = result.failure === 'no visible typed NPC is available for the scenario: 新手指导员';
    if (!retryableSetupFailure || attempt === scenario.maxSetupAttempts) break;
    console.log(`↻ ${scenario.id}: setup attempt ${attempt} had no required NPC; retrying`);
  }
  result.setupAttempts = setupAttempts;
  results.push(result);
  console.log(`${result.passed ? '✓' : '✗'} ${scenario.id} (${result.frames.length} frames)`);
}
await writeReport(outputRoot, results);
if (results.some((result) => !result.passed)) process.exitCode = 2;
