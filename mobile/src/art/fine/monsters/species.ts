// Monster species by name keywords (first match wins), boss detection and
// the colour palette (name colour words, the sheet's mean colour, species
// defaults).

import { mix, rgb8, shade, type Rgb8, type Rgba } from '../../color';

export type Species =
  | 'canine' | 'feline' | 'bear' | 'hoofed' | 'guard' | 'ape' | 'rabbit' | 'rat'
  | 'bat' | 'bird' | 'butterfly' | 'ant' | 'beetle' | 'bee' | 'scorpion' | 'mantis'
  | 'centipede' | 'spider' | 'snake' | 'dragon' | 'toad' | 'turtle' | 'fish' | 'octopus'
  | 'crab' | 'croc' | 'ghost' | 'skeleton' | 'zombie' | 'treant' | 'flower' | 'vine'
  | 'golem' | 'fairy' | 'bandit' | 'demon' | 'slime' | 'beast';

const MAMMAL = '牛|羊|马|猪|狼|熊|象|鹿|虎|狮|犬|狗|龟|豹';

/** Keyword rules, first match wins. */
export const SPECIES_TABLE: ReadonlyArray<readonly [RegExp, Species]> = [
  [new RegExp(`(${MAMMAL})(头|面)|马面|(${MAMMAL}).*(妖人|魔人|卫|武士|将|兵|战神|首领|怪人|丞相|神$)|[斧刀锤叉].*(牛|羊|猪|熊|象|狼)|(牛|羊|猪|熊|象|狼).*[斧刀锤叉]|象魔`), 'guard'],
  [/女|仙子|魅儿|姬/, 'fairy'],
  [/骷髅|骨|鬼骷/, 'skeleton'],
  [/尸|僵/, 'zombie'],
  [/蝠|蝙/, 'bat'],
  [/鬼|魂|魄|幽灵|无常|魅影|无头/, 'ghost'],
  [/蝶|蛾/, 'butterfly'],
  [/蜂/, 'bee'],
  [/蝎/, 'scorpion'],
  [/螳螂/, 'mantis'],
  [/甲虫|金龟子|独角仙|甲壳|瓢虫/, 'beetle'],
  [/蜈蚣/, 'centipede'],
  [/蚁|虫/, 'ant'],
  [/蛛|寡妇/, 'spider'],
  [/蟹|虾/, 'crab'],
  [/章鱼|八爪鱼/, 'octopus'],
  [/鱼|鲨|鳐|鲤/, 'fish'],
  [/鳄|蜥/, 'croc'],
  [/蛙|蟾|蛤蟆/, 'toad'],
  [/龟|鳖/, 'turtle'],
  [/龙|蛟|螭/, 'dragon'],
  [/蛇|蟒|竹叶青/, 'snake'],
  [/鸟|鹰|雕|鹤|鸦|雀|鸡|凤|鹏|枭|隼|鹦鹉|鸭|雉|翼/, 'bird'],
  [/犬|狗|狼|狐|豺|貂/, 'canine'],
  [/虎|豹|狮|猫/, 'feline'],
  [/熊/, 'bear'],
  [/猪|牛|羊|鹿|象|河马|马|驼/, 'hoofed'],
  [/猴|猿|狒/, 'ape'],
  [/兔/, 'rabbit'],
  [/鼠|刺猬/, 'rat'],
  [/藤/, 'vine'],
  [/花|莲|兰|葵|草|菊/, 'flower'],
  [/树|木|枣|梨/, 'treant'],
  [/盗|匪|响马|僧|巫师|游客|士兵/, 'bandit'],
  [/水灵|水魔|水怪|泥|胶|螺|团/, 'slime'],
  [/石|岩|傀儡|金刚|巨灵|土/, 'golem'],
  [/兽/, 'beast'],
  [/妖|魔|精|怪|兵|卫|将|王|神|煞|守护|仙/, 'demon'],
];

/** The species drawn for a monster name (slime when nothing matches). */
export function monsterSpecies(name: string): Species {
  for (const [re, s] of SPECIES_TABLE) if (re.test(name)) return s;
  return 'slime';
}

/** Boss by flag or title words. */
export function isBoss(name: string, boss: boolean): boolean {
  return boss || /王|霸|魔君|将军/.test(name);
}

export interface Pal {
  base: Rgba;
  belly: Rgba;
  dark: Rgba;
  accent: Rgba;
  eye: Rgba;
  horn: Rgba;
}

const WORDS: ReadonlyArray<readonly [RegExp, Rgba]> = [
  [/红|赤|血|火|炎|焰|炽/, [0.78, 0.2, 0.15, 1]],
  [/蓝|冰/, [0.26, 0.45, 0.86, 1]],
  [/绿|碧|翠|竹/, [0.3, 0.62, 0.28, 1]],
  [/青/, [0.2, 0.56, 0.58, 1]],
  [/黄/, [0.88, 0.7, 0.24, 1]],
  [/金/, [0.9, 0.7, 0.26, 1]],
  [/白|雪|玉/, [0.9, 0.9, 0.87, 1]],
  [/银/, [0.76, 0.8, 0.86, 1]],
  [/黑|暗|玄|冥|影|幽/, [0.22, 0.19, 0.26, 1]],
  [/紫/, [0.52, 0.3, 0.7, 1]],
  [/灰/, [0.55, 0.55, 0.56, 1]],
];

const DEFAULT: Partial<Record<Species, Rgba>> = {
  canine: [0.6, 0.5, 0.4, 1], feline: [0.86, 0.56, 0.22, 1], bear: [0.42, 0.29, 0.2, 1],
  hoofed: [0.55, 0.4, 0.3, 1], guard: [0.52, 0.42, 0.36, 1], ape: [0.55, 0.4, 0.28, 1],
  rabbit: [0.86, 0.82, 0.76, 1], rat: [0.5, 0.45, 0.42, 1], bat: [0.34, 0.27, 0.36, 1],
  bird: [0.55, 0.42, 0.3, 1], butterfly: [0.9, 0.55, 0.2, 1], ant: [0.32, 0.22, 0.18, 1],
  beetle: [0.2, 0.42, 0.34, 1], bee: [0.92, 0.72, 0.18, 1], scorpion: [0.5, 0.32, 0.18, 1],
  mantis: [0.4, 0.7, 0.3, 1], centipede: [0.55, 0.2, 0.15, 1], spider: [0.25, 0.2, 0.24, 1],
  snake: [0.36, 0.55, 0.26, 1], dragon: [0.22, 0.5, 0.48, 1], toad: [0.42, 0.52, 0.26, 1],
  turtle: [0.36, 0.5, 0.32, 1], fish: [0.36, 0.56, 0.72, 1], octopus: [0.74, 0.36, 0.4, 1],
  crab: [0.82, 0.36, 0.2, 1], croc: [0.36, 0.45, 0.28, 1], ghost: [0.62, 0.78, 0.9, 1],
  skeleton: [0.88, 0.85, 0.76, 1], zombie: [0.5, 0.6, 0.44, 1], treant: [0.45, 0.33, 0.22, 1],
  flower: [0.86, 0.36, 0.52, 1], vine: [0.32, 0.5, 0.24, 1], golem: [0.56, 0.54, 0.5, 1],
  fairy: [0.85, 0.55, 0.62, 1], bandit: [0.46, 0.36, 0.3, 1], demon: [0.6, 0.3, 0.3, 1],
  slime: [0.36, 0.7, 0.55, 1], beast: [0.48, 0.45, 0.52, 1],
};

const EYES: Partial<Record<Species, Rgba>> = {
  ghost: [0.55, 0.95, 1, 1], skeleton: [1, 0.35, 0.2, 1], zombie: [0.9, 0.95, 0.4, 1],
  demon: [1, 0.3, 0.15, 1], golem: [0.4, 0.9, 1, 1], spider: [0.9, 0.15, 0.15, 1],
  dragon: [1, 0.82, 0.2, 1], snake: [0.95, 0.8, 0.15, 1], bat: [1, 0.3, 0.25, 1],
};

/** The colour word of a name, if any. */
export function colourWord(name: string): Rgba | null {
  let best: Rgba | null = null;
  let at = Infinity;
  for (const [re, c] of WORDS) {
    const m = re.exec(name);
    if (m && m.index < at) {
      at = m.index;
      best = c;
    }
  }
  return best;
}

/** The palette: colour word, then sheet colour hint, then species default. */
export function paletteOf(species: Species, name: string, color?: Rgb8): Pal {
  let base = DEFAULT[species] ?? [0.5, 0.5, 0.5, 1];
  const word = colourWord(name);
  if (word) base = mix(base, word, 0.8);
  if (color) base = mix(base, rgb8(color), word ? 0.15 : 0.5);
  const lum = base[0] * 0.3 + base[1] * 0.55 + base[2] * 0.15;
  const accent: Rgba = /花|彩|锦|三色/.test(name)
    ? [0.95, 0.35, 0.55, 1]
    : mix([1 - base[0] * 0.6, 0.5 + base[1] * 0.3, 0.4 + base[2] * 0.5, 1], [0.95, 0.75, 0.3, 1], 0.5);
  return {
    base,
    belly: mix(base, [0.98, 0.93, 0.82, 1], lum < 0.35 ? 0.25 : 0.45),
    dark: shade(base, 0.55),
    accent,
    eye: EYES[species] ?? (/魔|妖|血|幽|冥/.test(name) ? [1, 0.35, 0.2, 1] : [1, 0.78, 0.25, 1]),
    horn: /金/.test(name) ? [0.95, 0.78, 0.35, 1] : [0.9, 0.86, 0.74, 1],
  };
}
