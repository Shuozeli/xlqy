import { afterAll, beforeAll, describe, expect, it } from 'vitest';
import { MobileDeviceHarness, sleep } from './harness';

const SUITE_08_WORLD = {
  format: 'xlqy-test-world',
  id: 'mobile/workshop-inlay-refine-recycle-craft',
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
              identified: true,
            },
          ],
          bag: [
            { slot: 0, item: '虎影刀', item_class: 1, quality: 1, identified: true },
            { slot: 1, item: '金鳞刀', item_class: 0, quality: 0, identified: true },
            { slot: 2, item: '强化宝石', quantity: 80 },
            { slot: 3, item: '生命宝石', quantity: 25 },
            { slot: 4, item: '洗练石', quantity: 25 },
            { slot: 5, item: '止血草', quantity: 12 },
            { slot: 7, item: '青龙刀', item_class: 3, quality: 1, identified: true },
            { slot: 8, item: '无瑕升级宝石', quantity: 5 },
            { slot: 9, item: '神器碎片', quantity: 5 },
          ],
          skills: [{ skill: '生活/制药', level: 9 }],
        },
      ],
    },
  ],
  guilds: [],
};

describe('08 · Ouyezi Workshop Enhance/AutoEnhance/Inlay/Refine, Batch Recycle/Decompose & Life Crafting', () => {
  const harness = new MobileDeviceHarness();

  beforeAll(async () => {
    await harness.start({
      worldJson: SUITE_08_WORLD,
      recordSlug: 'e2e_08_workshop_inlay_refine_craft',
    });
  });

  afterAll(async () => {
    await harness.stop();
  });

  it('TC-08.1..08.10: enhances & auto-enhances with Ouyezi, inlays gems, rolls/keeps/discards/locks refine lines, decomposes & recycles gear, and crafts medicine', async () => {
    await harness.launchApp({ clearData: true });
    await harness.loginExisting({ account: 'workshop-account' });

    // Talk to 欧冶子 right beside (9568, 11248) -> auto-opens CraftWorkshopSheet (sheet.craft)
    const ouyeziId = await harness.waitUntil(
      async () => {
        const r = await harness.renderReport();
        const ent = (r.entities ?? []).find((e: any) => e.name === '欧冶子');
        return ent?.id ? (ent.id as string) : null;
      },
      8_000,
      '欧冶子 visible beside player',
    );
    await harness.act('interact', ouyeziId);
    await harness.waitForHud('sheet.craft', 10_000);

    // TC-08.1 & TC-08.2: Ensure equipped 霜冥刃 is staged in workshop, verify preview, and run single enhance!
    if (!(await harness.snap())?.workshop?.enhance?.hasItem) {
      await harness.tapHud('craft.eq.7');
    }
    await harness.waitUntil(
      async () => ((await harness.snap())?.workshop?.enhance?.hasItem === true ? true : null),
      5_000,
      'equipped 霜冥刃 staged in workshop',
    );
    const gemsBefore = (await harness.snap()).workshop.enhance.gemsOwned as number;
    expect(gemsBefore).toBe(80);
    await harness.tapHud('craft.enhance_btn');
    await sleep(250);
    if ((await harness.snap())?.prompt) {
      await harness.tapHud('prompt.confirm');
    }
    await harness.waitUntil(
      async () => {
        const enh = (await harness.snap())?.workshop?.enhance;
        return enh && (enh.gemsOwned < gemsBefore || enh.star > 0) ? true : null;
      },
      8_000,
      'single workshop enhance executed',
    );

    // TC-08.3: Auto-Enhance start -> progresses -> reach target or manual stop!
    const targetStar = async () => (await harness.snap())?.workshop?.autoEnhance?.targetStar as number;
    for (let tap = 0; tap < 2; tap += 1) {
      const aimed = await targetStar();
      await harness.tapHud('craft.auto_star_inc');
      await harness.waitUntil(
        async () => ((await targetStar()) === aimed + 1 ? true : null),
        3_000,
        `auto-enhance aims at +${aimed + 1}`,
      );
    }
    const gemsPreAuto = (await harness.snap()).workshop.enhance.gemsOwned as number;
    await harness.tapHud('craft.auto_start');
    await harness.waitUntil(
      async () => {
        const ws = (await harness.snap())?.workshop;
        return (
          ws?.enhance?.gemsOwned < gemsPreAuto ||
          (ws?.autoEnhance?.attempts ?? 0) > 0 ||
          Boolean(ws?.autoEnhance?.summary)
        );
      },
      10_000,
      'AutoEnhance progressed',
    );
    if ((await harness.snap())?.workshop?.autoEnhance?.running) {
      await harness.tapHud('craft.auto_stop');
      await harness.waitUntil(
        async () => ((await harness.snap())?.workshop?.autoEnhance?.running === false ? true : null),
        5_000,
        'AutoEnhance stopped cleanly',
      );
    }

    // 升级: 青龙刀 (20级仙器) becomes 雁羽刀; 锻造神器 shows its plan.
    const upgrade = async () => (await harness.snap())?.workshop?.upgrade;
    await harness.tapHud('sheet.craft.tab.upgrade');
    await harness.waitForHud('craft.upgrade.target', 8_000);
    await harness.tapHud('craft.bag.7');
    await harness.waitUntil(
      async () => ((await upgrade())?.current?.startsWith('青龙刀') && (await upgrade())?.confirm ? true : null),
      8_000,
      '青龙刀 can be upgraded',
    );
    expect((await upgrade()).target).toContain('雁羽刀');
    await harness.tapHud('craft.upgrade.confirm');
    await harness.waitUntil(
      async () => ((await upgrade())?.current?.startsWith('雁羽刀') ? true : null),
      8_000,
      '青龙刀 upgraded to 雁羽刀',
    );
    await harness.tapHud('sheet.craft.tab.forge');
    await harness.waitUntil(
      async () => ((await upgrade())?.forge && (await upgrade())?.loaded ? true : null),
      8_000,
      'forge plan shown',
    );
    expect((await upgrade()).costs[0]).toContain('神器碎片');
    expect((await upgrade()).confirm).toBe(false);

    // TC-08.4: Switch to Gem Inlay (宝石镶嵌) tab & inlay 生命宝石 into 霜冥刃!
    await harness.tapHud('sheet.craft.tab.inlay');
    await sleep(250);
    if ((await harness.hudMap())['craft.eq.7']) {
      await harness.tapHud('craft.eq.7');
    }
    const inlayRow = await harness.waitUntil(
      async () => {
        const rows = (await harness.snap())?.workshop?.inlay?.rows ?? [];
        return rows.find((r: any) => r.canInlay) ?? null;
      },
      6_000,
      'inlayable stat row available with 生命宝石',
    );
    const lifeGemsBefore = inlayRow.gemsOwned as number;
    await harness.tapHud(`craft.inlay.${inlayRow.statWire}`);
    await harness.waitUntil(
      async () => {
        const rows = (await harness.snap())?.workshop?.inlay?.rows ?? [];
        const updated = rows.find((r: any) => r.statWire === inlayRow.statWire);
        return updated && updated.gemsOwned < lifeGemsBefore && updated.stacks > 0 ? true : null;
      },
      6_000,
      'gem inlaid into 霜冥刃',
    );

    // TC-08.5: Switch to Equipment Refine (词条洗练) tab -> Roll -> Keep -> Lock -> Roll -> Discard!
    await harness.tapHud('sheet.craft.tab.refine');
    await sleep(250);
    if ((await harness.hudMap())['craft.eq.7']) {
      await harness.tapHud('craft.eq.7');
    }
    await harness.waitUntil(
      async () => ((await harness.snap())?.workshop?.refine?.rollEnabled === true ? true : null),
      6_000,
      '霜冥刃 ready for EquipmentRefine roll',
    );
    await harness.tapHud('craft.refine_roll');
    await harness.waitUntil(
      async () => ((await harness.snap())?.workshop?.refine?.choiceEnabled === true ? true : null),
      6_000,
      'refine candidate lines rolled',
    );
    await harness.tapHud('craft.refine_keep');
    await harness.waitUntil(
      async () => ((await harness.snap())?.workshop?.refine?.choiceEnabled === false ? true : null),
      6_000,
      'refine candidate lines kept',
    );

    // Lock line 0 if lockable, roll again, and discard candidate!
    const refRows = (await harness.snap())?.workshop?.refine?.rows ?? [];
    if (refRows[0]?.lockable) {
      await harness.tapHud('craft.refine_lock.0');
      await sleep(150);
    }
    await harness.tapHud('craft.refine_roll');
    await harness.waitUntil(
      async () => ((await harness.snap())?.workshop?.refine?.choiceEnabled === true ? true : null),
      6_000,
      'second refine candidate rolled',
    );
    await harness.tapHud('craft.refine_discard');
    await harness.waitUntil(
      async () => ((await harness.snap())?.workshop?.refine?.choiceEnabled === false ? true : null),
      6_000,
      'second refine candidate discarded',
    );

    // TC-08.6, TC-08.7 & TC-08.8: Switch to Recycle/Decompose tab!
    // Bag has 金鳞刀 (凡器, bit 0) and 虎影刀 (法器, bit 1).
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

    // Now enable 法器 (bit 1) and batch recycle 虎影刀 for silver & numen!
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

    // Unstage 霜冥刃 from workshop slot 0 if still staged before Life Crafting
    await harness.tapHud('sheet.craft.tab.enhance');
    await sleep(150);
    if ((await harness.hudMap())['craft.unstage.0']) {
      await harness.tapHud('craft.unstage.0');
      await sleep(250);
    }

    // TC-08.9 & TC-08.10: Switch to Life Crafting (生活制造) tab -> 制药 -> craft medicine from 止血草!
    await harness.tapHud('sheet.craft.tab.craft');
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
