import assert from 'node:assert/strict';
import test from 'node:test';

import { assignSkillShards, selectSkillShard } from './skill-behavior-sharding.mjs';

const skills = [100, 20, 80, 40, 60].map((sampleMs, globalIndex) =>
  ({ globalIndex, sampleMs }));

test('skill shards are deterministic, exhaustive, and disjoint', () => {
  const first = assignSkillShards(skills, 2);
  const second = assignSkillShards(skills, 2);
  assert.deepEqual(first, second);
  const indices = first.flatMap((shard) => shard.skills.map((skill) => skill.globalIndex));
  assert.deepEqual([...indices].sort((a, b) => a - b), [0, 1, 2, 3, 4]);
  assert.equal(new Set(indices).size, skills.length);
});

test('invalid skill shard selection fails closed', () => {
  assert.throws(() => assignSkillShards(skills, 0), /positive integer/);
  assert.throws(() => selectSkillShard(skills, 2, 2), /must be in/);
});
