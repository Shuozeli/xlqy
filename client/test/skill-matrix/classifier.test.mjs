import assert from 'node:assert/strict';
import { existsSync } from 'node:fs';
import { readFile } from 'node:fs/promises';
import test from 'node:test';

import {
  behaviorRoutes,
  classifySkill,
  classifyVisual,
  requiredContracts,
  summarize,
} from './classifier.mjs';

// The skill manifest is original art (assets/), which the open-source tree
// does not contain: without it every case is skipped, unless
// XLQY_REQUIRE_PRIVATE_INPUTS=1 (the release gate) makes that a failure.
const manifestUrl = new URL('../../../assets/skills/manifest.json', import.meta.url);
const skip = !existsSync(manifestUrl) && process.env.XLQY_REQUIRE_PRIVATE_INPUTS !== '1'
  && 'private input not checked out: assets/skills/manifest.json';
const manifest = skip ? { skills: [] } : JSON.parse(await readFile(manifestUrl, 'utf8'));
const rows = manifest.skills.map(classifySkill);
const check = (name, fn) => test(name, { skip }, fn);

check('all thirteen source function classes have explicit behavior routes', () => {
  assert.deepEqual(Object.keys(behaviorRoutes).sort(), [
    'APPEND', 'ATTACK', 'BASIC', 'CATCH', 'ENHANCE', 'IMMUNITY', 'LIVE',
    'LOWER', 'REBOUND', 'RECOVER', 'RELIVE', 'SUMMON', 'TURN',
  ]);
  assert.equal(rows.filter((row) => row.behavior === 'unknown').length, 0);
});

check('canonical player catalogue identities are unique and complete', () => {
  assert.equal(rows.length, 166);
  assert.equal(new Set(rows.map((row) => row.id)).size, 166);
  assert.equal(rows.filter((row) => row.castable).length, 136);
  assert.equal(rows.filter((row) => row.behavior === 'passive').length, 18);
  assert.equal(rows.filter((row) => row.behavior === 'life-operation').length, 12);
});

check('every shipped movement geometry is explicitly routed', () => {
  assert.deepEqual([...new Set(rows.filter((row) => row.geometry === 'unknown').map((row) => row.moveType))], []);
});

check('current renderer coverage is measured without treating explode as the whole skill', () => {
  const summary = summarize(rows);
  assert.equal(summary.stageCoverage.complete, 51);
  assert.equal(summary.stageCoverage.partial, 20);
  assert.equal(summary.stageCoverage.none, 62);
  assert.equal(summary.stageCoverage.absent, 3);
  assert.equal(summary.stageCoverage['not-applicable'], 30);
});

check('phase three skill remains explicitly marked as an explode-only vertical slice', () => {
  const row = rows.find((skill) => skill.id === '道家/符术/001');
  assert.deepEqual(classifyVisual(manifest.skills.find((skill) => skill.id === row.id)), {
    stages: ['fly', 'explode'],
    route: 'explode-only-partial',
    stageCoverage: 'partial',
  });
  assert.equal(row.phase3Coverage, 'explode-only-vertical-slice');
});

check('behavior templates add specialized semantic contracts', () => {
  const buff = rows.find((row) => row.behavior === 'buff');
  const summon = rows.find((row) => row.behavior === 'summon');
  const passive = rows.find((row) => row.behavior === 'passive');
  assert(requiredContracts(buff).includes('buff-expiry'));
  assert(requiredContracts(summon).includes('summon-owner'));
  assert.deepEqual(requiredContracts(passive), [
    'not-castable', 'learn-and-upgrade', 'passive-state-projection',
  ]);
});
