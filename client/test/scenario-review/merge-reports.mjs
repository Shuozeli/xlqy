import { readFile } from 'node:fs/promises';
import { resolve } from 'node:path';

import { writeReport } from './report.mjs';

const [outputRoot, ...reportPaths] = process.argv.slice(2);
if (!outputRoot || reportPaths.length === 0) {
  throw new Error('usage: merge-reports.mjs <output-root> <report.json>...');
}
const byId = new Map();
for (const reportPath of reportPaths) {
  const report = JSON.parse(await readFile(resolve(reportPath), 'utf8'));
  for (const result of report.results) byId.set(result.id, result);
}
await writeReport(resolve(outputRoot), [...byId.values()]);
