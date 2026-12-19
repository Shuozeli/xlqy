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
            { slot: 4, item: '洗练石', quantity: 5 },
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
    // 每日必成: the page says so before the tap, at the price of the server's table.
    const fresh = (await harness.snap()).workshop.enhance;
    const numen = async () => (await harness.snap()).workshop.owned[1][1] as number;
    const numenBefore = await numen();
    expect(fresh).toMatchObject({ sureToday: true, successPct: 100, failDrop: 0, noSetbackStar: 7 });
    expect((await harness.hudTexts())['craft.enhance.sure']).toContain('今天第一次强化必定成功');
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
    // It did succeed, and the page says that today's is used.
    await harness.waitUntil(
      async () =>
        (await harness.hudTexts())['craft.enhance.sure']?.includes('今天已经用过') ? true : null,
      5_000,
      "today's sure success is shown as used",
    );
    expect((await harness.snap()).workshop.enhance).toMatchObject({
      star: fresh.star + 1,
      sureToday: false,
    });
    expect(await numen()).toBe(numenBefore - fresh.numenReq);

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

    // TC-08.5: 洗练 — off with a reason, roll, keep, lock, discard, keep again, too few stones.
    type Refine = {
      itemName: string;
      lockMask: number;
      rollEnabled: boolean;
      choiceEnabled: boolean;
      blocked: string;
      rows: { current: string; candidate: string; locked: boolean; lockable: boolean }[];
    };
    const refine = async () => (await harness.snap())?.workshop?.refine as Refine;
    const refineWhen = (ready: (r: Refine) => boolean, label: string) =>
      harness.waitUntil(
        async () => {
          const r = await refine();
          return r && ready(r) ? r : null;
        },
        6_000,
        label,
      );
    /** What the page shows, at most 0.2 s late. */
    const shows = (id: string, text: string) =>
      harness.waitUntil(
        async () => ((await harness.hudTexts())[id]?.includes(text) ? true : null),
        3_000,
        `${id} shows "${text}"`,
      );
    const stones = async () =>
      ((await harness.snap()).bag.items as any[])
        .filter((item) => item.name === '洗练石')
        .reduce((sum, item) => sum + Number(item.qty), 0);
    const stonesLeft = (count: number) =>
      harness.waitUntil(
        async () => ((await stones()) === count ? true : null),
        4_000,
        `${count} 洗练石 left`,
      );
    const lines = (r: Refine) => r.rows.map((row) => row.current);
    /** The key is off: a tap rolls nothing and costs nothing. */
    const rollIsOff = async (why: string) => {
      const before = await stones();
      await refineWhen((r) => !r.rollEnabled && r.blocked.includes(why), `洗练 off: ${why}`);
      await shows('craft.refine.blocked', why);
      await harness.tapHud('craft.refine_roll');
      await sleep(800);
      expect((await refine()).choiceEnabled).toBe(false);
      expect(await stones()).toBe(before);
    };
    const roll = async () => {
      await harness.tapHud('craft.refine_roll');
      return refineWhen((r) => r.choiceEnabled, 'a new set of lines to choose');
    };

    // An empty box, then an item that has no lines: off, and the page says why.
    await harness.tapHud('sheet.craft.tab.refine');
    await harness.waitUntil(
      async () => {
        const staged = (await harness.snap())?.craft?.slots ?? [];
        if (staged.length === 0) return true;
        await harness.tapHud(`craft.unstage.${staged[0].slot}`);
        return null;
      },
      8_000,
      'the box is empty',
      500,
    );
    await rollIsOff('只有仙器和神器装备、坐骑可以洗练');
    await harness.tapHud('craft.bag.0');
    await refineWhen((r) => r.itemName.includes('虎影刀'), '虎影刀 in the box');
    await rollIsOff('只有仙器和神器装备、坐骑可以洗练');

    // The first roll is kept.
    await harness.tapHud('craft.eq.7');
    await refineWhen((r) => r.itemName.includes('霜冥刃') && r.rollEnabled, '霜冥刃 can be refined');
    expect(await stones()).toBe(5);
    expect((await harness.hudMap())['craft.refine.blocked']).toBeUndefined();
    const first = await roll();
    await stonesLeft(4);
    const rolled = first.rows.map((row) => row.candidate);
    expect(rolled.every((line) => line !== '' && line !== '（空）')).toBe(true);
    await harness.tapHud('craft.refine_keep');
    const kept = await refineWhen((r) => !r.choiceEnabled && r.rollEnabled, 'the first lines kept');
    expect(lines(kept)).toEqual(rolled);
    expect(kept.rows[0].lockable).toBe(true);

    // Lock the first line: it shows as locked and the roll costs one stone more.
    await harness.waitForHud('craft.refine_lock.0', 4_000);
    await shows('craft.refine_lock.0', '锁定');
    await shows('craft.refine.cost', '洗练石×1');
    await harness.tapHud('craft.refine_lock.0');
    const locked = await refineWhen((r) => r.lockMask === 1 && r.rollEnabled, 'the first line locked');
    expect(locked.rows.map((row) => row.locked)).toEqual([true, false]);
    await shows('craft.refine_lock.0', '已锁');
    await shows('craft.refine.cost', '洗练石×2');

    // The locked line comes back unchanged, for exactly two stones; 放弃 keeps the old lines.
    const second = await roll();
    await stonesLeft(2);
    expect(second.rows[0].candidate).toBe(rolled[0]);
    await shows('craft.refine.candidate.0', rolled[0]);
    await harness.tapHud('craft.refine_discard');
    const discarded = await refineWhen((r) => !r.choiceEnabled && r.rollEnabled, 'the new lines given up');
    expect(lines(discarded)).toEqual(rolled);
    await shows('craft.refine.line.0', rolled[0]);
    await shows('craft.refine.line.1', rolled[1]);

    // Without the lock a further roll replaces both lines when it is kept.
    if (discarded.lockMask !== 0) await harness.tapHud('craft.refine_lock.0');
    await refineWhen((r) => r.lockMask === 0 && r.rollEnabled, 'no line locked');
    const third = (await roll()).rows.map((row) => row.candidate);
    await stonesLeft(1);
    expect(third).not.toEqual(rolled);
    await harness.tapHud('craft.refine_keep');
    expect(lines(await refineWhen((r) => !r.choiceEnabled && r.rollEnabled, 'the third lines kept'))).toEqual(third);
    await shows('craft.refine.line.0', third[0]);
    await shows('craft.refine.line.1', third[1]);

    // One stone is left and a lock needs two: off again, and the page says why.
    await harness.tapHud('craft.refine_lock.0');
    await rollIsOff('洗练石不足（需要 2 个）');
    await harness.tapHud('craft.refine_lock.0');
    await refineWhen((r) => r.rollEnabled && r.blocked === '', 'one stone is enough without a lock');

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
