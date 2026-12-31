import { afterAll, beforeAll, describe, expect, it } from 'vitest';
import { MobileDeviceHarness } from './harness';

/** One recipe of every life skill that makes something: operation, name, product, materials, file of the skill. */
const RECIPES: [number, string, string, Record<string, number>, string][] = [
  [0, '造帽子', '迎风头盔', { 孔雀石: 2, 微光珍珠: 1, 棉布: 1, 棉线: 1 }, '头戴'],
  [1, '造护腕', '暗光护腕', { 孔雀石: 2, 微光珍珠: 1, 蚕丝: 1, 棉布: 1 }, '腕戴'],
  [2, '造衣物', '古铜甲', { 棉布: 3, 兔毛: 3 }, '身穿'],
  [3, '制造鞋', '急速靴', { 葛布: 1, 野鸡羽: 2, 骨片: 1, 棉线: 1 }, '脚穿'],
  [4, '造武器', '金鳞刀', { 火石: 3, 木炭: 3, 孔雀石: 1, 兔毛: 2 }, '武器'],
  [5, '烹饪', '馒头', { 面粉: 2, 生姜: 1 }, '烹饪'],
  [6, '酿酒', '二锅头', { 大米: 2, 井水: 1 }, '酿酒'],
  [8, '炼丹', '坤灵丹', { 硝石: 1, 硫磺: 2, 铅石: 1 }, '炼丹'],
];
const NEEDED: Record<string, number> = {};
for (const [, , , materials] of RECIPES) {
  for (const [name, count] of Object.entries(materials)) NEEDED[name] = (NEEDED[name] ?? 0) + count;
}
const OP = { refine: 14, revive: 16, tame: 17 };
/** The pet that is with the hero, dead at first. */
const PET = 'craft.put_worn.9';

const WORLD = {
  format: 'xlqy-test-world',
  id: 'mobile/life-skills-and-pets',
  random_seed: 260825,
  clock: { kind: 'system' },
  accounts: [
    {
      id: 'life-skills-account',
      password: { kind: 'test-default' },
      characters: [
        {
          id: 'life-skills-player',
          name: '百工学徒丙',
          archetype: 'fresh-character',
          profession: 'buddhist',
          gender: 'male',
          level: 100,
          ascension: 3,
          numen: 300000,
          attributes: { strength: 500, celerity: 500, body: 500, soul: 500 },
          currencies: { gold: 10000000 },
          location: { map: '杭州城', x: 8142, y: 7777 },
          pools: { pet_life: 0 },
          equipment: [{ slot: 'pet', item: '雪刃虎', item_class: 1, quality: 0, pet_level: 80, pet_faith: 40 }],
          bag: [
            { slot: 0, item: '青锋剑', item_class: 1, quality: 1 },
            ...Object.entries(NEEDED).map(([item, quantity], k) => ({ slot: k + 1, item, quantity })),
          ],
          skills: RECIPES.map(([, , , , file]) => ({ skill: `生活/${file}`, level: 1 })),
        },
      ],
    },
  ],
  guilds: [],
};

describe('25 · every life skill makes its goods; 炼化, 复活 and 驯化', () => {
  const harness = new MobileDeviceHarness();
  const craft = async () => (await harness.snap())?.craft;
  const inBox = async (name: string) =>
    (((await craft())?.slots ?? []) as any[]).find((item) => item.name === name);
  const inBag = async (name: string) =>
    (((await harness.snap())?.bag?.items ?? []) as any[]).filter((item) => item.name === name);

  const choose = async (op: number) => {
    await harness.tapHud(`craft.op.${op}`);
    await harness.waitUntil(async () => ((await craft())?.selectedOp === op ? true : null), 5_000, `operation ${op}`);
  };
  const start = async (label: string) => {
    await harness.waitUntil(async () => ((await craft())?.blocked ? null : true), 5_000, `${label}: 开始 is on`);
    await harness.tapHud('craft.start');
    await harness.tapHud('prompt.confirm');
  };
  /** Put one item in, start, and wait until it is as it should be. */
  const work = async (op: number, put: string, name: string, done: (item: any) => boolean) => {
    await choose(op);
    await harness.tapHud(put);
    await harness.waitUntil(async () => (await inBox(name)) ?? null, 5_000, `${name} in the box`);
    await start(name);
    return harness.waitUntil(
      async () => {
        const item = await inBox(name);
        return !(await craft())?.running && item && done(item) ? item : null;
      },
      12_000,
      `operation ${op} done on ${name}`,
    );
  };
  const takeBack = async () => {
    await harness.tapHud('craft.return_all');
    await harness.waitUntil(async () => ((await craft())?.slots.length === 0 ? true : null), 5_000, 'the box is empty');
  };

  beforeAll(async () => {
    await harness.start({ worldJson: WORLD, recordSlug: 'e2e_25_life_skills_and_pets' });
    await harness.launchApp({ clearData: true });
    await harness.loginExisting({ account: 'life-skills-account' });
    await harness.tapHud('menu.more');
    await harness.tapHud('more.craft');
    await harness.waitForHud('sheet.craft', 10_000);
    await harness.tapHud('sheet.craft.tab.make');
  });

  afterAll(async () => {
    await harness.stop();
  });

  it.each(RECIPES)('TC-25.%i: %s makes %s and uses its materials', async (op, _skill, product, materials) => {
    // Arrange
    await choose(op);
    const recipe = await harness.waitUntil(
      async () => (((await craft())?.recipes ?? []) as any[]).find((row) => row.outName === product) ?? null,
      6_000,
      `${product} listed`,
    );
    const count = async (name: string) => (await inBag(name)).reduce((sum, item) => sum + item.qty, 0);
    const before = Object.fromEntries(await Promise.all(Object.keys(materials).map(async (name) => [name, await count(name)])));

    // Act
    await harness.tapHud(`craft.recipe.${recipe.idx}`);
    await harness.waitUntil(
      async () => ((await craft())?.selectedRecipe === recipe.idx ? true : null),
      5_000,
      `${product} chosen`,
    );
    await start(product);

    // Assert
    // Food, wine and pills come into the bag, the rest into the box.
    await harness.waitUntil(
      async () => (await inBox(product)) ?? (await inBag(product))[0] ?? null,
      12_000,
      `${product} made`,
    );
    await takeBack();
    expect(await inBag(product)).not.toHaveLength(0);
    for (const [name, needed] of Object.entries(materials)) {
      expect(await count(name), name).toBe(before[name] - needed);
    }
  });

  it('TC-25.10: 炼化 is closed in 3.0 and says so', async () => {
    // Arrange
    await choose(OP.refine);
    await harness.tapHud('craft.put.0');
    await harness.waitUntil(async () => (await inBox('青锋剑')) ?? null, 5_000, 'the blade in the box');
    const { gold } = (await harness.snap()).hero;

    // Act
    await harness.tapHud('craft.start');

    // Assert
    await harness.waitForHud('prompt.confirm', 5_000);
    expect((await harness.snap()).prompt.msg).toContain('已关闭炼化');
    await harness.tapHud('prompt.confirm');
    await takeBack();
    expect((await inBag('青锋剑'))[0].quality).toBe(1);
    expect((await harness.snap()).hero.gold).toBe(gold);
  });

  it('TC-25.11: 复活 brings a dead pet back', async () => {
    // Act
    await work(OP.revive, PET, '雪刃虎', (item) => item.petLife > 0);

    // Assert
    expect((await craft()).result.ok).toBe(true);
    await takeBack();
  });

  it('TC-25.12: 驯化 raises the loyalty of a pet by one', async () => {
    // Act
    await work(OP.tame, PET, '雪刃虎', (item) => JSON.stringify(item.hint ?? []).includes('41'));

    // Assert
    expect((await craft()).result.ok).toBe(true);
    await takeBack();
  });

  it('TC-25.13: 升华 is no longer offered', async () => {
    // Act
    const { operations } = await craft();

    // Assert
    expect(operations.map((op: { action: number }) => op.action)).not.toContain(15);
    harness.assertNoJsExceptions();
  });
});
