import { afterAll, beforeAll, describe, expect, it } from 'vitest';
import { MobileDeviceHarness, sleep } from './harness';

const SUITE_07_WORLD = {
  format: 'xlqy-test-world',
  id: 'mobile/shops-cashshop-warehouse',
  random_seed: 260707,
  clock: { kind: 'system' },
  accounts: [
    {
      id: 'economy-account',
      password: { kind: 'test-default' },
      characters: [
        {
          id: 'economy-player',
          name: '商贾掌柜甲',
          archetype: 'fresh-character',
          profession: 'taoist',
          gender: 'female',
          level: 90,
          ascension: 3,
          currencies: {
            gold: 50000,
            stored_gold: 3000,
            item_gold: 200,
          },
          location: { map: '杭州城', x: 6627, y: 8458 },
          equipment: [{ slot: 'weapon', item: '青霜剑', wear: 1 }],
          bag: [
            { slot: 0, item: '奇门遁甲符', quantity: 1 },
            { slot: 1, item: '金鳞刀', wear: 1, identified: true },
            { slot: 2, item: '虎影刀', item_class: 2, quality: 2, identified: false },
            { slot: 3, item: '馒头', quantity: 4 },
            { slot: 4, item: '虎影刀', item_class: 1, quality: 1, identified: false },
            { slot: 5, item: '金鳞刀', wear: 1, identified: true },
          ],
          store: [
            { slot: 5, item: '益元丹', quantity: 6 },
            { slot: 9, item: '馒头', quantity: 2 },
          ],
        },
      ],
    },
  ],
  guilds: [],
};

describe('07 · NPC Shop Buy/Sell/Repair/Identify, Cash Shop (藏珍阁) & Bank Warehouse', () => {
  const harness = new MobileDeviceHarness();

  beforeAll(async () => {
    await harness.start({
      worldJson: SUITE_07_WORLD,
      recordSlug: 'e2e_07_shops_cashshop_warehouse',
    });
  });

  afterAll(async () => {
    await harness.stop();
  });

  async function openNpcService(npcName: string, waitField: 'shop' | 'storage'): Promise<void> {
    const npcId = await harness.waitUntil(
      async () => {
        const r = await harness.renderReport();
        const ent = (r.entities ?? []).find((e: any) => e.name === npcName);
        return ent?.id ? (ent.id as string) : null;
      },
      8_000,
      `nearby NPC ${npcName}`,
    );
    await harness.act('interact', npcId);
    const deadline = Date.now() + 15_000;
    while (Date.now() < deadline) {
      const s = await harness.snap();
      if (waitField === 'shop' && s?.shop) return;
      if (waitField === 'storage' && s?.storage?.open) return;
      const convo = s?.convo;
      if (convo) {
        const choices = (convo.choices ?? []) as Array<{ idx: number; label: string }>;
        const prevSig = JSON.stringify([convo.page, convo.text, choices]);
        if (choices.length > 0) {
          await harness.tapHud('dialogue.choice.0');
        } else {
          await harness.tapHud('dialogue.continue');
        }
        await harness.waitUntil(
          async () => {
            const nx = await harness.snap();
            if (waitField === 'shop' && nx?.shop) return true;
            if (waitField === 'storage' && nx?.storage?.open) return true;
            const nc = nx?.convo;
            if (!nc) return true;
            return JSON.stringify([nc.page, nc.text, nc.choices ?? []]) !== prevSig ? true : null;
          },
          6_000,
          `${npcName} dialogue advanced`,
        );
      } else {
        await sleep(180);
      }
    }
    await harness.waitUntil(
      async () => {
        const s = await harness.snap();
        return waitField === 'shop' ? Boolean(s?.shop) : Boolean(s?.storage?.open);
      },
      6_000,
      `${npcName} opened ${waitField} sheet`,
    );
  }

  const bagItems = async (): Promise<any[]> => (await harness.snap())?.bag?.items ?? [];
  const storeItems = async (): Promise<any[]> => (await harness.snap())?.storage?.items ?? [];

  async function closePrompt(button: 'prompt.confirm' | 'prompt.cancel'): Promise<void> {
    await harness.tapHud(button);
    await harness.waitUntil(
      async () => ((await harness.snap())?.prompt ? null : true),
      4_000,
      `${button} closed the question`,
    );
  }

  it('TC-07.1..07.9: buys single/bulk from NPC shop, sells/repairs/identifies gear, buys from 藏珍阁 with 元宝, and transfers items & gold in 钱庄仓库', async () => {
    await harness.launchApp({ clearData: true });
    await harness.loginExisting({ account: 'economy-account' });

    // Open 铁铺掌柜 shop right beside (6627, 8458)
    await openNpcService('铁铺掌柜', 'shop');
    await harness.waitForHud('sheet.shop', 5_000);

    // TC-07.1a: Buy 1 equipment item with gold from 铁铺掌柜
    const gold0 = (await harness.snap()).hero.gold as number;
    const bagCount0 = ((await harness.snap()).bag.items as any[]).length;
    // The first tap only asks; 取消 buys nothing.
    await harness.tapHud('shop.buy.0');
    await harness.waitForHud('prompt.total', 4_000);
    await closePrompt('prompt.cancel');
    await sleep(400);
    expect((await harness.snap()).hero.gold).toBe(gold0);
    await harness.tapHud('shop.buy.0');
    await harness.waitForHud('prompt.total', 4_000);
    await closePrompt('prompt.confirm');
    await harness.waitUntil(
      async () => ((await harness.snap())?.hero?.gold < gold0 ? true : null),
      6_000,
      'single shop purchase deducted gold',
    );
    expect(((await harness.snap()).bag.items as any[]).length).toBeGreaterThan(bagCount0);

    // Switch to Sell / Identify / Single-Repair tab first so single-repair runs BEFORE repair_all!
    await harness.tapHud('sheet.shop.tab.sell');
    await sleep(150);

    // TC-07.4: Identify unidentified 虎影刀 in bag
    const unidItem = ((await harness.snap()).bag.items as any[]).find(
      (i) => i.name === '虎影刀' && i.unidentified === true,
    );
    expect(unidItem).toBeDefined();
    await harness.tapHud(`shop.identify.${unidItem.slot}`);
    await harness.waitUntil(
      async () => {
        const it = ((await harness.snap())?.bag?.items ?? []).find(
          (i: any) => i.slot === unidItem.slot,
        );
        return it && it.unidentified === false ? true : null;
      },
      6_000,
      'unidentified 虎影刀 identified via shop.identify',
    );

    // 全部鉴定 takes the rest
    await harness.tapHud('shop.identify_all');
    await harness.waitUntil(
      async () => ((await bagItems()).every((i) => i.unidentified !== true) ? true : null),
      6_000,
      'every item identified via shop.identify_all',
    );

    // TC-07.3a: Single-item repair on worn 金鳞刀 in bag (wear: 1 -> full)
    const wornBagBlade = ((await harness.snap()).bag.items as any[]).find(
      (i) => i.name === '金鳞刀' && i.wear === 1,
    );
    expect(wornBagBlade).toBeDefined();
    await harness.tapHud(`shop.repair_bag.${wornBagBlade.slot}`);
    await harness.waitUntil(
      async () => {
        const it = ((await harness.snap())?.bag?.items ?? []).find(
          (i: any) => i.slot === wornBagBlade.slot,
        );
        return it && it.wear > 1 ? true : null;
      },
      6_000,
      'worn bag 金鳞刀 repaired via shop.repair_bag',
    );

    // TC-07.3b: one worn piece, 青霜剑 (wear: 1 -> full); the other blade stays damaged
    const wornWeaponBefore = ((await harness.snap()).equip as any[]).find((e) => e.slotIdx === 7)?.item;
    expect(wornWeaponBefore.wear).toBe(1);
    await harness.tapHud('shop.repair_worn.7');
    await harness.waitUntil(
      async () => {
        const w = ((await harness.snap())?.equip ?? []).find((e: any) => e.slotIdx === 7)?.item;
        return w && w.wear > 1 ? true : null;
      },
      6_000,
      'shop.repair_worn restored equipped weapon durability',
    );
    const secondBlade = (await bagItems()).find((i) => i.name === '金鳞刀' && i.wear === 1);
    expect(secondBlade).toBeDefined();
    await harness.tapHud('shop.repair_all');
    await harness.waitUntil(
      async () =>
        (await bagItems()).some((i) => i.slot === secondBlade.slot && i.wear > 1) ? true : null,
      6_000,
      'shop.repair_all repaired the last damaged item',
    );
    await harness.waitUntil(
      async () =>
        (await harness.hudTexts())['shop.repair_all']?.includes('没有要修理的') ? true : null,
      4_000,
      'nothing is left to repair',
    );

    // Part of a stack: 1 of the 4 馒头
    const buns = (await bagItems()).find((i) => i.name === '馒头');
    await harness.tapHud(`shop.sell_part.${buns.slot}`);
    await harness.waitForHud('shop.sell_part_input', 4_000);
    await harness.fillInput('shop.sell_part_input', '1');
    await sleep(100);
    await harness.tapHud('shop.sell_part_ok');
    await harness.waitUntil(
      async () => {
        const left = (await bagItems()).filter((i) => i.name === '馒头').map((i) => i.qty);
        return left.length === 1 && left[0] === 3 ? true : null; // split off, then sold
      },
      6_000,
      'sold 1 of 4 馒头',
    );
    await sleep(1_100); // the shop takes one sale a second

    // TC-07.2: Sell bag item for gold
    const goldBeforeSell = (await harness.snap()).hero.gold as number;
    await harness.tapHud(`shop.sell.${wornBagBlade.slot}`);
    await harness.waitUntil(
      async () => ((await harness.snap())?.hero?.gold > goldBeforeSell ? true : null),
      6_000,
      'sold 金鳞刀 for gold',
    );

    // 出售 in the bag works while the shop is open; closing the bag returns to it
    await sleep(1_100);
    await harness.tapHud('shop.open_bag');
    await harness.waitForHud('sheet.bag', 5_000);
    await harness.tapHud(`bag.slot.${secondBlade.slot}`);
    await harness.tapHud('bag.sell_btn');
    await harness.waitUntil(
      async () => ((await bagItems()).some((i) => i.slot === secondBlade.slot) ? null : true),
      6_000,
      'sold the second 金鳞刀 from the bag',
    );
    await harness.tapHud('bag.back_to_shop');
    await harness.waitForHud('sheet.shop', 5_000);
    await harness.tapHud('sheet.shop.close');
    await sleep(250);

    // TC-07.5 & TC-07.6: Open 藏珍阁 (Cash Shop) from More menu -> choose 符纸 -> buy 土地神符 with 元宝!
    const itemGold0 = (await harness.snap()).hero.itemGold as number;
    expect(itemGold0).toBe(200);
    await harness.tapHud('menu.more');
    await harness.tapHud('more.shop_cash');
    await harness.waitUntil(
      async () => (((await harness.snap())?.convo?.choices ?? []).length > 0 ? true : null),
      6_000,
      '藏珍阁 category menu opened',
    );
    const talismanCat = ((await harness.snap()).convo.choices as any[]).find((c) =>
      c.label.includes('符纸'),
    );
    expect(talismanCat).toBeDefined();
    await harness.tapHud(`dialogue.choice.${talismanCat.idx}`);
    await harness.waitForHud('sheet.shop', 6_000);

    const earthEntry = ((await harness.snap()).shop.items as any[]).find(
      (it) => it.name === '土地神符',
    );
    expect(earthEntry).toBeDefined();
    // 藏珍阁 does not buy from players
    expect((await harness.hudMap())['sheet.shop.tab.sell']).toBeUndefined();
    await harness.tapHud(`shop.buy.${earthEntry.idx}`); // 1× 土地神符 (10 元宝)
    await harness.waitForHud('prompt.input', 4_000);
    await sleep(400);
    expect((await harness.snap()).hero.itemGold).toBe(itemGold0); // one tap spends nothing
    await harness.fillInput('prompt.input', '9999');
    await harness.waitUntil(
      async () => ((await harness.hudTexts())['prompt.total']?.includes('元宝不够') ? true : null),
      3_000,
      'the total says the 元宝 do not suffice',
    );
    await harness.fillInput('prompt.input', '1');
    await sleep(100);
    await closePrompt('prompt.confirm');
    await harness.waitUntil(
      async () => {
        const s = await harness.snap();
        const hasEarthTalisman = (s?.bag?.items ?? []).some((i: any) => i.name === '土地神符');
        return s.hero.itemGold < itemGold0 && hasEarthTalisman ? true : null;
      },
      6_000,
      'cash shop single purchase deducted itemGold and granted 土地神符',
    );
    // Bulk ×5 purchase on stackable 土地神符 (TC-07.1b & TC-07.6)
    const itemGold1 = (await harness.snap()).hero.itemGold as number;
    await harness.tapHud(`shop.buy.${earthEntry.idx}`);
    await harness.waitForHud('prompt.input', 4_000);
    await harness.fillInput('prompt.input', '5');
    const fiveCost = String(earthEntry.price * 5);
    await harness.waitUntil(
      async () => ((await harness.hudTexts())['prompt.total']?.includes(fiveCost) ? true : null),
      3_000,
      'the total follows the typed quantity',
    );
    await closePrompt('prompt.confirm');
    await harness.waitUntil(
      async () => {
        const s = await harness.snap();
        const talisman = (s?.bag?.items ?? []).find((i: any) => i.name === '土地神符');
        return s.hero.itemGold === itemGold1 - earthEntry.price * 5 && talisman?.qty === 6 ? true : null;
      },
      6_000,
      'bulk ×5 shop purchase granted 5 more 土地神符',
    );
    await harness.tapHud('sheet.shop.close');
    await sleep(250);

    // TC-07.7, TC-07.8 & TC-07.9: Teleport to 仓库管理员 via 奇门遁甲符 and test Bank Warehouse items + gold!
    await harness.tapHud('menu.inventory');
    await harness.waitForHud('sheet.bag', 5_000);
    const qimen = ((await harness.snap()).bag.items as any[]).find((i) => i.name === '奇门遁甲符');
    await harness.tapHud(`bag.slot.${qimen.slot}`);
    await sleep(100);
    await harness.tapHud('bag.use_btn');
    await harness.tapHud('sheet.bag.close');

    await harness.waitForHud('dialogue.input', 6_000);
    await harness.fillInput('dialogue.input', '仓库管理员');
    await sleep(100);
    await harness.tapHud('dialogue.submit');
    await sleep(400);

    await openNpcService('仓库管理员', 'storage');
    await harness.waitForHud('sheet.storage', 6_000);

    // Deposit 馒头 into 64-slot warehouse (TC-07.7)
    const bunInBag = ((await harness.snap()).bag.items as any[]).find((i) => i.name === '馒头');
    expect(bunInBag).toBeDefined();
    await harness.tapHud(`storage.bag.${bunInBag.slot}`);
    await harness.waitUntil(
      async () => {
        const stored = (await storeItems()).filter((i) => i.name === '馒头');
        return stored.length === 1 && stored[0].slot === 9 && stored[0].qty === 5 ? true : null;
      },
      6_000,
      '馒头 joined the stack in the warehouse',
    );

    // Withdraw 益元丹 from warehouse slot 5 into bag (TC-07.8)
    const pillInStore = ((await harness.snap()).storage.items as any[]).find(
      (i) => i.name === '益元丹',
    );
    expect(pillInStore).toBeDefined();
    await harness.tapHud(`storage.slot.${pillInStore.slot}`);
    await harness.waitUntil(
      async () => {
        const bItems = (await harness.snap())?.bag?.items ?? [];
        return bItems.some((i: any) => i.name === '益元丹') ? true : null;
      },
      6_000,
      '益元丹 withdrawn from warehouse to bag',
    );

    // 选格移动: pick up, then tap the slot to put it in; also inside the warehouse
    const pillSlot = (await bagItems()).find((i) => i.name === '益元丹').slot as number;
    await harness.tapHud('storage.move_toggle');
    await harness.tapHud(`storage.bag.${pillSlot}`);
    await harness.waitUntil(
      async () => ((await harness.hudTexts())['pick.help']?.includes('益元丹') ? true : null),
      3_000,
      '益元丹 in the hand',
    );
    await harness.tapHud('storage.slot.7');
    const pillAt = async (slot: number) =>
      (await storeItems()).some((i) => i.name === '益元丹' && i.slot === slot) ? true : null;
    await harness.waitUntil(() => pillAt(7), 6_000, '益元丹 stored in slot 7');
    await harness.tapHud('storage.slot.7');
    await harness.tapHud('storage.slot.9');
    await harness.waitUntil(() => pillAt(9), 6_000, '益元丹 and 馒头 changed places');
    expect((await storeItems()).find((i) => i.name === '馒头')?.slot).toBe(7);
    await harness.tapHud('storage.move_toggle');

    // Deposit & withdraw silver in warehouse (TC-07.9)
    const storeGold0 = (await harness.snap()).storage.storeGold as number;
    const pocketGold0 = (await harness.snap()).hero.gold as number;
    await harness.fillInput('storage.gold_input', '1500');
    await sleep(100);
    await harness.tapHud('storage.deposit_gold');
    await harness.waitUntil(
      async () => {
        const s = await harness.snap();
        return s?.storage?.storeGold === storeGold0 + 1500 && s?.hero?.gold === pocketGold0 - 1500
          ? true
          : null;
      },
      6_000,
      'deposited 1500 gold into warehouse',
    );

    await harness.fillInput('storage.gold_input', '800');
    await sleep(100);
    await harness.tapHud('storage.withdraw_gold');
    await harness.waitUntil(
      async () => {
        const s = await harness.snap();
        return s?.storage?.storeGold === storeGold0 + 700 ? true : null;
      },
      6_000,
      'withdrew 800 gold from warehouse',
    );

    await harness.tapHud('sheet.storage.close');
    harness.assertNoJsExceptions();
  });
});
