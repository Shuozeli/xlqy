import { cp, readFile, readdir, rm } from 'node:fs/promises';
import { resolve } from 'node:path';

const reportRoot = resolve(process.env.XLQY_SKILL_REPORT_ROOT
  ?? resolve(import.meta.dirname, 'artifacts/skill-behavior-all-166'));
const rerunRoot = resolve(process.env.XLQY_SKILL_RERUN_ROOT ?? '');

if (!process.env.XLQY_SKILL_RERUN_ROOT) {
  throw new Error('XLQY_SKILL_RERUN_ROOT is required');
}

const sampleDirectories = async (root) => (await readdir(root, { withFileTypes: true }))
  .filter((entry) => entry.isDirectory() && /^\d{3}-/.test(entry.name))
  .map((entry) => entry.name);

const targetBySkillId = new Map();
for (const directory of await sampleDirectories(reportRoot)) {
  const trace = JSON.parse(await readFile(resolve(reportRoot, directory, 'trace.json'), 'utf8'));
  if (targetBySkillId.has(trace.skillId)) {
    throw new Error(`duplicate report skillId: ${trace.skillId}`);
  }
  targetBySkillId.set(trace.skillId, directory);
}

let replaced = 0;
for (const directory of await sampleDirectories(rerunRoot)) {
  const trace = JSON.parse(await readFile(resolve(rerunRoot, directory, 'trace.json'), 'utf8'));
  const targetDirectory = targetBySkillId.get(trace.skillId);
  if (!targetDirectory) throw new Error(`rerun skill is absent from report: ${trace.skillId}`);
  const target = resolve(reportRoot, targetDirectory);
  await rm(target, { recursive: true, force: true });
  await cp(resolve(rerunRoot, directory), target, { recursive: true });
  replaced += 1;
  console.log(`${trace.skillId} -> ${targetDirectory}`);
}

console.log(`replaced ${replaced} skill reruns`);
