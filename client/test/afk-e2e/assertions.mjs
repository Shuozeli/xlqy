function requireCondition(condition, message) {
  if (!condition) throw new Error(message);
}

export function assertAfkPrerequisites(scenario, state) {
  const expected = scenario.prerequisites;
  requireCondition(state.assistant.synchronized, 'assistant state is not synchronized');
  requireCondition(state.map === expected.map, `expected map ${expected.map}, received ${state.map}`);
  requireCondition(
    state.character.level >= expected.minimumLevel,
    `expected level >= ${expected.minimumLevel}, received ${state.character.level}`,
  );
  requireCondition(
    state.character.ascension >= expected.minimumAscension,
    `expected ascension >= ${expected.minimumAscension}, received ${state.character.ascension}`,
  );
  requireCondition(state.character.life > 0, 'character must be alive before AFK starts');
}

export function createAfkObservations() {
  return {
    targetNames: new Set(),
    assistantMotion: false,
    presentedSkillIds: new Set(),
    releasedSkillIds: new Set(),
    maximumKills: 0,
    initialPosition: null,
    finalPosition: null,
  };
}

export function observeAfkState(observations, state) {
  const position = [state.character.x, state.character.y];
  observations.initialPosition ??= position;
  observations.finalPosition = position;
  if (state.assistant.targetName) observations.targetNames.add(state.assistant.targetName);
  observations.assistantMotion ||= state.assistantMotion
    || position[0] !== observations.initialPosition[0]
    || position[1] !== observations.initialPosition[1];
  observations.maximumKills = Math.max(observations.maximumKills, state.assistant.kills);
  for (const skillId of state.presentedSkillIds) observations.presentedSkillIds.add(skillId);
  for (const skillId of state.releasedSkillIds) observations.releasedSkillIds.add(skillId);
  return observations;
}

export function afkOutcomeReached(scenario, baseline, current) {
  const deltaKills = current.assistant.kills - baseline.assistant.kills;
  return deltaKills >= scenario.expected.minimumKills
    && current.character.experience - baseline.character.experience >= scenario.expected.minimumExperienceDelta
    && current.character.numen - baseline.character.numen >= scenario.expected.minimumNumenDelta;
}

export function assertAfkRunHealthy(state) {
  requireCondition(state.character.life > 0, 'character died before the AFK oracle completed');
  requireCondition(
    state.assistant.running,
    `assistant stopped before the AFK oracle completed (reason=${state.assistant.stopReason || 'unknown'})`,
  );
}

export function assertAfkStopped(state) {
  requireCondition(!state.assistant.running, 'assistant remained running after stop acknowledgement');
  requireCondition(state.assistant.phase === 'idle', `expected stopped assistant phase idle, received ${state.assistant.phase}`);
}

export function assertAfkOutcome(scenario, baseline, finalState, observations, delta) {
  requireCondition(delta.kills >= scenario.expected.minimumKills,
    `expected at least ${scenario.expected.minimumKills} kill(s), received ${delta.kills}; ${JSON.stringify({
      targets: [...observations.targetNames],
      motion: observations.assistantMotion,
      from: observations.initialPosition,
      to: observations.finalPosition,
      presented: [...observations.presentedSkillIds],
      released: [...observations.releasedSkillIds],
      assistant: finalState.assistant,
    })}`);
  requireCondition(delta.experience >= scenario.expected.minimumExperienceDelta,
    `expected experience delta >= ${scenario.expected.minimumExperienceDelta}, received ${delta.experience}`);
  requireCondition(delta.numen >= scenario.expected.minimumNumenDelta,
    `expected numen delta >= ${scenario.expected.minimumNumenDelta}, received ${delta.numen}`);
  for (const targetName of scenario.expected.requiredTargetNames ?? []) {
    requireCondition(observations.targetNames.has(targetName), `assistant never selected target ${targetName}`);
  }
  if (scenario.expected.requireAssistantMotion) {
    requireCondition(observations.assistantMotion, 'assistant-owned server motion was not observed');
  }
  if (scenario.expected.requireSkillPresentation) {
    const configured = scenario.assistant.attackSkills.map((skill) => skill.skillId);
    requireCondition(
      configured.some((skillId) => observations.presentedSkillIds.has(skillId)),
      `no configured skill presentation was observed (${configured.join(', ')})`,
    );
  }
  if (scenario.expected.requireReleasedSkill) {
    const configured = scenario.assistant.attackSkills.map((skill) => skill.skillId);
    requireCondition(
      configured.some((skillId) => observations.releasedSkillIds.has(skillId)),
      `no configured skill reached released state (${configured.join(', ')})`,
    );
  }
  for (const [itemName, minimumDelta] of Object.entries(scenario.expected.minimumItemDeltas ?? {})) {
    requireCondition((delta.inventory.get(itemName) ?? 0) >= minimumDelta,
      `expected ${itemName} delta >= ${minimumDelta}, received ${delta.inventory.get(itemName) ?? 0}`);
  }
  requireCondition(finalState.map === scenario.prerequisites.map,
    `character left ${scenario.prerequisites.map} during AFK run`);
}
