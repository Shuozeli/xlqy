import assert from 'node:assert/strict';
import test from 'node:test';
import { resolve } from 'node:path';
import {
  AFK_COMBAT_MONSTERS,
  AFK_PROFESSIONS,
  PET_COMBAT_CASES,
  RANDOM_AREA_CASTS,
  buildAfkCombatMatrix,
  castsAllowed,
  loadOffensiveSkillMatrix,
} from './combat-matrix.mjs';

const dataRoot = resolve(import.meta.dirname, '../../../data');

test('AFK combat matrix covers every source enemy on all three post-ascension maps', async () => {
  // Arrange
  const expectedByMap = { '试炼幻境': 9, '七星洞二层': 7, '花雨洞二层': 4 };
  const skills = await loadOffensiveSkillMatrix(dataRoot);

  // Act
  const matrix = buildAfkCombatMatrix(skills);
  const covered = new Set(matrix.map((entry) => `${entry.monster.map}/${entry.monster.name}`));

  // Assert
  assert.deepEqual(Object.fromEntries(AFK_COMBAT_MONSTERS.map(({ map, names }) => [map, names.length])), expectedByMap);
  assert.equal(covered.size, 20);
  assert.equal(matrix.length, skills.length);
});

test('AFK skill sweep includes every offensive source skill and all professions', async () => {
  // Arrange
  const expectedCounts = { '道家': 19, '儒家': 28, '释家': 16 };

  // Act
  const skills = await loadOffensiveSkillMatrix(dataRoot);
  const counts = Object.fromEntries(AFK_PROFESSIONS.map((profession) => [
    profession, skills.filter((skill) => skill.profession === profession).length,
  ]));

  // Assert
  assert.equal(skills.length, 63);
  assert.deepEqual(counts, expectedCounts);
  assert.equal(new Set(skills.map((skill) => skill.id)).size, skills.length);
  assert.deepEqual(
    skills.filter((skill) => skill.damageCap === 0).map((skill) => skill.id),
    ['释家/密宗/003'],
  );
});

test('only randomly scattered area skills may be cast again after hitting nothing', async () => {
  // Arrange
  const skills = await loadOffensiveSkillMatrix(dataRoot);

  // Act
  const repeated = skills.filter((skill) => castsAllowed(skill) > 1);

  // Assert
  assert.ok(repeated.some((skill) => skill.id === '道家/咒术/013'));
  assert.ok(repeated.every((skill) => skill.target === 'SELF_OR_CASTER_AREA'
    && castsAllowed(skill) === RANDOM_AREA_CASTS));
  assert.equal(castsAllowed(skills.find((skill) => skill.id === '儒家/冰系/012')), 1);
});

test('pet combat requires both real outgoing damage and durable incoming damage', () => {
  // Arrange
  const ids = PET_COMBAT_CASES.map((entry) => entry.id);

  // Act
  const attack = PET_COMBAT_CASES.find((entry) => entry.id === 'pet-attacks-enemy');
  const tank = PET_COMBAT_CASES.find((entry) => entry.id === 'enemy-damages-pet');

  // Assert
  assert.deepEqual(ids, ['pet-attacks-enemy', 'enemy-damages-pet']);
  assert.equal(attack?.requireTargetLifeDecrease, true);
  assert.equal(tank?.requireDurablePetLifeDecrease, true);
});
