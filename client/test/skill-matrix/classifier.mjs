export const behaviorRoutes = Object.freeze({
  BASIC: { behavior: 'passive', template: 'passive-projection' },
  LIVE: { behavior: 'life-operation', template: 'life-operation' },
  ATTACK: { behavior: 'damage', template: 'damage-cast' },
  LOWER: { behavior: 'debuff', template: 'debuff-cast' },
  ENHANCE: { behavior: 'buff', template: 'buff-cast' },
  RECOVER: { behavior: 'recovery', template: 'recovery-cast' },
  REBOUND: { behavior: 'reflect', template: 'reflect-cast' },
  IMMUNITY: { behavior: 'immunity', template: 'immunity-cast' },
  RELIVE: { behavior: 'revive', template: 'revive-cast' },
  TURN: { behavior: 'element-transform', template: 'element-transform-cast' },
  APPEND: { behavior: 'weapon-enchant', template: 'weapon-enchant-cast' },
  SUMMON: { behavior: 'summon', template: 'summon-cast' },
  CATCH: { behavior: 'pet-capture', template: 'pet-capture-cast' },
});

const geometryRoutes = Object.freeze({
  OWNER: 'owner',
  SINGLE_TRACE: 'single-projectile',
  MULTI_TRACE: 'multi-projectile',
  SINGLE_LOCK: 'locked-target',
  MELEE_LOCK_REGION: 'melee-region',
  FIXED_REGION: 'fixed-region',
  OWNER_REGION_EIGHT_DIRECTION: 'owner-eight-direction',
  SINGLE_SECTOR_REGION_EIGHT_DIRECTION: 'sector-eight-direction',
  RANDOM_MULTI_VERTICAL_FALL_REGION: 'random-vertical-fall',
  RANDOM_MULTI_SLOPE_FALL_REGION: 'random-slope-fall',
  DELAYED_RANDOM_MULTI_REGION: 'delayed-random-region',
  DELAYED_MULTI_LINE_REGION: 'delayed-lines',
  DELAYED_MULTI_SECTOR_REGION: 'delayed-sectors',
  DELAYED_PERSISTENT_WALL_REGION: 'persistent-wall',
  LOCK_VERTICAL_FALL: 'locked-vertical-fall',
  CIRCLE_FLY: 'circle-projectile',
});

const orderedStages = ['cast', 'fly', 'explode'];

export function classifyVisual(skill) {
  const stages = orderedStages.filter((stage) => skill.images?.[stage]);
  if (!skill.castable) {
    return { stages, route: 'not-active-cast', stageCoverage: 'not-applicable' };
  }
  if (stages.length === 0) {
    return { stages, route: 'no-source-visual', stageCoverage: 'absent' };
  }
  if (!stages.includes('explode')) {
    return { stages, route: 'unsupported-non-explode', stageCoverage: 'none' };
  }
  if (stages.length > 1) {
    return { stages, route: 'explode-only-partial', stageCoverage: 'partial' };
  }
  return { stages, route: 'explode-only-complete', stageCoverage: 'complete' };
}

export function classifySkill(skill) {
  const behavior = behaviorRoutes[skill.func_name];
  const visual = classifyVisual(skill);
  return {
    id: skill.id,
    name: skill.name,
    profession: skill.profession,
    school: skill.school ?? '',
    funcName: skill.func_name,
    behavior: behavior?.behavior ?? 'unknown',
    testTemplate: behavior?.template ?? 'unclassified',
    castable: Boolean(skill.castable),
    target: skill.target,
    geometry: geometryRoutes[skill.move_type] ?? 'unknown',
    moveType: skill.move_type,
    stages: visual.stages,
    visualRoute: visual.route,
    stageCoverage: visual.stageCoverage,
    iconStatus: skill.icon?.status ?? 'missing',
    levelCount: skill.levels?.length ?? 0,
    damageHits: skill.damage_hits ?? 0,
    damageCap: skill.damage_cap ?? 0,
    phase3Coverage: skill.id === '道家/符术/001' ? 'explode-only-vertical-slice' : 'not-tested',
  };
}

export function requiredContracts(row) {
  if (!row.castable) {
    return row.behavior === 'passive'
      ? ['not-castable', 'learn-and-upgrade', 'passive-state-projection']
      : ['not-castable', 'operation-specific-entry', 'resource-and-result-state'];
  }
  const common = [
    'cast-acceptance', 'resource-cost', 'cooldown', 'target-validation',
    'server-effect', 'client-event-apply', 'available-vfx-stages', 'asset-resolution',
  ];
  const specialized = {
    damage: ['damage-channels', 'hit-count', 'target-life-transition'],
    debuff: ['target-debuff-timer', 'debuff-expiry'],
    buff: ['caster-buff-timer', 'buff-expiry'],
    recovery: ['resource-recovery', 'maximum-clamp'],
    reflect: ['reflect-timer', 'reflected-damage'],
    immunity: ['immunity-timer', 'blocked-effect'],
    revive: ['dead-target-required', 'target-revived'],
    'element-transform': ['element-transition', 'element-restoration'],
    'weapon-enchant': ['weapon-effect-attached', 'append-expiry'],
    summon: ['summon-created', 'summon-owner', 'summon-expiry'],
    'pet-capture': ['capturable-target-required', 'pet-created'],
  }[row.behavior] ?? ['unclassified-behavior'];
  return [...common, ...specialized, `geometry:${row.geometry}`];
}

export function summarize(rows) {
  const countBy = (key) => Object.fromEntries([...new Set(rows.map((row) => row[key]))]
    .sort().map((value) => [value, rows.filter((row) => row[key] === value).length]));
  return {
    total: rows.length,
    active: rows.filter((row) => row.castable).length,
    passive: rows.filter((row) => row.behavior === 'passive').length,
    lifeOperation: rows.filter((row) => row.behavior === 'life-operation').length,
    behavior: countBy('behavior'),
    geometry: countBy('geometry'),
    visualRoute: countBy('visualRoute'),
    stageCoverage: countBy('stageCoverage'),
    phase3Tested: rows.filter((row) => row.phase3Coverage !== 'not-tested').length,
    unknownBehavior: rows.filter((row) => row.behavior === 'unknown').length,
    unknownGeometry: rows.filter((row) => row.geometry === 'unknown').length,
  };
}
