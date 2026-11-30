export function skillWeight(skill) {
  return Math.floor(skill.sampleMs / 20) + 1;
}

export function assignSkillShards(skills, shardTotal) {
  if (!Number.isInteger(shardTotal) || shardTotal < 1) {
    throw new Error(`XLQY_SKILL_PILOT_SHARD_TOTAL must be a positive integer, got ${shardTotal}`);
  }
  const shards = Array.from({ length: shardTotal }, () => ({ weight: 0, skills: [] }));
  const ordered = [...skills].sort((left, right) =>
    skillWeight(right) - skillWeight(left) || left.globalIndex - right.globalIndex);
  for (const skill of ordered) {
    const target = shards.reduce((best, shard) =>
      (shard.weight < best.weight ? shard : best), shards[0]);
    target.skills.push(skill);
    target.weight += skillWeight(skill);
  }
  for (const shard of shards) {
    shard.skills.sort((left, right) => left.globalIndex - right.globalIndex);
  }
  return shards;
}

export function selectSkillShard(skills, shardIndex, shardTotal) {
  if (!Number.isInteger(shardIndex) || shardIndex < 0 || shardIndex >= shardTotal) {
    throw new Error(`XLQY_SKILL_PILOT_SHARD_INDEX must be in [0, ${shardTotal}), got ${shardIndex}`);
  }
  return assignSkillShards(skills, shardTotal)[shardIndex];
}
