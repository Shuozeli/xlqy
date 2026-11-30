export function estimatedScenarioWeight(scenario) {
  const attempts = scenario.maxSetupAttempts ?? 1;
  const stepWeight = scenario.steps.reduce((total, step) => {
    if (step.advanceMs) {
      const captureEveryMs = step.captureEveryMs ?? step.advanceMs;
      return total + Math.ceil(step.advanceMs / captureEveryMs);
    }
    return total + (step.capture ? 1 : 0) + (step.command || step.waitFor ? 1 : 0);
  }, 0);
  return Math.max(1, stepWeight) * attempts;
}

export function assignScenarioShards(scenarios, shardTotal) {
  if (!Number.isInteger(shardTotal) || shardTotal < 1) {
    throw new Error(`XLQY_SHARD_TOTAL must be a positive integer, got ${shardTotal}`);
  }
  const shards = Array.from({ length: shardTotal }, () => ({ weight: 0, scenarios: [] }));
  const ordered = scenarios.map((scenario, sourceIndex) => ({
    scenario,
    sourceIndex,
    weight: estimatedScenarioWeight(scenario),
  })).sort((left, right) => right.weight - left.weight || left.sourceIndex - right.sourceIndex);

  for (const item of ordered) {
    const target = shards.reduce((best, shard) =>
      (shard.weight < best.weight ? shard : best), shards[0]);
    target.scenarios.push(item);
    target.weight += item.weight;
  }
  for (const shard of shards) shard.scenarios.sort((a, b) => a.sourceIndex - b.sourceIndex);
  return shards.map((shard) => ({
    weight: shard.weight,
    scenarios: shard.scenarios.map((item) => item.scenario),
  }));
}

export function selectScenarioShard(scenarios, shardIndex, shardTotal) {
  if (!Number.isInteger(shardIndex) || shardIndex < 0 || shardIndex >= shardTotal) {
    throw new Error(`XLQY_SHARD_INDEX must be in [0, ${shardTotal}), got ${shardIndex}`);
  }
  return assignScenarioShards(scenarios, shardTotal)[shardIndex];
}
