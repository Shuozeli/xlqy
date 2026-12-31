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
            { slot: 1, item: '益元丹', quantity: 5 },
          ],
        },
      ],
    },
  ],
  guilds: [],
};

/** The question on screen, once it is the one expected. */
async function question(harness: MobileDeviceHarness, text: string): Promise<any> {
  return harness.waitUntil(
    async () => {
      const prompt = (await harness.snap())?.prompt;
      return prompt && String(prompt.msg).includes(text) ? prompt : null;
    },
    6_000,
    `question "${text}"`,
  );
}

/** Type into the open question and press 确定. */
async function answer(harness: MobileDeviceHarness, text: string, typed: string): Promise<void> {
  await question(harness, text);
  await harness.fillInput('prompt.input', typed);
  await sleep(80);
  await harness.tapHud('prompt.confirm');
  await harness.waitUntil(
    async () => ((await harness.snap())?.prompt ? null : true),
    6_000,
    `question "${text}" answered`,
  );
}

async function openNearby(harness: MobileDeviceHarness): Promise<void> {
  await harness.tapHud('menu.more');
  await harness.tapHud('more.social');
  await harness.waitForHud('sheet.social', 5_000);
  await harness.tapHud('sheet.social.tab.nearby');
  await sleep(150);
}

async function tradeActive(harness: MobileDeviceHarness, active: boolean): Promise<void> {
  await harness.waitUntil(
    async () => ((await harness.snap())?.social?.trade?.active === active ? true : null),
    8_000,
    `trade active = ${active}`,
  );
}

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
    await harness.waitUntil(
      async () => (((await harness.snap())?.social?.trade?.mineItems ?? []).length === 1 ? true : null),
      5_000,
      '止血散 offered',
    );
    // A tap on the offered item takes it back; the trade goes on.
    await harness.tapHud('trade.mine.0');
    await harness.waitUntil(
      async () => {
        const t = (await harness.snap())?.social?.trade;
        return t?.active && t.mineItems.length === 0 ? true : null;
      },
      5_000,
      '止血散 taken back while the trade runs',
    );
    // The chat page may stand in front of a trade, and closing it leads back.
    await harness.tapHud('trade.chat');
    await harness.waitForHud('sheet.chat', 5_000);
    await harness.tapHud('chat.close');
    await harness.waitForHud('trade.cancel', 5_000);
    expect((await harness.snap()).social.trade.active).toBe(true);
    // ✕ on the page cancels the trade for both sides, as on the desktop.
    await harness.tapHud('sheet.social.close');
    await tradeActive(harness, false);
    await peer.waitUntil(
      async () => ((await peer.snap())?.social?.trade?.active === false ? true : null),
      6_000,
      'the partner is out of the trade too',
    );
    expect(
      ((await harness.snap()).bag.items as any[]).some((i) => i.name === '止血散' && i.qty === 3),
    ).toBe(true);

    // TC-10.2: the partner asks; 婉拒 starts nothing, 同意 starts the trade.
    await peer.act('nearby_trade', '宗主豪商甲');
    expect((await question(harness, '游侠顾客乙')).subKind).toBe('trade_invite');
    await harness.tapHud('prompt.reject');
    await harness.waitUntil(
      async () => ((await harness.snap())?.prompt ? null : true),
      6_000,
      'trade invitation refused',
    );
    expect((await harness.snap()).social.trade.active).toBe(false);
    await sleep(1_000);
    await peer.act('nearby_trade', '宗主豪商甲');
    await question(harness, '游侠顾客乙');
    await harness.tapHud('prompt.accept');
    await tradeActive(harness, true);
    await harness.tapHud('trade.cancel');
    await tradeActive(harness, false);
    await harness.waitUntil(
      async () => ((await harness.hudMap())['sheet.social'] ? null : true),
      5_000,
      'the trade page closes with the trade',
    );

    // TC-10.3: Re-open trade -> stage items + gold on both sides -> Lock -> Confirm atomic swap!
    await openNearby(harness);
    await harness.tapHud('social.nearby_trade.0');
    const tradeInvite2 = await peer.waitUntil(
      async () => (await peer.snap())?.prompt ?? null,
      8_000,
      'peer received trade invite #2',
    );
    await peer.act('prompt_decide', `${tradeInvite2.subKind}:${tradeInvite2.target}`, 1);
    await tradeActive(harness, true);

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
    // 下架 puts it back in the bag; then it goes on sale again.
    await harness.tapHud(`vending.unstage.${(await harness.snap()).vending.saleItems[0].slot}`);
    await harness.waitUntil(
      async () => {
        const back = await harness.snap();
        const blade = (back.bag.items as any[]).find((i) => i.name === '金鳞刀');
        return back.vending.saleItems.length === 0 && blade ? true : null;
      },
      5_000,
      '金鳞刀 back in the bag',
    );
    const blade = ((await harness.snap()).bag.items as any[]).find((i) => i.name === '金鳞刀');
    await harness.tapHud(`vending.bag.${blade.slot}`);
    await harness.waitUntil(
      async () => (((await harness.snap())?.vending?.saleItems ?? []).length === 1 ? true : null),
      5_000,
      '金鳞刀 staged again',
    );
    const stagedSlot = (await harness.snap()).vending.saleItems[0].slot as number;
    await harness.tapHud(`vending.set_price.${stagedSlot}`);
    expect((await question(harness, '单价')).about).toContain('金鳞刀');
    await answer(harness, '单价', '1200');
    await harness.waitUntil(
      async () => ((await harness.snap())?.vending?.saleItems?.[0]?.salePrice === 1200 ? true : null),
      5_000,
      '金鳞刀 priced at 1200',
    );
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
    await peer.act('vending_buy', sellerEntityId, listingSlot);
    await peer.waitUntil(
      async () => ((await peer.snap())?.prompt?.kind === 'confirm' ? true : null),
      5_000,
      'a single piece asks before it is bought',
    );
    await peer.act('modal_confirm');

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
    await harness.tapHud('vending.word_chat.0');
    await harness.waitForHud('chat.target', 5_000);
    expect((await harness.hudTexts())['chat.target']).toBe('游侠顾客乙');
    await harness.tapHud('chat.close');
    await harness.tapHud('menu.more');
    await harness.tapHud('more.vending');
    await harness.tapHud('sheet.vending.tab.words');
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

    // TC-10.12: the phone buys 3 of a stack of 5 from the peer's stall.
    const pills = ((await peer.snap()).bag.items as any[]).find((i) => i.name === '益元丹');
    await peer.act('vending_stage_bag', '', pills.slot);
    const pillSlot = await peer.waitUntil(
      async () => (await peer.snap())?.vending?.saleItems?.[0]?.slot ?? null,
      5_000,
      '益元丹 staged by the peer',
    );
    await peer.act('vending_set_price', '', pillSlot);
    await peer.waitUntil(
      async () => (String((await peer.snap())?.prompt?.msg ?? '').includes('单价') ? true : null),
      5_000,
      'the peer is asked for the price',
    );
    await peer.act('modal_input', '2000');
    await peer.waitUntil(
      async () => ((await peer.snap())?.vending?.saleItems?.[0]?.salePrice === 2000 ? true : null),
      5_000,
      '益元丹 priced at 2000',
    );
    await peer.act('vending_toggle');
    await openNearby(harness);
    await harness.tapHud('social.nearby_stall.0');
    const listing = await harness.waitUntil(
      async () => (await harness.snap())?.vending?.buyer?.listings?.[0] ?? null,
      8_000,
      "the peer's stall is open",
    );
    const goldBeforeBuy = (await harness.snap()).hero.gold as number;
    await harness.tapHud(`vending.buy.${listing.slot}`);
    const purchase = await question(harness, '购买数量');
    expect([purchase.deal.max, purchase.deal.unit]).toEqual([5, 2000]);
    expect((await harness.snap()).hero.gold).toBe(goldBeforeBuy);
    await harness.fillInput('prompt.input', '3');
    await harness.waitUntil(
      async () => ((await harness.hudTexts())['prompt.total']?.includes('共 6000 钱') ? true : null),
      4_000,
      'total price follows the typed number',
    );
    await harness.tapHud('prompt.confirm');
    await harness.waitUntil(
      async () => {
        const s = await harness.snap();
        const got = (s?.bag?.items ?? []).some((i: any) => i.name === '益元丹' && i.qty === 3);
        return got && s.hero.gold === goldBeforeBuy - 6000 ? true : null;
      },
      8_000,
      'bought 3 益元丹 in one purchase',
    );
    // A visitor may write to the owner, and has no 删.
    await harness.tapHud('sheet.vending.tab.words');
    await harness.fillInput('vending.word_input', '一二三四五六七八九十一二三四五六');
    await sleep(80);
    await harness.tapHud('vending.word_post');
    await harness.waitUntil(
      async () =>
        (await harness.snap())?.vending?.words?.rows?.[0]?.word === '一二三四五六七八九十一二三四'
          ? true
          : null,
      6_000,
      'the message stops at 14 characters',
    );
    expect((await harness.hudMap())['vending.word_del.0']).toBeUndefined();
    await harness.tapHud('sheet.vending.close');
    await peer.act('vending_toggle');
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
    // Guild creation broadcasts a world GM announcement banner into `hud.log.gm`.
    await harness.waitUntil(
      async () => {
        const gm = ((await harness.snap())?.hud?.log?.gm ?? []) as Array<{ text?: string }>;
        return gm.some((line) => String(line.text ?? '').includes('云霄剑宗')) ? true : null;
      },
      6_000,
      'GM announcement banner received for guild creation',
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
    await answer(harness, '帮费', '500');
    await harness.waitUntil(
      async () => ((await harness.snap())?.social?.guild?.money === moneyBefore + 500 ? true : null),
      6_000,
      'donated 500 gold to guild treasury',
    );

    // TC-10.8: Master invites 游侠顾客乙 -> peer accepts -> joins guild!
    await harness.fillInput('guild.invite_input', '游侠顾客乙');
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
    await harness.tapHud('guild.notice_pub');
    await answer(harness, '帮派公告', '今晚八点宗门集结');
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
    await harness.tapHud(`guild.member.${peerMember.idx}`);
    await harness.tapHud(`guild.rank.${peerMember.idx}`);
    await answer(harness, '游侠顾客乙 · 输入帮派职位', '长老');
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
    await answer(harness, '游侠顾客乙 · 输入帮派称号', '护法先锋');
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
    // A reason that is too short stays in the box and says why; 取消 kicks nobody.
    await harness.tapHud(`guild.kick.${peerMember.idx}`);
    await question(harness, '游侠顾客乙 · 输入开除理由');
    await harness.fillInput('prompt.input', '懒');
    await sleep(80);
    await harness.tapHud('prompt.confirm');
    await harness.waitUntil(
      async () => ((await harness.hudTexts())['prompt.hint']?.includes('字数不够') ? true : null),
      4_000,
      'the short reason is refused in the box',
    );
    await harness.tapHud('prompt.cancel');
    await sleep(300);
    expect((await harness.snap()).social.guild.memberCount).toBe(2);
    await harness.tapHud(`guild.kick.${peerMember.idx}`);
    await answer(harness, '输入开除理由', '长期不在线上');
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

    const back = ((await harness.snap()).social.guild.members as any[]).find(
      (m) => m.name === '游侠顾客乙',
    );
    await harness.tapHud(`guild.member.${back.idx}`);
    await harness.tapHud(`guild.transfer.${back.idx}`);
    await answer(harness, '游侠顾客乙 · 输入传位原因', '禅让帮主');
    await harness.waitUntil(
      async () => ((await harness.snap())?.social?.guild?.master === '游侠顾客乙' ? true : null),
      6_000,
      'transferred Guild Master to 游侠顾客乙',
    );
    await harness.tapHud('guild.leave');
    await answer(harness, '退帮理由', '云游四海去了');
    await harness.waitUntil(
      async () => ((await harness.snap())?.social?.guild?.joined === false ? true : null),
      6_000,
      'former master left guild cleanly',
    );

    // TC-10.13: a player's 帮派 button shows his guild and lets one apply.
    await harness.tapHud('sheet.social.tab.nearby');
    await harness.tapHud('social.nearby_guild_look.0');
    await harness.waitForHud('guild.look.card', 8_000);
    expect((await harness.snap()).social.inspectedGuild.members[0].name).toBe('游侠顾客乙');
    await harness.tapHud('guild.look.apply');
    const peerApply = await peer.waitUntil(
      async () => (await peer.snap())?.prompt ?? null,
      8_000,
      'the new master received the application',
    );
    expect(peerApply.subKind).toBe('guild_apply');

    await harness.tapHud('sheet.social.close');
    peer.close();
    harness.assertNoJsExceptions();
  });
});
