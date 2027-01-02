import { afterAll, beforeAll, describe, expect, it } from 'vitest';
import { MobileDeviceHarness, sleep } from './harness';

/**
 * Scrolls whose script works on the one thing in the 生活技能 box: scroll, the
 * thing it is used on, how that thing starts, and what must be true after it.
 */
type Case = [scroll: string, thing: string, start: Record<string, number>, done?: Record<string, unknown>];
const PETS: Case[] = [
  ['坐骑炼神符', '御天', { item_class: 3 }, { itemClass: 4 }],
  ['70级坐骑升级符', '锦簇', { item_class: 3 }, { name: '烨火' }],
  ['70级坐骑升级符', '青黛', { item_class: 3 }, { name: '风火' }],
  ['70级坐骑升级符', '御天', { item_class: 2 }, { name: '逐仙' }],
  ['驯兽卷轴', '冥光狼', {}],
  ['炼兽卷轴', '冥光狼', {}, { petLevel: 80 }],
  ['神兽卷轴', '冥光狼', { item_class: 3 }, { itemClass: 4 }],
  ['宠物经验丹', '冥光狼', {}],
  ['五行驯化符', '冥光狼', {}],
  ['五行升华符', '冥光狼', { item_class: 1 }, { itemClass: 2 }],
  ['雪刃虎卷轴', '冥光狼', {}, { name: '雪刃虎' }],
  ['雪刃虎卷轴', '噬炎鸟', {}, { name: '雪刃虎' }],
  ['冬之幻灵提升符', '冬之幻灵', {}, { name: '冬之仙子' }],
  ['启娴幻灵提升符', '启娴幻灵', {}, { name: '启娴仙子' }],
  ['幻月兔提升卷轴', '幻月兔', {}, { name: '幻月兔精灵' }],
  ['红斗篷提升符', '红斗篷', {}, { name: '极品红斗篷' }],
  ['高乐提升符', '高乐', {}, { name: '极品高乐' }],
];
const GEAR: Case[] = [
  ['五行炼化符', '虎影刀', { item_class: 1 }, { itemClass: 2 }],
  ['认主符', '虎影刀', {}, { bound: true }],
  ['极品卷轴', '虎影刀', { quality: 1 }, { quality: 4 }],
  ...['五行金之符', '五行木之符', '五行水之符', '五行火之符', '五行土之符', '五行随机符'].map(
    (scroll): Case => [scroll, '虎影刀', {}],
  ),
  ['五行反转符', '虎影刀', { wu_xing: 1 }],
  ['五行归元符', '虎影刀', { wu_xing: 1 }],
  ...['元素攻击', '元素防御', '能力提高', '属性增强', '回复', '摄取'].map((name): Case => [`${name}卷轴`, '虎影刀', {}]),
];
/** Bag slots: the thing of case `n` at `n`, its scrolls at 100 + `n`. */
const SCROLL_AT = 100;
const bagOf = (cases: Case[]) =>
  cases.flatMap(([scroll, thing, start], n) => [
    { slot: n, item: thing, ...start },
    { slot: SCROLL_AT + n, item: scroll, quantity: 2 },
  ]);
const hero = (id: string, name: string, more: object) => ({
  id,
  name,
  archetype: 'fresh-character',
  profession: 'buddhist',
  gender: 'male',
  level: 100,
  ascension: 3,
  numen: 5_000_000,
  attributes: { strength: 500, celerity: 500, body: 500, soul: 500 },
  currencies: { gold: 10_000_000 },
  location: { map: '杭州城', x: 8142, y: 7777 },
  ...more,
});
const account = (id: string, character: object) => ({
  id,
  password: { kind: 'test-default' },
  characters: [character],
});
const WORLD = {
  format: 'xlqy-test-world',
  id: 'mobile/box-scrolls',
  random_seed: 261230,
  clock: { kind: 'system' },
  accounts: [
    account('scroll-pets', hero('scroll-pets-hero', '炼神试符甲', { bag: bagOf(PETS) })),
    account('scroll-gear', hero('scroll-gear-hero', '炼器试符乙', { bag: bagOf(GEAR), location: { map: '杭州城', x: 544, y: 327 } })),
    account(
      'scroll-full',
      hero('scroll-full-hero', '满包试符丙', {
        location: { map: '杭州城', x: 11060, y: 9950 }, // beside 坐骑商人
        equipment: [
          { slot: 'mount', item: '锦簇', item_class: 3 },
          { slot: 'pet', item: '冥光狼', item_class: 1, pet_level: 20, pet_faith: 40 },
        ],
        bag: [
          { slot: 0, item: '坐骑炼神符', quantity: 2 },
          { slot: 1, item: '驯兽卷轴', quantity: 1 },
          { slot: 2, item: '雷霆', item_class: 3 },
        ],
        bag_ranges: [{ first_slot: 3, last_slot: 999, item: '金鳞刀' }],
      }),
    ),
  ],
  guilds: [],
};

describe('35 · scrolls that work on the thing in the 生活技能 box', () => {
  const harness = new MobileDeviceHarness();
  const bag = async () => ((await harness.snap())?.bag?.items ?? []) as any[];
  const at = async (slot: number) => (await bag()).find((item) => item.slot === slot);
  const box = async () => ((await harness.snap())?.craft?.slots ?? []) as any[];
  const worn = async (slot: number) =>
    (((await harness.snap())?.equip ?? []) as any[]).find((one) => one.slotIdx === slot)?.item;
  const count = async (name: string) =>
    (await bag()).filter((item) => item.name === name).reduce((sum, item) => sum + item.qty, 0);
  const until = (met: () => Promise<boolean>, what: string, ms = 12_000) =>
    harness.waitUntil(async () => ((await met()) ? true : null), ms, what);
  const said = async () => (await harness.hudTexts())['bag.scroll.said'] ?? '';

  const enter = async (account: string) => {
    await harness.launchApp({ clearData: true });
    await harness.loginExisting({ account });
    await openBag();
  };
  const openBag = async () => {
    await harness.tapHud('menu.inventory');
    await harness.waitForHud('sheet.bag');
  };
  /** 使用 on the scroll of bag slot `slot`: the question opens and nothing is used yet. */
  const ask = async (slot: number) => {
    await harness.tapHud(`bag.slot.${slot}`);
    await harness.tapHud('bag.use_btn');
    await harness.waitForHud('bag.scroll.title');
  };
  const useOn = async (key: string) => {
    await harness.tapHud(key);
    await until(async () => !/^(正在使用.*)?$/.test(await said()), `an answer for ${key}`, 45_000);
    return said();
  };

  beforeAll(async () => {
    await harness.start({ worldJson: WORLD, recordSlug: 'e2e_35_box_scrolls' });
  });
  afterAll(async () => {
    await harness.stop();
  });

  for (const [name, who, cases] of [
    ['a mount or a pet', 'scroll-pets', PETS],
    ['gear', 'scroll-gear', GEAR],
  ] as const) {
    it(`TC-35.${who === 'scroll-pets' ? 1 : 2}: every scroll for ${name} is used once on the thing picked`, async () => {
      await enter(who);
      const wrong: string[] = [];
      for (const [n, [scroll, thing, , done]] of cases.entries()) {
        const before = await at(n);
        const had = await count(scroll);

        // Act
        await ask(SCROLL_AT + n);
        const answer = await useOn(`bag.scroll.item.${n}`);

        // Assert
        await harness.tapHud('bag.scroll.back');
        const after = await at(n);
        const left = await count(scroll);
        const good =
          answer === '用好了' &&
          left === had - 1 &&
          (await box()).length === 0 &&
          after !== undefined &&
          JSON.stringify(after) !== JSON.stringify(before) &&
          Object.entries(done ?? { name: thing }).every(([key, value]) => after[key] === value);
        if (!good) wrong.push(`${scroll} on ${thing}: ${answer}, ${had} → ${left}, ${after?.name}`);
      }
      expect(wrong).toEqual([]);
      harness.assertNoJsExceptions();
    }, 600_000);
  }

  it('TC-35.3: only what a scroll can change is offered, and a refusal costs nothing', async () => {
    const scrolls = SCROLL_AT + GEAR.findIndex(([scroll]) => scroll === '极品卷轴');
    const thing = GEAR.findIndex(([scroll]) => scroll === '极品卷轴');
    const had = await count('极品卷轴');

    // Act: it is 极品 since TC-35.2.
    await ask(scrolls);
    const answer = await useOn(`bag.scroll.item.${thing}`);

    // Assert
    expect(answer).toBe('没有用掉');
    expect(await count('极品卷轴')).toBe(had);
    expect((await at(thing)).name).toBe('虎影刀');
    expect(await box()).toEqual([]);
    const offered = Object.keys(await harness.hudMap()).filter((id) => /^bag\.scroll\.item\.1\d\d$/.test(id));
    expect(offered).toEqual([]);
  });

  it('TC-35.4: a thing in the box crosses a portal and comes back', async () => {
    await harness.tapHud('bag.scroll.back');
    await harness.tapHud('bag.slot.0');
    await harness.tapHud('bag.move_btn');
    await harness.tapHud('bag.move_box');
    await until(async () => (await box()).length === 1, 'the blade in the box');
    await harness.tapHud('sheet.bag.close');

    // Act
    await harness.act('walk_to', '', 385, 314);
    await until(async () => (await harness.snap())?.hero?.map === '天目山', '天目山', 25_000);
    const carried = (await box()).map((item) => item.name);
    await openBag();
    await harness.tapHud('bag.box.return');

    // Assert
    expect(carried).toEqual(['虎影刀']);
    await until(async () => (await box()).length === 0 && (await at(0))?.name === '虎影刀', 'the blade is back');
  }, 60_000);

  it('TC-35.5: with a full bag the worn mount and pet are changed and worn again', async () => {
    await enter('scroll-full');
    expect((await bag()).length).toBe(1000);

    // Act
    await ask(0);
    const mount = await useOn('bag.scroll.worn.8');
    await harness.tapHud('bag.scroll.back');
    await ask(1);
    const pet = await useOn('bag.scroll.worn.9');

    // Assert
    expect([mount, pet]).toEqual(['用好了', '用好了']);
    expect(await worn(8)).toMatchObject({ name: '锦簇', itemClass: 4 });
    expect((await worn(9)).name).toBe('冥光狼');
    expect(await count('坐骑炼神符')).toBe(1);
    expect(await count('驯兽卷轴')).toBe(0);
    expect(await box()).toEqual([]);
  });

  it('TC-35.6: a thing that finds no room stays in the box, over a new start too, until it is taken back', async () => {
    await harness.tapHud('sheet.bag.close');
    await openBag();
    await harness.tapHud('bag.slot.2');
    await harness.tapHud('bag.move_btn');
    await harness.tapHud('bag.move_box');
    await until(async () => (await box()).length === 1, '雷霆 in the box');
    // Two free slots now (this one and that of the used scroll): fill both.
    for (const slot of [8, 9]) {
      await harness.act('unequip', '', slot);
      await until(async () => !(await worn(slot)), `worn slot ${slot} is empty`);
    }
    expect((await bag()).length).toBe(1000);

    // Act
    await harness.tapHud('bag.box.return');
    await sleep(1_500);
    const full = (await box()).map((item) => item.name);
    await harness.launchApp({ clearData: false });
    await harness.loginExisting({ account: 'scroll-full' });
    await openBag();
    const again = (await box()).map((item) => item.name);
    const row = (await harness.hudTexts())['bag.box'];
    await harness.act('equip_bag', '', (await bag()).find((item) => item.name === '锦簇').slot);
    await until(async () => (await bag()).length === 999, 'a free slot');
    await harness.tapHud('bag.box.return');
    await until(async () => (await box()).length === 0, 'the box is empty');

    // Assert
    expect([full, again]).toEqual([['雷霆'], ['雷霆']]);
    expect(row).toContain('雷霆');
    expect(await count('雷霆')).toBe(1);
  }, 120_000);

  it('TC-35.7: 坐骑商人 improves the mount that 移动… put into the box', async () => {
    const slot = (await bag()).find((item) => item.name === '雷霆').slot;
    await harness.tapHud(`bag.slot.${slot}`);
    await harness.tapHud('bag.move_btn');
    await harness.tapHud('bag.move_box');
    await until(async () => (await box()).length === 1, '雷霆 in the box');
    await harness.tapHud('sheet.bag.close');

    // Act
    const seller = await harness.waitUntil(
      async () => ((await harness.renderReport()).entities ?? []).find((one: any) => one.name === '坐骑商人')?.id,
      10_000,
      '坐骑商人 in sight',
    );
    await harness.act('interact', seller);
    await until(async () => Boolean((await harness.snap())?.convo), '坐骑商人 speaks', 20_000);
    for (const wanted of ['我想将50级坐骑提升为60级', '是的我确定']) {
      const choice = await harness.waitUntil(
        async () => {
          const convo = (await harness.snap())?.convo;
          const found = (convo?.choices ?? []).find((one: any) => one.label.includes(wanted));
          if (convo?.choices.length === 0) await harness.act('dialogue_continue');
          return found ?? null;
        },
        20_000,
        wanted,
        400,
      );
      await harness.tapHud(`dialogue.choice.${choice.idx}`);
    }
    await until(async () => (await box())[0]?.name === '灵风', '雷霆 became 灵风');
    await openBag();
    await harness.tapHud('bag.box.return');

    // Assert
    await until(async () => (await count('灵风')) === 1 && (await box()).length === 0, '灵风 in the bag');
  }, 120_000);
});
