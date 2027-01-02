import { afterAll, beforeAll, describe, expect, it } from 'vitest';
import { MobileDeviceHarness, sleep } from './harness';

const SUITE_05_WORLD = {
  format: 'xlqy-test-world',
  id: 'mobile/character-bag-equip-lock-pet',
  random_seed: 260505,
  clock: { kind: 'system' },
  accounts: [
    {
      id: 'charbag-account',
      password: { kind: 'test-default' },
      characters: [
        {
          id: 'charbag-player',
          name: '披挂养成甲',
          archetype: 'fresh-character',
          profession: 'buddhist',
          gender: 'male',
          level: 115,
          ascension: 3,
          portrait: 0,
          attributes: {
            strength: 500,
            celerity: 500,
            body: 500,
            soul: 500,
            base_points: 10,
            fight_points: 10,
            life_skill_points: 10,
          },
          pools: { pet_life: 1000 },
          currencies: { gold: 50000 },
          location: { map: '杭州城', x: 8142, y: 7777 },
          equipment: [
            { slot: 'head', item: '迎风头盔' },
            { slot: 'accessory', item: '运和三才' },
            { slot: 'ring-left', item: '乌金戒指' },
            { slot: 'ring-right', item: '玛瑙戒指' },
            { slot: 'wrist', item: '暗光护腕' },
            { slot: 'body', item: '古铜甲' },
            { slot: 'feet', item: '急速靴' },
            { slot: 'weapon', item: '金鳞刀' },
            { slot: 'mount', item: '浮云' },
            {
              slot: 'pet',
              item: '雪刃虎',
              enchant: 7,
              bound: true,
              quality: 4,
              item_class: 4,
              pet_level: 80,
              pet_faith: 220,
            },
          ],
          bag: [
            { slot: 5, item: '馒头', quantity: 5 },
            {
              slot: 10,
              item: '屠神战盔',
              enchant: 5,
              bound: false,
              item_class: 4,
              quality: 4,
              appearance_flags: 1327640,
              wu_xing: 1,
            },
            { slot: 12, item: '金创药', quantity: 1 },
            { slot: 14, item: '认主符', quantity: 2 },
            { slot: 15, item: '强化宝石', quantity: 3 },
            { slot: 16, item: '木材', quantity: 1 }, // a task item: cannot be dropped
            { slot: 17, item: '青霜剑', bound: true },
          ],
        },
      ],
    },
    {
      id: 'fullbag-account',
      password: { kind: 'test-default' },
      characters: [
        {
          id: 'fullbag-player',
          name: '行囊满满甲',
          archetype: 'fresh-character',
          profession: 'buddhist',
          gender: 'male',
          level: 20,
          location: { map: '杭州城', x: 8142, y: 7777 },
          bag: Array.from({ length: 79 }, (_, slot) => ({ slot, item: '馒头', quantity: 2 })),
        },
      ],
    },
  ],
  guilds: [],
};

describe('05 · Character Potential/Portrait, Bag Categories/Split/Sort/Lock, Paper-Doll & Pet', () => {
  const harness = new MobileDeviceHarness();

  beforeAll(async () => {
    await harness.start({
      worldJson: SUITE_05_WORLD,
      recordSlug: 'e2e_05_character_bag_equip_lock_pet',
    });
  });

  afterAll(async () => {
    await harness.stop();
  });

  /** Types into the open question, confirms, and waits until it is answered. */
  async function answer(text: string): Promise<void> {
    await harness.waitForHud('prompt.input', 4_000);
    const asked = (await harness.snap()).prompt?.msg;
    await harness.fillInput('prompt.input', text);
    await sleep(100);
    await harness.tapHud('prompt.confirm');
    await harness.waitUntil(
      async () => ((await harness.snap())?.prompt?.msg === asked ? null : true),
      4_000,
      `answered "${asked}"`,
    );
  }

  it('TC-05.1..05.10: stages/resets/commits stat points, switches portraits, filters/splits/sorts/binds/drops/locks bag, swaps glowing paper-doll gear, and renames pet', async () => {
    await harness.launchApp({ clearData: true });
    await harness.loginExisting({ account: 'charbag-account' });

    // TC-05.1 & TC-05.2: CharacterSheet stat staging, reset, and authoritative commit
    await harness.tapHud('menu.character');
    await harness.waitForHud('sheet.character', 5_000);

    const char0 = (await harness.snap()).character;
    const str0 = char0.stats.find((s: any) => s.key === 'Str').value as number;
    const body0 = char0.stats.find((s: any) => s.key === 'Body').value as number;

    await harness.tapHud('char.alloc.Str');
    await harness.tapHud('char.alloc.Cel');
    await harness.waitUntil(
      async () => ((await harness.snap())?.character?.staged === 2 ? true : null),
      4_000,
      '2 stat points staged locally',
    );
    await harness.tapHud('char.reset_alloc');
    await harness.waitUntil(
      async () => ((await harness.snap())?.character?.staged === 0 ? true : null),
      4_000,
      'staged stat points reset to 0',
    );
    expect((await harness.snap()).character.stats.find((s: any) => s.key === 'Str').value).toBe(
      str0,
    );

    // ＋5 stages five at once and is off while fewer are left
    await harness.tapHud('char.alloc5.Soul');
    await harness.tapHud('char.alloc5.Soul');
    await harness.tapHud('char.alloc5.Soul');
    await harness.waitUntil(
      async () => ((await harness.snap())?.character?.staged === 10 ? true : null),
      4_000,
      '10 of 10 points staged by two ＋5 taps',
    );
    await sleep(200);
    expect((await harness.snap()).character.staged).toBe(10);
    await harness.tapHud('char.reset_alloc');
    await harness.waitUntil(
      async () => ((await harness.snap())?.character?.staged === 0 ? true : null),
      4_000,
      'staged ＋5 points reset',
    );

    await harness.tapHud('char.alloc.Str');
    await harness.tapHud('char.alloc.Body');
    await sleep(100);
    await harness.tapHud('char.confirm_alloc');
    await harness.waitUntil(
      async () => {
        const ch = (await harness.snap())?.character;
        const nextStr = ch?.stats?.find((s: any) => s.key === 'Str')?.value;
        const nextBody = ch?.stats?.find((s: any) => s.key === 'Body')?.value;
        return nextStr === str0 + 1 && nextBody === body0 + 1 ? true : null;
      },
      6_000,
      'committed Str +1 and Body +1 to server',
    );

    // TC-05.3: Portrait cycling updates character sheet & HUD capsule
    expect((await harness.snap()).hero.portrait).toBe(0);
    await harness.tapHud('char.portrait_next');
    await harness.waitUntil(
      async () => ((await harness.snap())?.hero?.portrait === 1 ? true : null),
      5_000,
      'portrait updated to 1',
    );
    await harness.tapHud('sheet.character.close');

    // TC-05.4: Bag category tabs filtering
    await harness.tapHud('menu.inventory');
    await harness.waitForHud('sheet.bag', 5_000);
    // 背包 and 属性 are two tabs of one window; no item is picked at first.
    await harness.waitForHud('bag.combat', 3_000);
    await harness.tapHud('sheet.bag.tab.go.character');
    await harness.waitForHud('sheet.character', 5_000);
    await harness.tapHud('sheet.character.tab.go.bag');
    await harness.waitForHud('sheet.bag', 5_000);
    for (const cat of ['equip', 'usable', 'material', 'task', 'all']) {
      await harness.tapHud(`sheet.bag.tab.${cat}`);
      await sleep(140);
    }

    // TC-05.5: Split stackable item (馒头 ×5 -> 3 + 2), join it again by hand & Sort Bag (整理行囊)
    const bunBefore = ((await harness.snap()).bag.items as any[]).find((i) => i.name === '馒头');
    expect(bunBefore?.qty).toBe(5);
    await harness.tapHud(`bag.slot.${bunBefore.slot}`);
    await sleep(100);
    await harness.tapHud('bag.split_btn');
    await answer('2');
    await harness.waitUntil(
      async () => {
        const buns = ((await harness.snap())?.bag?.items ?? []).filter(
          (i: any) => i.name === '馒头',
        );
        return buns.length === 2 && buns.some((i: any) => i.qty === 2) ? true : null;
      },
      6_000,
      '馒头 split into stacks of 3 and 2',
    );
    const [bunA, bunB] = ((await harness.snap()).bag.items as any[]).filter(
      (i) => i.name === '馒头',
    );
    await harness.tapHud(`bag.slot.${bunA.slot}`);
    await harness.tapHud('bag.move_btn');
    await harness.waitForHud('pick.help', 4_000);
    await harness.tapHud(`bag.slot.${bunB.slot}`);
    await harness.waitUntil(
      async () => {
        const buns = ((await harness.snap())?.bag?.items ?? []).filter(
          (i: any) => i.name === '馒头',
        );
        return buns.length === 1 && buns[0].slot === bunB.slot && buns[0].qty === 5 ? true : null;
      },
      6_000,
      'the two 馒头 stacks joined in the tapped slot',
    );
    // An empty slot takes the item.
    await harness.tapHud(`bag.slot.${bunB.slot}`);
    await harness.tapHud('bag.move_btn');
    await harness.waitForHud('pick.help', 4_000);
    await harness.tapHud('bag.slot.20');
    await harness.waitUntil(
      async () =>
        ((await harness.snap())?.bag?.items ?? []).some(
          (i: any) => i.name === '馒头' && i.slot === 20,
        )
          ? true
          : null,
      6_000,
      '馒头 moved to slot 20',
    );
    await harness.tapHud('bag.sort');
    await harness.waitUntil(
      async () => {
        const items = ((await harness.snap())?.bag?.items ?? []) as any[];
        return items.length === 7 && items.every((it, idx) => it.slot === idx) ? true : null;
      },
      6_000,
      'bag sorted compactly into contiguous slots 0..6',
    );
    await sleep(180);

    expect((await harness.hudTexts())['bag.capacity']).toBe('普通背包 7/1000\n百宝囊物品不占普通背包格');

    // TC-05.6a: Bind unbound equipment (认主绑定 on 屠神战盔)
    const crownBag = ((await harness.snap()).bag.items as any[]).find((i) => i.name === '屠神战盔');
    expect(crownBag).toBeDefined();
    expect(crownBag.bound).toBe(false);
    await harness.tapHud(`bag.slot.${crownBag.slot}`);
    await sleep(100);
    const bindMarks = async () =>
      ((await harness.snap()).bag.items as any[]).find((i) => i.name === '认主符')?.qty;
    // 认主 asks first; 取消 keeps the 认主符.
    await harness.tapHud('bag.bind_btn');
    await harness.tapHud('prompt.cancel');
    await sleep(400);
    expect(await bindMarks()).toBe(2);
    await harness.tapHud('bag.bind_btn');
    await harness.tapHud('prompt.confirm');
    await harness.waitUntil(
      async () => {
        const c = ((await harness.snap())?.bag?.items ?? []).find(
          (i: any) => i.name === '屠神战盔',
        );
        return c?.bound === true ? true : null;
      },
      6_000,
      '屠神战盔 bound via ItemCommand::Bind',
    );

    // TC-05.7: Bag security password lock & unlock (财产锁)
    expect((await harness.snap()).bag.locked).toBe(false);
    await harness.tapHud('bag.lock_toggle');
    await answer('654321');
    await answer('654312'); // a typing mistake
    await harness.waitUntil(
      async () => ((await harness.snap())?.prompt?.msg?.includes('不一致') ? true : null),
      4_000,
      'the two passwords differ',
    );
    await harness.tapHud('prompt.confirm');
    expect((await harness.snap()).bag.locked).toBe(false);
    await harness.tapHud('bag.lock_toggle');
    await answer('654321');
    await answer('654321');
    await harness.waitUntil(
      async () => ((await harness.snap())?.bag?.locked === true ? true : null),
      6_000,
      'bag locked with password',
    );

    // Unlock bag with password
    await harness.tapHud('bag.lock_toggle');
    await answer('654321');
    await harness.waitUntil(
      async () => ((await harness.snap())?.bag?.locked === false ? true : null),
      6_000,
      'bag unlocked with password',
    );

    // TC-05.6b: 销毁 asks, then removes an item, also one that cannot be dropped.
    const bagItem = async (name: string) =>
      (((await harness.snap())?.bag?.items ?? []) as any[]).find((i) => i.name === name);
    const tapDestroy = async (name: string) => {
      await harness.tapHud(`bag.slot.${(await bagItem(name)).slot}`);
      await sleep(100);
      await harness.tapHud('bag.destroy_btn');
      await harness.waitForHud('prompt.confirm', 4_000);
      const prompt = JSON.stringify((await harness.snap()).prompt);
      expect(prompt).toContain('销毁「' + name + '」×' + (await bagItem(name)).qty);
      expect(prompt).toContain('整组永久删除');
    };
    await tapDestroy('木材');
    await harness.tapHud('prompt.cancel');
    await sleep(400);
    expect(await bagItem('木材')).toBeDefined();
    for (const name of ['木材', '金创药']) {
      await tapDestroy(name);
      await harness.tapHud('prompt.confirm');
      await harness.waitUntil(
        async () => ((await bagItem(name)) ? null : true),
        6_000,
        `${name} destroyed`,
      );
    }

    // TC-05.6c: a refusal is readable while the window is open, twice in a row,
    // clear of 关闭, and goes away by itself.
    const refusal = '物品已经认主，请使用生活技能销毁。';
    for (let attempt = 0; attempt < 2; attempt++) {
      await tapDestroy('青霜剑');
      await harness.tapHud('prompt.confirm');
      await harness.waitForNotice(refusal);
      const rects = await harness.hudMap();
      const [strip, close] = [rects['hud.notice'], rects['sheet.bag.close']];
      expect(strip[0] + strip[2]).toBeLessThanOrEqual(close[0]);
      expect(strip[1] + strip[3]).toBeLessThanOrEqual(rects['bag.equip.0'][1]);
      await harness.waitUntil(
        async () => ((await harness.hudMap())['hud.notice'] ? null : true),
        9_000,
        'the strip is gone again',
      );
    }
    expect(await bagItem('青霜剑')).toBeDefined();
    // An old line does not come back with the next window.
    await harness.tapHud('sheet.bag.close');
    await sleep(200);
    await harness.tapHud('menu.inventory');
    await harness.waitForHud('sheet.bag', 5_000);
    await sleep(400);
    expect((await harness.hudMap())['hud.notice']).toBeUndefined();

    // TC-05.6d: the life skill 销毁 is the way for a bound item.
    await harness.tapHud('bag.recycle');
    await harness.waitForHud('sheet.craft', 5_000);
    await harness.tapHud('sheet.craft.tab.make');
    await harness.tapHud('craft.op.20');
    await harness.tapHud(`craft.put.${(await bagItem('青霜剑')).slot}`);
    await harness.waitForHud('craft.unstage.0', 5_000);
    await harness.tapHud('craft.start');
    await harness.waitForHud('prompt.confirm', 4_000);
    expect(JSON.stringify((await harness.snap()).prompt)).toContain('生活技能销毁「青霜剑」×1');
    await harness.tapHud('prompt.confirm');
    await harness.waitUntil(
      async () => {
        const s = await harness.snap();
        const staged = ((s?.craft?.slots ?? []) as any[]).some((i) => i.name === '青霜剑');
        return !staged && !(await bagItem('青霜剑')) ? true : null;
      },
      15_000,
      'bound 青霜剑 destroyed by the life skill',
    );
    await harness.tapHud('sheet.craft.close');
    await harness.tapHud('menu.inventory');
    await harness.waitForHud('sheet.bag', 5_000);

    // TC-05.8: Equipment stat comparison tooltip (`bag.compare_card`) + native icon + 10-slot paper-doll swap
    const crownBeforeUnequip = ((await harness.snap()).bag.items as any[]).find(
      (i) => i.name === '屠神战盔',
    );
    expect(String(crownBeforeUnequip?.icon || '')).not.toBe('');
    expect(crownBeforeUnequip?.compare?.hasEquipped).toBe(true);
    expect(crownBeforeUnequip?.compare?.equippedName).toBe('迎风头盔');
    expect(crownBeforeUnequip?.hint?.length ?? 0).toBeGreaterThan(3);
    const petHint = JSON.stringify((await harness.snap())?.equip?.[9]?.item?.hint ?? []);
    expect(petHint).toContain('忠诚度');
    await harness.tapHud(`bag.slot.${crownBeforeUnequip.slot}`);
    await harness.waitForHud('bag.compare_card', 4_000);

    await harness.tapHud('bag.equip.0'); // 迎风头盔 in head slot 0
    await sleep(100);
    await harness.tapHud('bag.unequip');
    await harness.waitUntil(
      async () => {
        const eq0 = ((await harness.snap())?.equip ?? []).find((e: any) => e.slotIdx === 0);
        return eq0 && eq0.item === null ? true : null;
      },
      6_000,
      'head slot unequipped to bag',
    );

    const crownNow = ((await harness.snap()).bag.items as any[]).find((i) => i.name === '屠神战盔');
    await harness.tapHud(`bag.slot.${crownNow.slot}`);
    await sleep(100);
    await harness.tapHud('bag.equip_btn');
    await harness.waitUntil(
      async () => {
        const eq0 = ((await harness.snap())?.equip ?? []).find((e: any) => e.slotIdx === 0);
        return eq0?.item?.name === '屠神战盔' && eq0?.item?.enchant === 5 ? true : null;
      },
      6_000,
      '+5 屠神战盔 equipped into head slot 0',
    );

    // TC-05.9 & TC-05.10: Equipped divine pet (雪刃虎 in slot 9) -> unequip to bag -> rename -> re-equip!
    const petSlot = ((await harness.snap()).equip as any[]).find((e) => e.slotIdx === 9);
    expect(petSlot?.item?.name).toBe('雪刃虎');
    await harness.tapHud('bag.equip.9');
    await sleep(120);
    // A worn pet takes no name; the button says what to do.
    await harness.waitForHud('bag.pet_rename', 4_000);
    expect((await harness.hudTexts())['bag.pet_rename']).toContain('先卸下');
    await harness.tapHud('bag.unequip');
    const petInBag = await harness.waitUntil(
      async () =>
        (((await harness.snap())?.bag?.items ?? []) as any[]).find((i) => i.name === '雪刃虎') ??
        null,
      6_000,
      '雪刃虎 unequipped to bag for rename',
    );
    await sleep(150);
    await harness.tapHud(`bag.slot.${petInBag.slot}`);
    await sleep(120);
    await harness.waitForHud('bag.pet_rename', 4_000);
    await harness.tapHud('bag.pet_rename');
    await answer('赤焰白虎');
    await harness.waitUntil(
      async () => {
        const p = (((await harness.snap())?.bag?.items ?? []) as any[]).find(
          (i) => i.name === '雪刃虎',
        );
        return p?.petName === '赤焰白虎' ? true : null;
      },
      6_000,
      'pet renamed to 赤焰白虎 on server',
    );
    await harness.tapHud('bag.equip_btn');
    await harness.waitUntil(
      async () => {
        const p = ((await harness.snap())?.equip ?? []).find((e: any) => e.slotIdx === 9);
        return p?.item?.petName === '赤焰白虎' ? true : null;
      },
      6_000,
      'renamed 赤焰白虎 re-equipped into pet slot 9',
    );

    await harness.tapHud('sheet.bag.close');
    harness.assertNoJsExceptions();
  });

  it('TC-05.11: the bag keeps its place when its contents change', async () => {
    // Fill almost two pages so the last stack requires both paging and scrolling.
    await harness.launchApp({ clearData: true });
    await harness.loginExisting({ account: 'fullbag-account' });
    await harness.tapHud('menu.inventory');
    await harness.waitForHud('bag.slot.0', 5_000);
    await harness.tapHud('bag.next');
    await harness.waitForHud('bag.slot.40', 5_000);
    const rects = await harness.hudMap();
    expect(rects['bag.slot.0']).toBeUndefined();
    expect(rects['bag.slot.78']).toBeUndefined();
    const rowStep = rects['bag.slot.46'] ? rects['bag.slot.46'][3] : rects['bag.slot.40'][3];
    for (let i = 0; i < 6 && !(await harness.hudMap())['bag.slot.78']; i++) {
      await harness.swipeHud(await lastVisibleSlot(harness), 0, -rowStep * 2, 500);
      await sleep(900);
    }
    const before = await harness.waitForHud('bag.slot.78');
    const buns = async () =>
      (((await harness.snap())?.bag?.items ?? []) as any[]).reduce((sum, i) => sum + i.qty, 0);
    const count = await buns();

    // Act: pick an item, then split it: both build the window anew.
    await harness.tapHud('bag.slot.78');
    await sleep(400);
    const picked = (await harness.hudMap())['bag.slot.78'];
    await harness.tapHud('bag.split_btn');
    await answer('1');
    await harness.waitUntil(
      async () => ((await harness.snap()).bag.items.length === 80 ? true : null),
      6_000,
      'split into one more stack',
    );
    await sleep(400);

    // Assert
    expect(picked?.[1]).toBe(before[1]);
    expect((await harness.hudMap())['bag.slot.78']?.[1]).toBe(before[1]);
    expect((await harness.hudMap())['bag.slot.0']).toBeUndefined();
    expect((await harness.hudMap())['bag.slot.40']).toBeUndefined();
    expect(await buns()).toBe(count);
  });
});

/** The lowest bag cell in sight that shows most of its height. */
async function lastVisibleSlot(harness: MobileDeviceHarness): Promise<string> {
  const cells = Object.entries(await harness.hudMap()).filter(([id]) => /^bag\.slot\.\d+$/.test(id));
  const full = Math.max(...cells.map(([, r]) => r[3]));
  return cells
    .filter(([, r]) => r[3] > full * 0.8)
    .sort((a, b) => a[1][1] - b[1][1])
    .at(-1)![0];
}
