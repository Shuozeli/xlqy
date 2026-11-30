import assert from 'node:assert/strict';
import test from 'node:test';

import { scenarios } from './catalog.mjs';
import { assignScenarioShards, selectScenarioShard } from './sharding.mjs';

test('two shards cover every scenario exactly once', () => {
  const shards = assignScenarioShards(scenarios, 2);
  const ids = shards.flatMap((shard) => shard.scenarios.map((scenario) => scenario.id));
  assert.equal(ids.length, scenarios.length);
  assert.equal(new Set(ids).size, scenarios.length);
  assert.deepEqual([...ids].sort(), scenarios.map((scenario) => scenario.id).sort());
});

test('assignment is deterministic and reasonably balanced', () => {
  const first = assignScenarioShards(scenarios, 2);
  const second = assignScenarioShards(scenarios, 2);
  assert.deepEqual(first, second);
  const weights = first.map((shard) => shard.weight);
  assert.ok(Math.max(...weights) - Math.min(...weights) <= 25, String(weights));
});

test('shard index validation fails closed', () => {
  assert.throws(() => selectScenarioShard(scenarios, 2, 2), /must be in/);
  assert.throws(() => assignScenarioShards(scenarios, 0), /positive integer/);
});
