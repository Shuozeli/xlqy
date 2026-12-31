import { afterAll, beforeAll, describe, expect, it } from 'vitest';
import { MobileDeviceHarness, sleep, v3Key, v3Record, v3Text } from './harness';

const SUITE_08_WORLD = {
  format: 'xlqy-test-world',
  id: 'mobile/workshop-v3-recycle-craft',
  random_seed: 260808,
  clock: { kind: 'system' },
  accounts: [
    {
      id: 'workshop-account',
      password: { kind: 'test-default' },
      characters: [
        {
          id: 'workshop-player',
          name: '百工铸剑甲',
          archetype: 'fresh-character',
          profession: 'buddhist',
          gender: 'male',
          level: 100,
          ascension: 3,
          numen: 300000,
          attributes: {
            strength: 500,
            celerity: 500,
            body: 500,
            soul: 500,
          },
          currencies: { gold: 10000000 },
          location: { map: '杭州城', x: 9568, y: 11248 },
          equipment: [
            {
              slot: 'weapon',
              item: '霜冥刃',
              item_class: 3,
              quality: 3,
            },
          ],
          bag: [
            { slot: 0, item: '虎影刀', item_class: 1, quality: 1 },
            { slot: 1, item: '金鳞刀', item_class: 0, quality: 0 },
            { slot: 2, item: '强化宝石', quantity: 80 },
            { slot: 3, item: '生命宝石', quantity: 25 },
            { slot: 5, item: '止血草', quantity: 12 },
            { slot: 7, item: '青龙刀', item_class: 3, quality: 1 },
            { slot: 8, item: '无瑕升级宝石', quantity: 5 },
          ],
          skills: [{ skill: '生活/制药', level: 9 }],
        },
      ],
    },
  ],
  guilds: [],
};

const SUITE_08_V3 = {
  百工铸剑甲: v3Record({
    pieces: [{ name: '青龙刀', tier: 'treasure', level: 20 }],
    stacks: [
      { name: '妖骨', category: 'materials', quantity: 40 },
      { name: '一级矿藏', category: 'materials', quantity: 40 },
      { name: '铁矿石', category: 'materials', quantity: 12 },
      { name: '滤鼎催化液', category: 'gems_talismans', quantity: 3 },
      { name: '红花', category: 'materials', quantity: 8 },
      { name: '泉水', category: 'materials', quantity: 4 },
    ],
  }),
};

describe('08 · the workshop of 3.0: 强化, 升级, 镶嵌, 附魔, 提纯, 炼丹, 修理, 回收 and 制造', () => {
  const harness = new MobileDeviceHarness();

  beforeAll(async () => {
    await harness.start({
      worldJson: SUITE_08_WORLD,
      v3Records: SUITE_08_V3,
      recordSlug: 'e2e_08_workshop_v3_craft',
    });
  });

  afterAll(async () => {
    await harness.stop();
  });

  const page = (ready: (page: any) => boolean, label: string) => harness.v3PageWhen(ready, label);
  const tab = async (id: string) => {
    await harness.tapHud(`sheet.craft.tab.${id}`);
    return page((shown) => shown.tab === id, `the tab ${id}`);
  };
  /** The row of the list on the left that starts with `name` and has `note` beside it. */
  const pick = async (name: string, note: string) => {
    const of = (shown: any) =>
      (shown.picks ?? []).find((row: any) => row.key.label.startsWith(name) && row.note.includes(note));
    const { key } = of(await page((shown) => of(shown), `${name} (${note}) in the list`));
    await harness.tapHud(key.id);
    await page((shown) => v3Key(shown, key.id)?.style === 'active', `${name} chosen`);
  };
  const owned = async (name: string) =>
    (((await harness.snap()).bag.items ?? []) as any[])
      .filter((item) => item.name === name)
      .reduce((sum, item) => sum + Number(item.qty), 0);

  it('TC-08.1: 欧冶子 opens the workshop', async () => {
    await harness.launchApp({ clearData: true });
    await harness.loginExisting({ account: 'workshop-account' });
    const ouyeziId = await harness.waitUntil(
      async () => {
        const r = await harness.renderReport();
        const ent = (r.entities ?? []).find((e: any) => e.name === '欧冶子');
        return ent?.id ? (ent.id as string) : null;
      },
      8_000,
      '欧冶子 visible beside player',
    );

    // Act
    await harness.act('interact', ouyeziId);

    // Assert
    await harness.waitForHud('sheet.craft', 10_000);
    const shown = await page((now) => now.sheet === 'craft' && now.picks?.length > 0, 'pieces to work on');
    expect(shown.tab).toBe('enhance');
    // No 洗练 and no 神器碎片 any more.
    expect(shown.tabs.map((one: any) => one.label)).toEqual([
      '强化', '镶嵌', '附魔', '升级', '宠骑', '提纯', '炼丹', '修理', '制造', '回收', '说明',
    ]);
  });

  it('TC-08.2: 强化一次 shows the costs of the server and spends them', async () => {
    await pick('霜冥刃', '已穿');
    const gems = await owned('强化宝石');
    const before = await page((shown) => v3Key(shown, 'v3.forge_once')?.off === false, '强化一次 is on');
    const cost = Number(/强化宝石 (\d+) 颗/.exec(v3Text(before))?.[1]);
    expect(cost).toBeGreaterThan(0);
    expect(v3Text(before)).toContain('另需 钱');

    // Act
    await harness.tapV3('v3.forge_once');

    // Assert
    await harness.waitUntil(
      async () => ((await owned('强化宝石')) === gems - cost ? true : null),
      10_000,
      `${cost} gems spent`,
    );
    await page((shown) => v3Text(shown).includes('上一次：'), 'the result is told');
  });

  it('TC-08.3: 自动冲星 goes on by itself and stops when told', async () => {
    const goal = (shown: any) => Number(/(\d+)★/.exec(v3Key(shown, 'v3.forge_run')?.label ?? '')?.[1]);
    const gems = await owned('强化宝石');
    const aimed = goal(await page((shown) => goal(shown) > 0, 'a goal'));
    await harness.tapV3(`v3.forge_goal.${aimed - 1}`);
    await page((shown) => goal(shown) === aimed - 1, `the goal is ${aimed - 1}`);

    // Act
    await harness.tapV3('v3.forge_run');
    await harness.waitUntil(
      async () => ((await owned('强化宝石')) < gems ? true : null),
      15_000,
      'gems spent by the run',
    );
    if (v3Key(await harness.v3Page(), 'v3.forge_stop')) {
      await harness.act('forge_stop');
    }

    // Assert
    await page((shown) => v3Key(shown, 'v3.forge_run'), 'the run is over');
    const left = await owned('强化宝石');
    await sleep(3_500);
    expect(await owned('强化宝石')).toBe(left);
  });

  it('TC-08.4: 升级 makes 雁羽刀 of 青龙刀', async () => {
    await tab('upgrade');
    await pick('青龙刀', '背包');

    // Act
    await harness.tapV3('v3.forge_upgrade');

    // Assert
    await harness.waitUntil(async () => ((await owned('雁羽刀')) === 1 ? true : null), 8_000, '雁羽刀 in the bag');
  });

  it('TC-08.5: 镶嵌 puts 生命宝石 into the blade; 仅看已有宝石 hides the rest', async () => {
    await tab('inlay');
    await pick('霜冥刃', '已穿');
    const all = (await page((shown) => shown.cards.length > 1, 'every gem')).cards.length;
    await harness.tapV3('v3.forge_owned');
    const shown = await page((now) => now.cards.length < all, 'only gems of mine');
    const card = shown.cards.find((one: any) => one.title.startsWith('生命宝石'));
    expect(card.title).toContain('(0层)');

    // Act
    await harness.tapV3(card.keys[0].id);

    // Assert
    await page((now) => now.cards.some((one: any) => one.title.startsWith('生命宝石 (1层)')), 'one layer');
    expect(await owned('生命宝石')).toBeLessThan(25);
  });

  it('TC-08.6: 附魔 lasts 24 hours and cannot be doubled', async () => {
    await tab('enchant');
    await pick('青龙刀', '词条');

    // Act
    await harness.tapV3('v3.forge_enchant.breaker');

    // Assert
    const done = await page((shown) => v3Text(shown).includes('当前附魔'), 'enchanted');
    expect(v3Key(done, 'v3.forge_enchant.breaker').off).toBe(true);
  });

  it('TC-08.7: 提纯 and 炼丹 work with the materials of 百宝囊', async () => {
    await tab('purify');

    // Act
    await harness.tapV3('v3.purify.ore_1_2.1');

    // Assert
    await page((shown) => /寒铁矿 ×1（现有 [12]）/.test(v3Text(shown)), '寒铁矿 made');

    // Act
    await tab('alchemy');
    await harness.tapV3('v3.alchemy_make.heal_t1.1');

    // Assert
    await page((shown) => v3Text(shown).includes('红花 4/4'), '小还丹 made of 4 红花');
  });

  it('TC-08.8: 修理 has a price for every tier', async () => {
    const shown = await tab('repair');
    expect(shown.cards.length).toBeGreaterThanOrEqual(5);
    expect(v3Text(shown)).not.toMatch(/元宝|银两/);
    await harness.tapV3('v3.repair_with_kits.all');
  });

  it('TC-08.9, TC-08.10: 回收 and 分解 clear the bag, 制造 makes medicine', async () => {
    // The bag has 金鳞刀 (凡器, bit 0) and 虎影刀 (法器, bit 1).
    await harness.tapHud('sheet.craft.tab.recycle');
    await harness.waitUntil(
      async () => (Boolean((await harness.snap())?.recycle) ? true : null),
      5_000,
      'recycle state projected',
    );
    // Uncheck 法器 (bit 1) first so Decompose ONLY consumes 凡器 金鳞刀!
    const initMask = (await harness.snap()).recycle.classMask as number;
    if ((initMask & 2) !== 0) {
      await harness.tapHud('craft.recycle_mask.1');
      await sleep(150);
    }
    if (((await harness.snap()).recycle.classMask & 1) === 0) {
      await harness.tapHud('craft.recycle_mask.0');
      await sleep(150);
    }
    await harness.tapHud('craft.decompose_exec');
    await harness.waitUntil(
      async () => {
        const items = (await harness.snap())?.bag?.items ?? [];
        return !items.some((i: any) => i.name === '金鳞刀') ? true : null;
      },
      6_000,
      '金鳞刀 decomposed into crafting materials',
    );

    // Now enable 法器 (bit 1) and batch recycle 虎影刀 for money
    if (((await harness.snap()).recycle.classMask & 2) === 0) {
      await harness.tapHud('craft.recycle_mask.1');
      await sleep(150);
    }
    const goldPreRecycle = (await harness.snap()).hero.gold as number;
    await harness.tapHud('craft.recycle_exec');
    await harness.waitUntil(
      async () => {
        const s = await harness.snap();
        const bladeGone = !(s?.bag?.items ?? []).some((i: any) => i.name === '虎影刀');
        return bladeGone && s.hero.gold >= goldPreRecycle ? true : null;
      },
      6_000,
      '虎影刀 batch-recycled for gold & numen',
    );

    // 制造 -> 制药 -> medicine from 止血草.
    await harness.tapHud('sheet.craft.tab.make');
    await sleep(200);
    const ops = ((await harness.snap()).craft.operations ?? []) as Array<{
      action: number;
      label: string;
    }>;
    const pharmOp = ops.find((o) => o.label.includes('药'));
    expect(pharmOp).toBeDefined();
    await harness.tapHud(`craft.op.${pharmOp!.action}`);
    const targetRecipe = await harness.waitUntil(
      async () =>
        (((await harness.snap())?.craft?.recipes ?? []) as any[]).find(
          (r) => r.recipe === '止血散' || r.outName === '止血散',
        ) ?? null,
      6_000,
      'pharmacy recipe 止血散 listed',
    );
    await harness.tapHud(`craft.recipe.${targetRecipe.idx}`);
    await sleep(150);
    const herbsBefore =
      (((await harness.snap()).bag.items as any[]).find((i) => i.name === '止血草')?.qty ?? 0) as number;
    expect(herbsBefore).toBeGreaterThan(0);

    // Two pieces: the number stepper, then the question before anything is used.
    await harness.tapHud('craft.qty.plus');
    await harness.tapHud('craft.start');
    await harness.waitForHud('prompt.confirm', 5_000);
    expect((await harness.snap()).prompt.msg).toContain('2 份');
    await harness.tapHud('prompt.confirm');
    await harness.waitUntil(
      async () => {
        const s = await harness.snap();
        const madeMedicine = ((s?.bag?.items ?? []) as any[]).some((i) => i.name === '止血散');
        const madeInCraft = ((s?.craft?.slots ?? []) as any[]).some((i) => i.name === '止血散');
        return madeMedicine || madeInCraft ? true : null;
      },
      10_000,
      'crafted 止血散 from 止血草',
    );
    await harness.waitUntil(
      async () => ((await harness.snap())?.craft?.running === false ? true : null),
      10_000,
      'both pieces finished',
    );
    const herbsIn = (list: any[]) =>
      list.filter((i) => i.name === '止血草').reduce((sum, i) => sum + i.qty, 0);
    const after = await harness.snap();
    expect(herbsIn([...after.bag.items, ...after.craft.slots])).toBe(herbsBefore - 4);

    await harness.tapHud('sheet.craft.close');
    harness.assertNoJsExceptions();
  });
});
