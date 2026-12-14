import { readdir, readFile } from 'node:fs/promises';
import { join } from 'node:path';

export const AFK_COMBAT_MONSTERS = Object.freeze([
  Object.freeze({ map: '试炼幻境', names: Object.freeze([
    '凌波仙子', '守护兽', '幻翼', '树灵', '玄冰熊', '玄灵兽', '百华仙子', '神犬', '紫薇仙子',
  ]) }),
  Object.freeze({ map: '七星洞二层', names: Object.freeze([
    '冥毒魅儿', '冰之守护', '幽冥火蟾精', '暗翼蝠王', '火之守护', '雷之守护', '魔龙蜕',
  ]) }),
  Object.freeze({ map: '花雨洞二层', names: Object.freeze([
    '媚影狐妖', '牛头卫士', '羊头卫士', '骷髅武士',
  ]) }),
]);

export const AFK_PROFESSIONS = Object.freeze(['道家', '儒家', '释家']);
export const OFFENSIVE_FUNCTIONS = Object.freeze(['ATTACK', 'LOWER', 'CATCH']);

// 移动 18-21 scatter six areas at random around the target (KmMagicList
// OnRegion*Random). With a small range all six can land beside it: about 6% of
// 灭魔神雷 casts at level 1, in the original too. One cast that hits nothing is
// therefore not a failure; this many in a row is (under one in 10,000).
export const RANDOM_AREA_CASTS = 4;
const RANDOM_AREA_MOVES = Object.freeze([18, 19, 20, 21]);

export function castsAllowed(skill) {
  return RANDOM_AREA_MOVES.includes(skill.moveCode) ? RANDOM_AREA_CASTS : 1;
}

export async function loadOffensiveSkillMatrix(dataRoot) {
  const skills = [];
  for (const profession of AFK_PROFESSIONS) {
    const directory = join(dataRoot, 'skills', profession);
    for (const filename of (await readdir(directory)).filter((name) => name.endsWith('.json')).sort()) {
      const declaration = JSON.parse(await readFile(join(directory, filename), 'utf8'));
      if (!OFFENSIVE_FUNCTIONS.includes(declaration.func_name)) continue;
      skills.push(Object.freeze({
        id: declaration.id,
        name: declaration.name,
        profession: declaration.profession,
        school: declaration.school,
        function: declaration.func_name,
        maximumLevel: declaration.max_level,
        damageCap: declaration.damage_cap,
        target: declaration.target,
        moveCode: declaration.move_code,
      }));
    }
  }
  return Object.freeze(skills.sort((left, right) => left.id.localeCompare(right.id)));
}

export function buildAfkCombatMatrix(skills) {
  const monsters = AFK_COMBAT_MONSTERS.flatMap(({ map, names }) => names.map((name) => ({ map, name })));
  return Object.freeze(skills.map((skill, index) => Object.freeze({
    id: `${skill.id}@${monsters[index % monsters.length].map}/${monsters[index % monsters.length].name}`,
    skill,
    monster: Object.freeze(monsters[index % monsters.length]),
  })));
}

export const PET_COMBAT_CASES = Object.freeze([
  Object.freeze({ id: 'pet-attacks-enemy', actorKind: 'pet', targetKind: 'enemy', requireTargetLifeDecrease: true }),
  Object.freeze({ id: 'enemy-damages-pet', actorKind: 'enemy', targetKind: 'pet', requireDurablePetLifeDecrease: true }),
]);
