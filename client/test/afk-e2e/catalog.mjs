export const AFK_MAP_FIXTURES = Object.freeze([
  Object.freeze({
    map: '试炼幻境', account: 'afk-trial-account', character: '试炼挂机甲',
    sourceTarget: '神犬', sourcePosition: Object.freeze([10_144, 2_160]),
  }),
  Object.freeze({
    map: '七星洞二层', account: 'afk-qixing-account', character: '七星挂机甲',
    sourceTarget: '暗翼蝠王', sourcePosition: Object.freeze([11_488, 6_576]),
  }),
  Object.freeze({
    map: '花雨洞二层', account: 'afk-huayu-account', character: '花雨挂机甲',
    sourceTarget: '羊头卫士', sourcePosition: Object.freeze([4_128, 6_832]),
  }),
]);

export const TRIAL_REALM_SMOKE = Object.freeze({
  id: 'three-ascension-trial-realm-smoke',
  title: '三飞试炼幻境白怪挂机冒烟',
  fixture: Object.freeze({
    account: 'afk-trial-account',
    character: '试炼挂机甲',
  }),
  prerequisites: Object.freeze({
    map: '试炼幻境',
    minimumLevel: 90,
    minimumAscension: 3,
  }),
  assistant: Object.freeze({
    activities: Object.freeze(['combat', 'pickup']),
    escape: false,
    combatTargets: Object.freeze(['神犬']),
    attackSkills: Object.freeze([
      Object.freeze({ skillId: '道家/符术/001', minimumIntervalMs: 3_000 }),
    ]),
  }),
  run: Object.freeze({
    stepMilliseconds: 100,
    // The assistant shows its kill count once a minute (statistics.rs), so a
    // kill in the second minute is only seen at the end of it.
    maximumSimulatedMilliseconds: 180_000,
    reconnectAfterStop: true,
  }),
  expected: Object.freeze({
    minimumKills: 1,
    // 三飞 90 is the source class cap, so AddExp(1000) executes but does not
    // accumulate. The source death-script VM has a separate exact assertion.
    minimumExperienceDelta: 0,
    minimumNumenDelta: 2,
    requiredTargetNames: Object.freeze(['神犬']),
    requireAssistantMotion: true,
    requireSkillPresentation: true,
    requireReleasedSkill: true,
  }),
});

export const AFK_SCENARIOS = Object.freeze([TRIAL_REALM_SMOKE]);

export function scenarioById(id) {
  const scenario = AFK_SCENARIOS.find((candidate) => candidate.id === id);
  if (!scenario) throw new Error(`unknown AFK scenario: ${id}`);
  return scenario;
}
