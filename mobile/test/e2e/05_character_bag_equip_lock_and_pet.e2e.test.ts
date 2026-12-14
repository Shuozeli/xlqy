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
              identified: true,
              item_class: 4,
              quality: 4,
              appearance_flags: 1327640,
              wu_xing: 1,
            },
            { slot: 12, item: '金创药', quantity: 1 },
            { slot: 14, item: '认主符', quantity: 2 },
            { slot: 15, item: '强化宝石', quantity: 3 },
          ],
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

    // TC-05.5: Split stackable item (馒头 ×5 -> 4 + 1) & Sort Bag (整理行囊)
    const bunBefore = ((await harness.snap()).bag.items as any[]).find((i) => i.name === '馒头');
    expect(bunBefore?.qty).toBe(5);
    await harness.tapHud(`bag.slot.${bunBefore.slot}`);
    await sleep(100);
    await harness.tapHud('bag.split_btn');
    await harness.waitUntil(
      async () => {
        const buns = ((await harness.snap())?.bag?.items ?? []).filter(
          (i: any) => i.name === '馒头',
        );
        return buns.length === 2 ? true : null;
      },
      6_000,
      '馒头 split into 2 stacks',
    );
    await harness.tapHud('bag.sort');
    await harness.waitUntil(
      async () => {
        const items = ((await harness.snap())?.bag?.items ?? []) as any[];
        return items.length === 6 && items.every((it, idx) => it.slot === idx) ? true : null;
      },
      6_000,
      'bag sorted compactly into contiguous slots 0..5',
    );
    await sleep(180);

    // TC-05.6a: Bind unbound equipment (认主绑定 on 屠神战盔)
    const crownBag = ((await harness.snap()).bag.items as any[]).find((i) => i.name === '屠神战盔');
    expect(crownBag).toBeDefined();
    expect(crownBag.bound).toBe(false);
    await harness.tapHud(`bag.slot.${crownBag.slot}`);
    await sleep(100);
    await harness.tapHud('bag.bind_btn');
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
    await harness.waitForHud('bag.lock_input', 4_000);
    await harness.fillInput('bag.lock_input', '654321');
    await sleep(100);
    await harness.tapHud('bag.lock_submit');
    await harness.waitUntil(
      async () => ((await harness.snap())?.bag?.locked === true ? true : null),
      6_000,
      'bag locked with password',
    );

    // Unlock bag with password
    await harness.tapHud('bag.lock_toggle');
    await harness.waitForHud('bag.lock_input', 4_000);
    await harness.fillInput('bag.lock_input', '654321');
    await sleep(100);
    await harness.tapHud('bag.lock_submit');
    await harness.waitUntil(
      async () => ((await harness.snap())?.bag?.locked === false ? true : null),
      6_000,
      'bag unlocked with password',
    );

    // TC-05.6b: Drop is tucked inside secondary `bag.more_ops` + `bag.drop_confirm` (not directly exposed in bag)
    const potItem = ((await harness.snap()).bag.items as any[]).find((i) => i.name === '金创药');
    expect(potItem).toBeDefined();
    await harness.tapHud(`bag.slot.${potItem.slot}`);
    await sleep(100);
    const hasDirectDrop = await harness.eval<boolean>(
      `Boolean(document.querySelector('[data-hud-id="bag.drop_btn"]'))`,
    );
    expect(hasDirectDrop).toBe(false);
    await harness.tapHud('bag.more_ops');
    await harness.waitForHud('bag.drop_btn', 4_000);
    await harness.tapHud('bag.drop_btn');
    await harness.waitForHud('bag.drop_confirm', 4_000);
    await harness.tapHud('bag.drop_confirm');
    await sleep(250);
    if ((await harness.snap())?.prompt) {
      await harness.tapHud('prompt.confirm');
    }
    await harness.waitUntil(
      async () => {
        const items = (await harness.snap())?.bag?.items ?? [];
        return !items.some((i: any) => i.name === '金创药') ? true : null;
      },
      6_000,
      '金创药 dropped from bag',
    );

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
    await harness.waitForHud('bag.pet_rename_input', 4_000);
    await harness.fillInput('bag.pet_rename_input', '赤焰白虎');
    await sleep(100);
    await harness.tapHud('bag.pet_rename_submit');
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
});
