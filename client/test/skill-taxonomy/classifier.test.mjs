import assert from 'node:assert/strict';
import { readFile, readdir } from 'node:fs/promises';
import test from 'node:test';

import { classifySkill, summarize } from './classifier.mjs';

const root = new URL('../../../', import.meta.url);
const manifest = JSON.parse(await readFile(new URL('assets/skills/manifest.json', root), 'utf8'));
const declarations = new Map();
for (const profession of ['儒家', '道家', '释家']) {
  const directory = new URL(`data/skills/${profession}/`, root);
  for (const name of await readdir(directory)) {
    const skill = JSON.parse(await readFile(new URL(name, directory), 'utf8'));
    declarations.set(skill.id, skill);
  }
}
const rows = manifest.skills.map((visual) => classifySkill({
  ...visual,
  ...(declarations.get(visual.id) ?? {}),
  images: visual.images,
}));

test('all 166 player skills have function and delivery classifications', () => {
  const summary = summarize(rows);
  assert.equal(summary.total, 166);
  assert.equal(summary.active, 136);
  assert.deepEqual(summary.unknownFunctions, []);
  assert.deepEqual(summary.unknownDeliveries, []);
});

test('classification is compositional for representative skills', () => {
  const melee = rows.find((row) => row.id === '释家/武道/015');
  assert.equal(melee.rangeClass, 'melee');
  assert(melee.roles.includes('damage'));
  assert(melee.roles.includes('control'));
  assert(melee.atoms.includes('root'));

  const heal = rows.find((row) => row.id === '道家/符术/002');
  assert(heal.roles.includes('healing/resource'));
  assert(heal.atoms.includes('restore:life'));

  const meteor = rows.find((row) => row.id === '儒家/火系/002');
  assert.equal(meteor.delivery, 'random-slope-fall');
  assert(meteor.atoms.includes('damage:fire'));

  const immunity = rows.find((row) => row.id === '释家/武道/012');
  assert(immunity.atoms.includes('damage-immunity:phys'));
  assert(!immunity.atoms.includes('attack-up:phys'));
});

test('every row produces outcome-specific contracts', () => {
  assert(rows.every((row) => row.contracts.some((contract) => contract.startsWith('outcome:'))));
  assert(rows.filter((row) => row.castable)
    .every((row) => row.contracts.includes(`delivery:${row.delivery}`)));
});
