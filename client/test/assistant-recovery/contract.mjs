// Source-fixture assertions over test-only typed UI projections, not gameplay state.
export function assertSourceSkillSlots(config) {
  for (const [group, count] of [['attack', 6], ['support', 4]]) {
    const slots = config?.[`saved_${group}_skills`];
    if (!Array.isArray(slots) || slots.length !== count) {
      throw new Error(`${group}: expected ${count} recovered slots`);
    }
    for (let index = 0; index < count; index += 1) {
      const slot = slots[index];
      const expectedQuickSlot = group === 'attack' ? index : index + 6;
      const expectedInterval = group === 'attack'
        ? (index + 1) * 1000
        : index === 3 ? 40_000 : (index + 1) * 100_000;
      if (slot?.quick_slot !== expectedQuickSlot || slot?.skill_id !== ''
        || slot?.min_interval_ms !== expectedInterval || slot?.disabled !== false) {
        throw new Error(`${group} slot ${index + 1}: recovered quick slot, legacy identity, interval or enabled state differs`);
      }
    }
  }
}

export function activityToggleIndexes(activities, enabledKinds) {
  if (!Array.isArray(activities)) throw new Error('assistant activities are unavailable');
  const desired = new Set(enabledKinds);
  return activities.flatMap((activity, index) =>
    activity?.enabled === desired.has(activity?.kind) ? [] : [index]);
}

export function activityProfileMatches(activities, enabledKinds) {
  if (!Array.isArray(activities)) return false;
  const actual = new Set(activities.filter((activity) => activity?.enabled).map((activity) => activity.kind));
  const desired = new Set(enabledKinds);
  return actual.size === desired.size && [...desired].every((kind) => actual.has(kind));
}
