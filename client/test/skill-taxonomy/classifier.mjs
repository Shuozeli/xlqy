export const functionFamilies = Object.freeze({
  ATTACK: 'damage',
  ENHANCE: 'enhance',
  BASIC: 'passive',
  LIVE: 'life-operation',
  LOWER: 'debuff',
  RECOVER: 'recovery',
  REBOUND: 'rebound',
  SUMMON: 'summon',
  IMMUNITY: 'immunity',
  TURN: 'element-transform',
  APPEND: 'weapon-enchant',
  RELIVE: 'revive',
  CATCH: 'pet-capture',
});

export const deliveryFamilies = Object.freeze({
  OWNER: 'self-or-recipient',
  SINGLE_TRACE: 'tracking-projectile',
  MULTI_TRACE: 'multi-projectile',
  SINGLE_LOCK: 'locked-target',
  MELEE_LOCK_REGION: 'melee-single',
  FIXED_REGION: 'fixed-area',
  OWNER_REGION_EIGHT_DIRECTION: 'self-radial',
  SINGLE_SECTOR_REGION_EIGHT_DIRECTION: 'forward-sector',
  RANDOM_MULTI_VERTICAL_FALL_REGION: 'random-vertical-fall',
  RANDOM_MULTI_SLOPE_FALL_REGION: 'random-slope-fall',
  DELAYED_RANDOM_MULTI_REGION: 'delayed-random-area',
  DELAYED_MULTI_LINE_REGION: 'delayed-lines',
  DELAYED_MULTI_SECTOR_REGION: 'delayed-sectors',
  DELAYED_PERSISTENT_WALL_REGION: 'persistent-wall',
  LOCK_VERTICAL_FALL: 'locked-vertical-fall',
  CIRCLE_FLY: 'circling-projectiles',
});

const activeFunctions = new Set([
  'ATTACK', 'ENHANCE', 'LOWER', 'RECOVER', 'REBOUND', 'SUMMON',
  'IMMUNITY', 'TURN', 'APPEND', 'RELIVE', 'CATCH',
]);

const valuesAcrossLevels = (skill, field) => {
  const values = new Map();
  for (const level of skill.levels ?? []) {
    for (const [key, value] of Object.entries(level[field] ?? {})) {
      if (Number(value) !== 0) values.set(key, Number(value));
    }
  }
  return values;
};

const addSignedEffect = (atoms, key, value, funcName) => {
  const positive = value > 0;
  const routes = {
    accuracy: positive ? 'accuracy-up' : 'accuracy-down',
    dodge: positive ? 'dodge-up' : 'dodge-down',
    speed: positive ? 'move-speed-up' : 'slow',
    fixup: funcName === 'IMMUNITY' ? 'root-immunity'
      : positive ? 'root' : 'root-duration-reduction',
    faint: funcName === 'IMMUNITY' ? 'stun-immunity'
      : positive ? 'stun' : 'stun-duration-reduction',
    super: 'critical-chance-up',
    cool: 'cooldown-reset',
    next_cool: 'next-cooldown-free',
    no_expend: 'no-resource-cost',
    hide: 'stealth',
    find_hide: 'stealth-detection',
    suck: 'damage-shield',
    mana_life: 'mana-absorbs-life-damage',
    thew_life: 'stamina-absorbs-life-damage',
    summon_life: 'summon-sacrifice-heal',
    trans_life: 'life-transfer',
    unchain: 'cleanse-control',
    random: 'random-relocation',
    move: 'relocation',
    attack_wu: 'attack-element-transform',
    defend_wu: 'defence-element-transform',
  };
  atoms.add(routes[key] ?? `source-effect:${key}`);
};

const addStructuredValues = (atoms, skill) => {
  const attacks = valuesAcrossLevels(skill, 'attack');
  const defences = valuesAcrossLevels(skill, 'defend');
  const bonuses = valuesAcrossLevels(skill, 'stat_bonus');
  const effects = valuesAcrossLevels(skill, 'effects');

  for (const channel of attacks.keys()) {
    if (skill.func_name === 'ATTACK') atoms.add(`damage:${channel}`);
    else if (skill.func_name === 'LOWER') atoms.add(`attack-down:${channel}`);
    else if (skill.func_name === 'REBOUND') atoms.add(`reflect:${channel}`);
    else if (skill.func_name === 'IMMUNITY') atoms.add(`damage-immunity:${channel}`);
    else atoms.add(`attack-up:${channel}`);
  }
  for (const channel of defences.keys()) {
    atoms.add(skill.func_name === 'LOWER' ? `defence-down:${channel}` : `defence-up:${channel}`);
  }
  for (const resource of bonuses.keys()) {
    const normalized = resource.replace(/^bonus_/, '');
    if (skill.func_name === 'RECOVER') atoms.add(`restore:${normalized}`);
    else if (skill.func_name === 'REBOUND') atoms.add(`damage-convert:${normalized}`);
    else if (skill.func_name === 'LOWER') atoms.add(`${normalized}-down`);
    else atoms.add(`maximum-up:${normalized}`);
  }
  for (const [key, value] of effects) addSignedEffect(atoms, key, value, skill.func_name);
};

export function semanticAtoms(skill) {
  const atoms = new Set();
  const base = {
    ATTACK: 'damage', ENHANCE: 'timed-buff', BASIC: 'passive-bonus',
    LIVE: 'life-operation', LOWER: 'timed-debuff', RECOVER: 'recovery',
    REBOUND: 'damage-response', SUMMON: 'summon-companion',
    IMMUNITY: 'immunity', TURN: 'element-transform',
    APPEND: 'weapon-enchant', RELIVE: 'revive-dead-ally',
    CATCH: 'capture-pet',
  }[skill.func_name];
  if (base) atoms.add(base);
  addStructuredValues(atoms, skill);
  return [...atoms].sort();
}

export function roleTags(skill, atoms = semanticAtoms(skill)) {
  const roles = new Set();
  const has = (prefix) => atoms.some((atom) => atom === prefix || atom.startsWith(`${prefix}:`));
  if (has('damage')) roles.add('damage');
  if (atoms.some((atom) => ['slow', 'root', 'stun'].includes(atom))) roles.add('control');
  if (skill.func_name === 'LOWER') roles.add('debuff');
  if (['ENHANCE', 'APPEND', 'TURN'].includes(skill.func_name)) roles.add('buff');
  if (skill.func_name === 'RECOVER' || atoms.some((atom) => atom.startsWith('restore:'))) roles.add('healing/resource');
  if (['REBOUND', 'IMMUNITY'].includes(skill.func_name)
    || atoms.some((atom) => atom.includes('shield') || atom.startsWith('defence-up:'))) roles.add('defence');
  if (skill.func_name === 'RELIVE') roles.add('revive');
  if (skill.func_name === 'SUMMON') roles.add('summon');
  if (skill.func_name === 'BASIC') roles.add('passive');
  if (['LIVE', 'CATCH'].includes(skill.func_name)) roles.add('life');
  if (atoms.some((atom) => atom.includes('relocation') || atom === 'move-speed-up')) roles.add('mobility');
  if (atoms.some((atom) => ['cooldown-reset', 'no-resource-cost', 'stealth',
    'stealth-detection', 'cleanse-control'].includes(atom))) roles.add('utility');
  return [...roles].sort();
}

export function requiredSemanticContracts(row) {
  const contracts = new Set([
    'catalogue-decodes',
    row.castable ? 'cast-validation' : 'active-cast-rejected',
  ]);
  if (row.castable) {
    contracts.add('resource-cost');
    contracts.add('cooldown');
    contracts.add('target-validation');
    contracts.add(`delivery:${row.delivery}`);
    contracts.add('typed-presentation-lifecycle');
  }
  for (const atom of row.atoms) contracts.add(`outcome:${atom}`);
  if (row.visualStages.length > 0) contracts.add('declared-vfx-stages');
  return [...contracts];
}

export function classifySkill(skill) {
  const atoms = semanticAtoms(skill);
  const visualStages = ['cast', 'fly', 'explode'].filter((stage) => skill.images?.[stage]);
  const row = {
    id: skill.id,
    name: skill.name,
    description: skill.description,
    profession: skill.profession,
    school: skill.school ?? '',
    funcName: skill.func_name,
    functionFamily: functionFamilies[skill.func_name] ?? 'unknown',
    castable: activeFunctions.has(skill.func_name),
    target: skill.target,
    moveType: skill.move_type,
    delivery: deliveryFamilies[skill.move_type] ?? 'unknown',
    rangeClass: skill.move_type === 'MELEE_LOCK_REGION' ? 'melee'
      : skill.move_type === 'OWNER' ? 'self-or-recipient' : 'ranged-or-area',
    atoms,
    roles: roleTags(skill, atoms),
    visualStages,
    levelCount: skill.levels?.length ?? 0,
  };
  return { ...row, contracts: requiredSemanticContracts(row) };
}

export function summarize(rows) {
  const countTags = (values) => Object.fromEntries([...new Set(values)].sort()
    .map((value) => [value, values.filter((item) => item === value).length]));
  return {
    total: rows.length,
    active: rows.filter((row) => row.castable).length,
    functionFamilies: countTags(rows.map((row) => row.functionFamily)),
    deliveries: countTags(rows.map((row) => row.delivery)),
    roles: countTags(rows.flatMap((row) => row.roles)),
    atoms: countTags(rows.flatMap((row) => row.atoms)),
    unknownFunctions: rows.filter((row) => row.functionFamily === 'unknown').map((row) => row.id),
    unknownDeliveries: rows.filter((row) => row.delivery === 'unknown').map((row) => row.id),
  };
}
