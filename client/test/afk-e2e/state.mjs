function finiteNumber(value, fallback = 0) {
  return Number.isFinite(value) ? value : fallback;
}

export function inventoryQuantities(inventoryState) {
  const quantities = new Map();
  for (const item of inventoryState?.bag ?? []) {
    if (typeof item?.name !== 'string' || item.name.length === 0) continue;
    quantities.set(item.name, (quantities.get(item.name) ?? 0) + finiteNumber(item.quantity));
  }
  return quantities;
}

export function snapshotAfkState(render) {
  if (!render || typeof render !== 'object') throw new Error('typed render projection is unavailable');
  const character = render.character_state;
  const assistant = render.assistant_status_ui;
  if (!character || !assistant) {
    throw new Error('typed render projection is missing character or assistant state');
  }
  const confirmedPosition = Array.isArray(render.player?.confirmed)
    ? render.player.confirmed
    : [render.player?.confirmed?.x, render.player?.confirmed?.y];
  return {
    map: render.map_name ?? render.map?.name ?? '',
    character: {
      name: character.name ?? '',
      level: finiteNumber(character.level),
      ascension: finiteNumber(character.asc_class),
      experience: finiteNumber(character.exp),
      numen: finiteNumber(character.numen),
      fame: finiteNumber(character.fame),
      gold: finiteNumber(character.gold),
      life: finiteNumber(render.player?.life),
      lifeMaximum: finiteNumber(render.player?.life_max),
      x: finiteNumber(confirmedPosition[0]),
      y: finiteNumber(confirmedPosition[1]),
    },
    assistant: {
      synchronized: assistant.synchronized === true,
      running: assistant.running === true,
      phase: assistant.phase ?? '',
      targetName: assistant.target_name ?? '',
      stopReason: assistant.stop_reason ?? '',
      kills: finiteNumber(assistant.statistics?.kills),
      reportedExperience: finiteNumber(assistant.statistics?.experience),
      reportedItems: finiteNumber(assistant.statistics?.items),
    },
    assistantMotion: render.player?.server_motion?.source === 'assistant',
    presentedSkillIds: new Set((render.skill_presentation_events ?? [])
      .filter((event) => event?.kind === 'preparing' || event?.kind === 'released')
      .map((event) => event.skill_id)
      .filter(Boolean)),
    releasedSkillIds: new Set((render.skill_presentation_events ?? [])
      .filter((event) => event?.kind === 'released')
      .map((event) => event.skill_id)
      .filter(Boolean)),
    inventory: inventoryQuantities(render.inventory_state),
  };
}

function inventoryDelta(before, after) {
  const names = new Set([...before.keys(), ...after.keys()]);
  return new Map([...names].map((name) => [name, (after.get(name) ?? 0) - (before.get(name) ?? 0)]));
}

export function diffAfkState(before, after) {
  return {
    experience: after.character.experience - before.character.experience,
    numen: after.character.numen - before.character.numen,
    fame: after.character.fame - before.character.fame,
    gold: after.character.gold - before.character.gold,
    kills: after.assistant.kills - before.assistant.kills,
    inventory: inventoryDelta(before.inventory, after.inventory),
  };
}

export function serializeAfkState(state) {
  return {
    ...state,
    presentedSkillIds: [...state.presentedSkillIds].sort(),
    releasedSkillIds: [...state.releasedSkillIds].sort(),
    inventory: Object.fromEntries([...state.inventory.entries()].sort(([left], [right]) => left.localeCompare(right))),
  };
}

export function serializeAfkDelta(delta) {
  return {
    ...delta,
    inventory: Object.fromEntries([...delta.inventory.entries()].sort(([left], [right]) => left.localeCompare(right))),
  };
}
