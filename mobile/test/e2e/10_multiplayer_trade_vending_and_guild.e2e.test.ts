import { afterAll, beforeAll, describe, expect, it } from 'vitest';
import { MobileDeviceHarness, sleep } from './harness';

const SUITE_10_WORLD = {
  format: 'xlqy-test-world',
  id: 'mobile/multiplayer-trade-vending-guild',
  random_seed: 261010,
  clock: { kind: 'system' },
  accounts: [
    {
      id: 'merchant-account-a',
      password: { kind: 'test-default' },
      characters: [
        {
          id: 'merchant-a',
          name: '宗主豪商甲',
          archetype: 'fresh-character',
          profession: 'taoist',
          gender: 'male',
          level: 90,
          ascension: 3,
          fame: 80,
          currencies: { gold: 50000 },
          location: { map: '杭州城', x: 8142, y: 7777 },
          bag: [
            { slot: 0, item: '止血散', quantity: 3 },
            { slot: 1, item: '金鳞刀', quantity: 1 },
          ],
        },
      ],
    },
    {
      id: 'merchant-account-b',
      password: { kind: 'test-default' },
      characters: [
        {
          id: 'merchant-b',
          name: '游侠顾客乙',
          archetype: 'fresh-character',
          profession: 'scholar',
          gender: 'female',
          level: 90,
          ascension: 3,
          fame: 60,
          currencies: { gold: 50000 },
          location: { map: '杭州城', x: 8196, y: 7777 },
          bag: [
            { slot: 0, item: '馒头', quantity: 4 },
            { slot: 1, item: '益元丹', quantity: 2 },
          ],
        },
      ],
    },
  ],
  guilds: [],
};

describe('10 · Two-Client Economy & Sect: Face-to-Face Trade, Player Stall Vending + Guestbook & Full Guild Lifecycle', () => {
  const harness = new MobileDeviceHarness();

  beforeAll(async () => {
    await harness.start({
      worldJson: SUITE_10_WORLD,
      recordSlug: 'e2e_10_multiplayer_trade_vending_guild',
    });
  });

  afterAll(async () => {
    await harness.stop();
  });

  it('TC-10.1..10.11: cancels & completes atomic trades, runs seller/buyer stall vending + message board, and executes full Guild lifecycle', async () => {
    await harness.launchApp({ clearData: true });
    await harness.loginExisting({ account: 'merchant-account-a' });

    const peer = await harness.spawnPeer();
    await peer.loginExisting({ account: 'merchant-account-b' });

    // ── Part 1: Face-to-Face Trade (Cancel + Atomic Completion) ─────────────
    await harness.tapHud('menu.more');
    await harness.tapHud('more.social');
    await harness.waitForHud('sheet.social', 5_000);
    await harness.tapHud('sheet.social.tab.nearby');
    await harness.waitUntil(
      async () =>
        ((await harness.snap())?.social?.nearby ?? []).some((p: any) => p.name === '游侠顾客乙')
          ? true
          : null,
      8_000,
      '游侠顾客乙 in nearby list',
    );

    // TC-10.1 & TC-10.2: Open trade & cancel mid-trade safely (zero item/gold loss)
    await harness.tapHud('social.nearby_trade.0');
    const tradeInvite1 = await peer.waitUntil(
      async () => (await peer.snap())?.prompt ?? null,
      8_000,
      'peer received trade invite #1',
    );
    await peer.act('prompt_decide', `${tradeInvite1.subKind}:${tradeInvite1.target}`, 1);
    await harness.waitUntil(
      async () => ((await harness.snap())?.social?.trade?.active === true ? true : null),
      8_000,
      'trade session #1 active',
    );
    await harness.tapHud('trade.add_bag.0'); // stage 止血散
    await sleep(200);
    await harness.tapHud('trade.cancel');
    await harness.waitUntil(
      async () => ((await harness.snap())?.social?.trade?.active === false ? true : null),
      6_000,
      'trade #1 cancelled cleanly',
    );
    expect(
      ((await harness.snap()).bag.items as any[]).some((i) => i.name === '止血散' && i.qty === 3),
    ).toBe(true);

    // TC-10.3: Re-open trade -> stage items + gold on both sides -> Lock -> Confirm atomic swap!
    await harness.tapHud('sheet.social.tab.nearby');
    await sleep(150);
    await harness.tapHud('social.nearby_trade.0');
    const tradeInvite2 = await peer.waitUntil(
      async () => (await peer.snap())?.prompt ?? null,
      8_000,
      'peer received trade invite #2',
    );
    await peer.act('prompt_decide', `${tradeInvite2.subKind}:${tradeInvite2.target}`, 1);
    await harness.waitUntil(
      async () => ((await harness.snap())?.social?.trade?.active === true ? true : null),
      8_000,
      'trade session #2 active',
    );

    const goldA0 = (await harness.snap()).hero.gold as number;
    await harness.tapHud('trade.add_bag.0'); // A offers 止血散 ×3
    await harness.fillInput('trade.gold_input', '600');
    await sleep(80);
    await harness.tapHud('trade.gold_set'); // A offers 600 gold

    await peer.act('trade_add', '', 0, -1); // B offers 馒头 ×4
    await peer.act('trade_gold', '', 200); // B offers 200 gold
    await sleep(250);

    await harness.tapHud('trade.lock');
    await peer.act('trade_lock');
    await harness.waitUntil(
      async () => {
        const t = (await harness.snap())?.social?.trade;
        return t?.mineLocked && t?.theirsLocked ? true : null;
      },
      6_000,
      'both parties locked trade',
    );

    await harness.tapHud('trade.confirm');
    await peer.act('trade_confirm');
    await harness.waitUntil(
      async () => {
        const s = await harness.snap();
        const gotBuns = (s?.bag?.items ?? []).some((i: any) => i.name === '馒头' && i.qty === 4);
        return !s?.social?.trade?.active && gotBuns && s.hero.gold === goldA0 - 600 + 200
          ? true
          : null;
      },
      8_000,
      'atomic trade completed: items & gold exchanged',
    );
    if (await harness.eval<boolean>(`Boolean(document.querySelector('[data-hud-id="sheet.social"]'))`)) {
      await harness.tapHud('sheet.social.close');
    }

    // ── Part 2: Player Stall Vending + Buyer Purchase + Stall Message Board ─
    // Peer steps 280px east (> 128px stall-clearance radius, inside 1024px view range)
    await peer.act('walk_to', '', 8420, 7777);
    await peer.waitUntil(
      async () => (Math.abs(((await peer.snap())?.hero?.x ?? 0) - 8142) >= 160 ? true : null),
      8_000,
      'peer stepped outside 128px stall-clearance radius',
    );

    // TC-10.4: Android opens VendingSeller, stages 金鳞刀, sets price 1200 & ad, and starts stall!
    await harness.tapHud('menu.more');
    await harness.tapHud('more.vending');
    await harness.waitForHud('sheet.vending', 5_000);

    const bladeInBag = ((await harness.snap()).bag.items as any[]).find(
      (i) => i.name === '金鳞刀',
    );
    expect(bladeInBag).toBeDefined();
    await harness.tapHud(`vending.bag.${bladeInBag.slot}`);
    await harness.waitUntil(
      async () => (((await harness.snap())?.vending?.saleItems ?? []).length === 1 ? true : null),
      5_000,
      '金鳞刀 staged in stall',
    );
    await harness.fillInput('vending.price_input', '1200');
    await sleep(80);
    const stagedSlot = (await harness.snap()).vending.saleItems[0].slot as number;
    await harness.tapHud(`vending.set_price.${stagedSlot}`);
    await harness.fillInput('vending.ad_input', '名刀特卖');
    await sleep(80);
    await harness.tapHud('vending.ad_set');
    await sleep(120);
    await harness.tapHud('vending.toggle'); // 🏮 开始摆摊!
    await harness.waitUntil(
      async () => ((await harness.snap())?.vending?.onSale === true ? true : null),
      6_000,
      'seller stall active (onSale === true)',
    );

    // TC-10.5 & TC-10.6: Peer browses stall, leaves a guestbook message, and buys 金鳞刀 for 1200 gold!
    const sellerEntityId = await peer.waitUntil(
      async () => {
        const nb = (await peer.snap())?.social?.nearby ?? [];
        const seller = nb.find((p: any) => p.name === '宗主豪商甲' && p.onSale);
        return seller ? (seller.id as string) : null;
      },
      8_000,
      'peer sees 宗主豪商甲 stall onSale',
    );
    const sellerGoldPreSale = (await harness.snap()).hero.gold as number;
    await peer.act('vending_view', sellerEntityId);
    const listingSlot = await peer.waitUntil(
      async () => {
        const listings = (await peer.snap())?.vending?.buyer?.listings ?? [];
        return listings.length > 0 ? (listings[0].slot as number) : null;
      },
      8_000,
      'peer loaded stall listings',
    );
    await peer.act('vending_words_open', sellerEntityId);
    await sleep(150);
    await peer.act('vending_word_post', `${sellerEntityId}:好刀实惠赞一个`);
    await sleep(250);
    await peer.act('vending_buy', sellerEntityId, listingSlot, 1);

    await harness.waitUntil(
      async () => ((await harness.snap())?.hero?.gold === sellerGoldPreSale + 1200 ? true : null),
      8_000,
      'seller received 1200 gold from stall purchase',
    );

    // Seller checks Stall Message Board, sees buyer comment, deletes it, and closes stall! (TC-10.6)
    await harness.tapHud('sheet.vending.tab.words');
    await harness.waitUntil(
      async () =>
        ((await harness.snap())?.vending?.words?.rows ?? []).some((w: any) =>
          String(w.word).includes('好刀实惠'),
        )
          ? true
          : null,
      8_000,
      'seller sees buyer guestbook comment',
    );
    await harness.tapHud('vending.word_del.0');
    await harness.waitUntil(
      async () => (((await harness.snap())?.vending?.words?.rows ?? []).length === 0 ? true : null),
      6_000,
      'seller deleted stall guestbook comment',
    );
    await harness.tapHud('sheet.vending.tab.seller');
    await sleep(120);
    await harness.tapHud('vending.toggle'); // ■ 收摊歇业!
    await harness.waitUntil(
      async () => ((await harness.snap())?.vending?.onSale === false ? true : null),
      6_000,
      'stall closed cleanly',
    );
    await harness.tapHud('sheet.vending.close');
    await sleep(200);

    // ── Part 3: Full Guild Lifecycle (TC-10.7 .. TC-10.11) ──────────────────
    await harness.tapHud('menu.more');
    await harness.tapHud('more.guild');
    await harness.waitForHud('sheet.social', 5_000);

    // TC-10.7: Create new Guild ("云霄剑宗") & non-member inspects via SeeGroup!
    await harness.fillInput('guild.create_input', '云霄剑宗');
    await sleep(80);
    await harness.tapHud('guild.create_btn');
    await harness.waitUntil(
      async () =>
        (await harness.snap())?.social?.guild?.joined === true &&
        (await harness.snap())?.social?.guild?.name === '云霄剑宗'
          ? true
          : null,
      8_000,
      'created guild 云霄剑宗 as Master',
    );

    await peer.act('guild_inspect', '宗主豪商甲');
    await peer.waitUntil(
      async () =>
        (await peer.snap())?.social?.inspectedGuild?.name === '云霄剑宗' ? true : null,
      8_000,
      'outsider peer inspected 云霄剑宗 via GuildInspect',
    );

    // Donate 500 gold to guild treasury first (member admission costs 100 treasury gold!)
    const moneyBefore = (await harness.snap()).social.guild.money as number;
    await harness.tapHud('guild.donate');
    await harness.waitUntil(
      async () => ((await harness.snap())?.social?.guild?.money === moneyBefore + 500 ? true : null),
      6_000,
      'donated 500 gold to guild treasury',
    );

    // TC-10.8: Master invites 游侠顾客乙 -> peer accepts -> joins guild!
    await harness.fillInput('guild.notice_input', '游侠顾客乙');
    await sleep(80);
    await harness.tapHud('guild.invite_btn');
    const guildInvite = await peer.waitUntil(
      async () => (await peer.snap())?.prompt ?? null,
      8_000,
      'peer received guild invitation',
    );
    await peer.act('prompt_decide', `${guildInvite.subKind}:${guildInvite.target}`, 1);
    await harness.waitUntil(
      async () =>
        ((await harness.snap())?.social?.guild?.members ?? []).some(
          (m: any) => m.name === '游侠顾客乙',
        )
          ? true
          : null,
      8_000,
      '游侠顾客乙 joined 云霄剑宗',
    );

    // TC-10.9: Publish guild notice & delete guild notice!
    await harness.fillInput('guild.notice_input', '今晚八点宗门集结');
    await sleep(80);
    await harness.tapHud('guild.notice_pub');
    await harness.waitUntil(
      async () =>
        ((await harness.snap())?.social?.guild?.notices ?? []).some((n: any) =>
          String(n.text).includes('今晚八点'),
        )
          ? true
          : null,
      6_000,
      'guild notice published',
    );
    await harness.tapHud('guild.notice_del.0');
    await harness.waitUntil(
      async () => (((await harness.snap())?.social?.guild?.notices ?? []).length === 0 ? true : null),
      6_000,
      'guild notice deleted',
    );
    // The member rows move up once the notice row is gone: wait for the sheet
    // to report its new layout before tapping a member button by position.
    await harness.waitUntil(
      async () => ((await harness.hudMap())['guild.notice_del.0'] ? null : true),
      3_000,
      'notice row removed from the guild sheet',
    );

    // TC-10.10: Assign Rank ("长老") and Assign Title ("护法先锋")!
    const peerMember = ((await harness.snap()).social.guild.members as any[]).find(
      (m) => m.name === '游侠顾客乙',
    );
    await harness.tapHud(`guild.rank.${peerMember.idx}`);
    await harness.waitUntil(
      async () => {
        const m = ((await harness.snap())?.social?.guild?.members ?? []).find(
          (x: any) => x.name === '游侠顾客乙',
        );
        return m?.rank === '长老' ? true : null;
      },
      6_000,
      'assigned guild rank 长老',
    );
    await harness.tapHud(`guild.title.${peerMember.idx}`);
    await harness.waitUntil(
      async () => {
        const m = ((await harness.snap())?.social?.guild?.members ?? []).find(
          (x: any) => x.name === '游侠顾客乙',
        );
        return m?.title === '护法先锋' ? true : null;
      },
      6_000,
      'assigned custom guild title 护法先锋',
    );

    // TC-10.11: Kick member -> re-apply & approve -> Transfer Master -> Leave Guild!
    await harness.tapHud(`guild.kick.${peerMember.idx}`);
    await harness.waitUntil(
      async () => (((await harness.snap())?.social?.guild?.memberCount ?? 0) === 1 ? true : null),
      6_000,
      'kicked member from guild',
    );

    await peer.act('guild_apply', '宗主豪商甲');
    const guildApply = await harness.waitUntil(
      async () => (await harness.snap())?.prompt ?? null,
      8_000,
      'master received GuildApply prompt',
    );
    expect(guildApply.subKind).toBe('guild_apply');
    await harness.tapHud('prompt.accept');
    await harness.waitUntil(
      async () => (((await harness.snap())?.social?.guild?.memberCount ?? 0) === 2 ? true : null),
      8_000,
      're-admitted member via GuildApply',
    );

    await harness.act('guild_transfer', '游侠顾客乙');
    await harness.waitUntil(
      async () => ((await harness.snap())?.social?.guild?.master === '游侠顾客乙' ? true : null),
      6_000,
      'transferred Guild Master to 游侠顾客乙',
    );
    await harness.tapHud('guild.leave');
    await harness.waitUntil(
      async () => ((await harness.snap())?.social?.guild?.joined === false ? true : null),
      6_000,
      'former master left guild cleanly',
    );

    await harness.tapHud('sheet.social.close');
    peer.close();
    harness.assertNoJsExceptions();
  });
});
