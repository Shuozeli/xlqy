import { afterAll, beforeAll, describe, expect, it } from 'vitest';
import { MobileDeviceHarness } from './harness';

// 工坊 → 制造, far from 欧冶子: the operations on one item, with real taps.
const WORLD = {
  format: 'xlqy-test-world',
  id: 'mobile/life-skill-item-operations',
  random_seed: 260816,
  clock: { kind: 'system' },
  accounts: [
    {
      id: 'item-operations-account',
      password: { kind: 'test-default' },
      characters: [
        {
          id: 'item-operations-player',
          name: '百工试手乙',
          archetype: 'fresh-character',
          profession: 'buddhist',
          gender: 'male',
          level: 100,
          ascension: 3,
          numen: 300000,
          attributes: { strength: 500, celerity: 500, body: 500, soul: 500 },
          currencies: { gold: 10000000 },
          location: { map: '杭州城', x: 8142, y: 7777 },
          equipment: [
            { slot: 'weapon', item: '霜冥刃', item_class: 1, quality: 1, identified: true, wear: 10 },
          ],
          bag: [
            { slot: 0, item: '青锋剑', item_class: 1, quality: 1, identified: true },
            { slot: 1, item: '虎影刀', item_class: 1, quality: 1, identified: false },
            { slot: 2, item: '金鳞刀', item_class: 0, quality: 0, identified: true },
            { slot: 3, item: '认主符', quantity: 2 },
            { slot: 4, item: '聚灵露', quantity: 3 },
            { slot: 5, item: '铁片', quantity: 3 },
            { slot: 6, item: '铁片', quantity: 2 },
            { slot: 7, item: '兔毛', quantity: 3 },
          ],
        },
      ],
    },
  ],
  guilds: [],
};

const OP = { combine: 9, decompose: 10, purify: 11, bind: 13, repair: 18, identify: 19, destroy: 20 };
const WEAPON = 7;

describe('08b · Life-skill operations on one item, away from Ouyezi', () => {
  const harness = new MobileDeviceHarness();
  const craft = async () => (await harness.snap())?.craft;
  const inBag = async (name: string) =>
    (((await harness.snap())?.bag?.items ?? []) as any[]).find((item) => item.name === name);
  const inBox = async (name: string) =>
    (((await craft())?.slots ?? []) as any[]).find((item) => item.name === name);

  /** Choose the operation, put the item in, tap 开始, confirm, and wait for what it does. */
  const work = async (op: number, put: string, name: string, done: (item: any) => boolean) => {
    await harness.tapHud(`craft.op.${op}`);
    await harness.waitUntil(
      async () => ((await craft())?.selectedOp === op ? true : null),
      5_000,
      `operation ${op} selected`,
    );
    await harness.tapHud(put);
    await harness.waitUntil(async () => (await inBox(name)) ?? null, 5_000, `${name} in the box`);
    await harness.waitUntil(
      async () => ((await craft())?.blocked ? null : true),
      5_000,
      '开始 is on',
    );
    await harness.tapHud('craft.start');
    await harness.tapHud('prompt.confirm');
    await harness.waitUntil(
      async () => {
        const now = await craft();
        return !now?.running && done(await inBox(name)) ? true : null;
      },
      12_000,
      `operation ${op} finished on ${name}`,
    );
  };

  const worn = async (name: string) =>
    (((await harness.snap())?.equip ?? []) as any[]).find((slot) => slot.item?.name === name);

  /** 全部取回, then the item where it came from. */
  const takeBack = async (name: string, home: (name: string) => Promise<any>) => {
    await harness.tapHud('craft.return_all');
    return harness.waitUntil(
      async () => ((await craft())?.slots.length === 0 ? ((await home(name)) ?? null) : null),
      5_000,
      `${name} given back`,
    );
  };

  beforeAll(async () => {
    await harness.start({ worldJson: WORLD, recordSlug: 'e2e_08b_life_skill_item_operations' });
    await harness.launchApp({ clearData: true });
    await harness.loginExisting({ account: 'item-operations-account' });
    await harness.tapHud('menu.more');
    await harness.tapHud('more.craft');
    await harness.waitForHud('sheet.craft', 10_000);
  });

  afterAll(async () => {
    await harness.stop();
  });

  it('TC-08.11: 强化 explains that it needs 欧冶子 instead of acting on the item', async () => {
    // Act
    await harness.tapHud('sheet.craft.tab.enhance');

    // Assert
    await harness.waitForHud('craft.far', 5_000);
    const hud = await harness.hudMap();
    expect(hud['craft.go_ouyezi']).toBeDefined();
    expect(hud['craft.enhance_btn']).toBeUndefined();
  });

  it('TC-08.12: an empty box turns 开始 off and says why', async () => {
    // Act
    await harness.tapHud('sheet.craft.tab.craft');
    await harness.tapHud(`craft.op.${OP.destroy}`);

    // Assert
    await harness.waitUntil(
      async () => ((await craft())?.blocked === '请先放入物品' ? true : null),
      5_000,
      'the reason is shown',
    );
    await harness.waitForHud('craft.blocked', 5_000);
  });

  it('TC-08.13: 销毁 removes the item for good', async () => {
    // Act
    await work(OP.destroy, 'craft.put.2', '金鳞刀', (item) => item === undefined);

    // Assert
    expect((await craft()).result.ok).toBe(true);
    expect(await inBag('金鳞刀')).toBeUndefined();
  });

  it('TC-08.14: 鉴定 identifies the item and 全部取回 gives it back', async () => {
    // Act
    await work(OP.identify, 'craft.put.1', '虎影刀', (item) => item?.unidentified === false);
    const back = await takeBack('虎影刀', inBag);

    // Assert
    expect(back.unidentified).toBe(false);
  });

  it('TC-08.15: 认主 binds the item and uses one 认主符', async () => {
    // Act
    await work(OP.bind, 'craft.put.0', '青锋剑', (item) => item?.bound === true);
    const back = await takeBack('青锋剑', inBag);

    // Assert
    expect(back.bound).toBe(true);
    expect((await inBag('认主符')).qty).toBe(1);
  });

  it('TC-08.16: 修理 takes the worn weapon and it is worn again after', async () => {
    // Act
    await work(OP.repair, `craft.put_worn.${WEAPON}`, '霜冥刃', (item) => item !== undefined && item.wear === item.wearMax);
    const back = await takeBack('霜冥刃', worn);

    // Assert
    expect(back.slotIdx).toBe(WEAPON);
    expect(back.item.wear).toBe(back.item.wearMax);
  });

  it('TC-08.17: 分解 turns a blade into a material', async () => {
    // Arrange
    const blade = await inBag('虎影刀');

    // Act
    await work(OP.decompose, `craft.put.${blade.slot}`, '虎影刀', (item) => item === undefined);

    // Assert
    const { result, slots } = await craft();
    expect(result.ok).toBe(true);
    expect(slots).toHaveLength(1);
    await takeBack(slots[0].name, inBag);
    expect(await inBag('虎影刀')).toBeUndefined();
  });

  it('TC-08.18: 精炼 makes one better piece out of three', async () => {
    // Arrange
    const before = await inBag('兔毛');

    // Act
    await work(OP.purify, `craft.put.${before.slot}`, '兔毛', (item) => item?.quality === 1);
    const back = await takeBack('兔毛', inBag);

    // Assert
    expect(back).toMatchObject({ qty: 1, quality: 1 });
  });

  it('TC-08.19: 合成 gathers its material from two stacks', async () => {
    // Arrange
    await harness.tapHud(`craft.op.${OP.combine}`);
    const recipe = await harness.waitUntil(
      async () =>
        (((await craft())?.recipes ?? []) as any[]).find((row) => row.outName === '钢质铁片') ?? null,
      5_000,
      '钢质铁片 listed',
    );
    await harness.tapHud(`craft.recipe.${recipe.idx}`);
    await harness.waitUntil(
      async () => {
        const now = await craft();
        return now?.selectedRecipe === recipe.idx && !now.blocked ? true : null;
      },
      5_000,
      '钢质铁片 can be made',
    );

    // Act
    await harness.tapHud('craft.start');
    await harness.tapHud('prompt.confirm');

    // Assert
    await harness.waitUntil(async () => (await inBox('钢质铁片')) ?? null, 12_000, '钢质铁片 made');
    expect(await inBag('铁片')).toBeUndefined();
    expect(await inBag('聚灵露')).toBeUndefined();
  });

  it('TC-08.20: leaving the sheet empties the box into the bag', async () => {
    // Act
    await harness.tapHud('sheet.craft.close');

    // Assert
    await harness.waitUntil(async () => (await inBag('钢质铁片')) ?? null, 8_000, 'product in the bag');
    expect((await craft())?.slots ?? []).toHaveLength(0);
  });

  it('TC-08.21: 一键移回背包 clears a box that 镶嵌 cannot use', async () => {
    // Arrange
    await harness.tapHud('menu.more');
    await harness.tapHud('more.craft');
    await harness.tapHud('sheet.craft.tab.craft');
    await harness.tapHud(`craft.op.${OP.destroy}`);
    await harness.tapHud(`craft.put.${(await inBag('兔毛')).slot}`);
    await harness.waitUntil(async () => (await inBox('兔毛')) ?? null, 5_000, '兔毛 in the box');
    await harness.tapHud('sheet.craft.tab.inlay');

    // Act
    await harness.tapHud('craft.clear_box');

    // Assert
    await harness.waitUntil(async () => (await inBag('兔毛')) ?? null, 5_000, '兔毛 given back');
    await harness.waitForHud('craft.inlay.owned_only', 5_000);
  });

  it('TC-08.22: 说明 opens over the page and closes again', async () => {
    // Act
    await harness.tapHud('craft.help');
    await harness.waitForHud('craft.help.title', 5_000);
    await harness.tapHud('craft.help');

    // Assert
    await harness.waitForHud('craft.inlay.owned_only', 5_000);
    expect((await harness.hudMap())['craft.help.title']).toBeUndefined();
  });

  it('TC-08.23: 仅看我有宝石的 hides every attribute without a gem', async () => {
    // Arrange
    const label = '背包暂无对应属性宝石，可点「去获取」刷日常和宝箱';

    // Act
    await harness.tapHud('craft.inlay.owned_only');

    // Assert
    await harness.waitForHud('craft.inlay.none', 5_000);
    expect((await harness.hudTexts())['craft.inlay.none']).toBe(label);
  });

  it('TC-08.24: 去获取 leads to the activity page that gives the gems', async () => {
    // Act
    await harness.tapHud('craft.source.inlay');

    // Assert
    await harness.waitForHud('sheet.activity', 8_000);
    harness.assertNoJsExceptions();
  });
});
