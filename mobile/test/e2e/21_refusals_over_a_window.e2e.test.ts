import { afterAll, beforeAll, describe, expect, it } from 'vitest';
import { MobileDeviceHarness, sleep, type GodotPeerClient } from './harness';

// The server refuses; the player reads why without leaving the window.
const HERO = '囊空道人甲';
const HIGH_TIER = '道家/剑术/015'; // its first point needs 60 points in the school

const person = (id: string, name: string, extra: object) => ({
  id: `${id}-account`,
  password: { kind: 'test-default' },
  characters: [
    {
      id,
      name,
      archetype: 'fresh-character',
      profession: 'taoist',
      gender: 'male',
      level: 90,
      ascension: 3,
      ...extra,
    },
  ],
});

/** The first member is the master. */
const guild = (id: string, name: string, members: string[]) => ({
  id,
  name,
  level: 1,
  members: members.map((character, k) => ({
    character,
    authority: k === 0 ? 'master' : 'member',
    position: k === 0 ? '帮主' : '帮众',
    title: '江湖新秀',
  })),
  notices: [{ id: 1, author: members[0], text: '今晚八点在杭州城集合，带上药品和符纸' }],
});

const WORLD = {
  format: 'xlqy-test-world',
  id: 'mobile/refusals-over-a-window',
  random_seed: 261221,
  clock: { kind: 'system' },
  accounts: [
    person('poor', HERO, {
      attributes: { base_points: 5, fight_points: 5, life_skill_points: 5 },
      currencies: { gold: 30, item_gold: 0, stored_gold: 2_000_000_000 },
      location: { map: '杭州城', x: 6627, y: 8458 }, // beside 铁铺掌柜
      pools: { pet_life: 1000 }, // the 指挥 key needs a living pet
      equipment: [{ slot: 'pet', item: '雪刃虎', pet_level: 50, pet_faith: 220 }],
      skills: [{ skill: HIGH_TIER, level: 0 }],
      bag: [
        { slot: 0, item: '奇门遁甲符', quantity: 1 },
        { slot: 1, item: '馒头', quantity: 2 },
      ],
    }),
    person('stall', '摆摊道人乙', {
      currencies: { gold: 50000 },
      location: { map: '杭州城', x: 6860, y: 8458 },
      bag: [{ slot: 0, item: '止血散', quantity: 3 }],
    }),
    person('sect-mate', '同门道人丙', { location: { map: '杭州城', x: 6627, y: 8458 } }),
  ],
  guilds: [
    guild('empty-purse', '囊空门', ['poor', 'sect-mate']),
    guild('stall-keepers', '摆摊帮', ['stall']),
  ],
};

const NO_POINTS = '加点需要点数 60';

describe('21 · Refusals are readable over every window', () => {
  const harness = new MobileDeviceHarness();
  let peer: GodotPeerClient;

  beforeAll(async () => {
    await harness.start({ worldJson: WORLD, recordSlug: 'e2e_21_refusals_over_a_window' });
    await harness.launchApp({ clearData: true });
    await harness.loginExisting({ account: 'poor-account' });
  });

  afterAll(async () => {
    await harness.stop();
  });

  /** The open window shows `text` in the strip, and the strip hides nothing of it. */
  const readable = async (text: string) => {
    await harness.waitForNotice(text);
    // The strip of the last refusal may just have gone: the new one follows.
    const covered = await harness.waitUntil(() => harness.coveredByNotice(), 4_000, 'the strip');
    expect(covered).toEqual([]);
  };

  /** Any refusal will do to see where the strip lies. */
  const refuseHere = async () => {
    await harness.act('upgrade_skill', HIGH_TIER);
    await readable(NO_POINTS);
  };

  const tabsOf = async (sheet: string) =>
    Object.keys(await harness.hudMap()).filter((id) => id.startsWith(`${sheet}.tab.`));

  const visitNpc = async (name: string, sheet: string) => {
    const id = await harness.waitUntil(
      async () =>
        ((await harness.renderReport()).entities ?? []).find((e: any) => e.name === name)?.id ?? null,
      10_000,
      `${name} nearby`,
    );
    await harness.act('interact', id);
    await harness.waitUntil(
      async () => {
        const rects = await harness.hudMap();
        if (rects[sheet]) return true;
        const next = ['dialogue.choice.0', 'dialogue.continue'].find((key) => rects[key]);
        if (next) await harness.tapHud(next);
        return null;
      },
      20_000,
      `${name} opened ${sheet}`,
      400,
    );
  };

  it('TC-21.1: 认主 without a 认主符', async () => {
    // Arrange
    await harness.tapHud('menu.inventory');
    await harness.tapHud('bag.slot.1');

    // Act
    await harness.tapHud('bag.bind_btn');
    await harness.tapHud('prompt.confirm');

    // Assert
    await readable('没有『认主符』无法认住绑定');
    await harness.tapHud('sheet.bag.close');
  });

  it('TC-21.2: the first point of a high skill without enough points in its school', async () => {
    // Arrange
    await harness.tapHud('menu.skill');
    await harness.waitForHud('sheet.skills', 5_000);
    const skill = ((await harness.snap()).skills.list as any[]).find((row) => row.id === HIGH_TIER);
    await harness.tapHud(`sheet.skills.tab.${skill.page}`);
    await harness.tapHud(`skills.card.${HIGH_TIER}`);

    // Act
    await harness.tapHud('skills.upgrade');

    // Assert
    await readable(NO_POINTS);
    await harness.tapHud('sheet.skills.close');
  });

  it('TC-21.3: a shop purchase without the money', async () => {
    // Arrange
    await visitNpc('铁铺掌柜', 'sheet.shop');

    // Act
    await harness.tapHud('shop.buy.0');
    await harness.tapHud('prompt.confirm');

    // Assert
    await readable('金钱不足');
    expect((await harness.snap()).hero.gold).toBe(30);
  });

  it('TC-21.4: the sell page and the bag of an open shop', async () => {
    // Act, Assert
    await harness.tapHud('sheet.shop.tab.sell');
    await refuseHere();
    await harness.tapHud('shop.open_bag');
    await harness.waitForHud('bag.back_to_shop', 5_000);
    await refuseHere();
    await harness.tapHud('bag.back_to_shop');
    await harness.tapHud('sheet.shop.close');
  });

  it('TC-21.5: a purchase in 藏珍阁 without 元宝', async () => {
    // Arrange
    await harness.tapHud('menu.more');
    await harness.tapHud('more.shop_cash');
    const talismans = await harness.waitUntil(
      async () =>
        ((await harness.snap())?.convo?.choices ?? []).find((row: any) => row.label.includes('符纸')),
      8_000,
      'the menu of 藏珍阁',
    );
    await harness.tapHud(`dialogue.choice.${talismans.idx}`);
    await harness.waitForHud('sheet.shop', 8_000);
    const goods = ((await harness.snap()).shop.items as any[]).find((row) => row.name === '土地神符');

    // Act
    await harness.tapHud(`shop.buy.${goods.idx}`);
    await harness.fillInput('prompt.input', '1');
    await sleep(100);
    await harness.tapHud('prompt.confirm');

    // Assert
    await readable('元宝数量不足');
    await harness.tapHud('sheet.shop.close');
  });

  it('TC-21.6: no window and no tab of one has anything under the strip', async () => {
    for (const [key, sheet] of [
      ['menu.inventory', 'sheet.bag'],
      ['menu.character', 'sheet.character'],
      ['menu.skill', 'sheet.skills'],
      ['menu.task', 'sheet.tasks'],
      ['more.craft', 'sheet.craft'],
      ['more.social', 'sheet.social'],
      ['more.assistant', 'sheet.assistant'],
      ['more.vending', 'sheet.vending'],
      ['more.activity', 'sheet.activity'],
      ['more.mail', 'sheet.mail'],
      ['more.ranking', 'sheet.ranking'],
      ['more.log', 'sheet.log'],
      ['more.settings', 'sheet.settings'],
      ['hud.minimap', 'sheet.map'],
      ['hud.chat_pill', 'sheet.chat'],
    ]) {
      // Act
      if (!(await harness.hudMap())[key]) await harness.tapHud('menu.more');
      await harness.tapHud(key);
      await harness.waitForHud(sheet, 8_000);

      // Assert
      await refuseHere();
      for (const tab of await tabsOf(sheet)) {
        if (tab.includes('.go.')) continue; // leads to another window
        await harness.tapHud(tab);
        await sleep(300); // the strip of the last tab may still be there
        await refuseHere();
      }
      await harness.tapHud(`${sheet}.close`);
      await harness.waitUntil(
        async () => ((await harness.hudMap())[sheet] ? null : true),
        5_000,
        `${sheet} closed`,
      );
    }
  });

  it("TC-21.7: another player's stall", async () => {
    // Arrange
    peer = await harness.spawnPeer();
    await peer.loginExisting({ account: 'stall-account' });
    await peer.act('vending_stage_bag', '', 0);
    const goods = await peer.waitUntil(
      async () => (await peer.snap())?.vending?.saleItems?.[0] ?? null,
      5_000,
      'the goods lie in the stall',
    );
    await peer.act('vending_set_price', '', goods.slot);
    await peer.waitUntil(async () => (await peer.snap())?.prompt ?? null, 5_000, 'the price is asked');
    await peer.act('modal_input', '2000');
    await peer.waitUntil(
      async () => ((await peer.snap())?.vending?.saleItems?.[0]?.salePrice === 2000 ? true : null),
      5_000,
      'the goods have a price',
    );
    await peer.act('vending_toggle');
    await harness.tapHud('menu.more');
    await harness.tapHud('more.social');
    await harness.tapHud('sheet.social.tab.nearby');
    const row = await harness.waitUntil(
      async () =>
        ((await harness.snap())?.social?.nearby ?? []).find((p: any) => p.name === '摆摊道人乙' && p.onSale),
      10_000,
      'the stall is open',
    );

    // Act
    await harness.tapHud(`social.nearby_stall.${row.idx}`);
    await harness.waitForHud('sheet.vending.tab.buyer', 8_000);

    // Assert: the stall, and the question that asks how many.
    await refuseHere();
    const listing = (await harness.snap()).vending.buyer.listings[0];
    await harness.tapHud(`vending.buy.${listing.slot}`);
    await harness.waitForHud('prompt.all', 5_000);
    await refuseHere();
    await harness.tapHud('prompt.cancel');
    await harness.tapHud('sheet.vending.close');
  });

  it('TC-21.8: the panels of the chat page', async () => {
    // Arrange
    await peer.act('chat_send', '有人要止血散吗', 1);
    await harness.tapHud('hud.chat_pill');
    await harness.waitForHud('chat.newest', 8_000);
    await refuseHere();

    for (const [open, panel, shut] of [
      ['chat.channels_btn', 'chat.channels', 'chat.channels_btn'],
      ['chat.history_btn', 'chat.history', 'chat.history_btn'],
      ['chat.clear', 'chat.clear_ask', 'chat.clear_no'],
    ]) {
      // Act
      await harness.tapHud(open);
      await harness.waitForHud(panel, 5_000);

      // Assert
      await refuseHere();
      await harness.tapHud(shut);
    }
    await harness.tapHud('sheet.chat.close');
  });

  it('TC-21.9: the guild page with a member picked and his question open', async () => {
    // Arrange
    await harness.tapHud('menu.more');
    await harness.tapHud('more.guild');
    await harness.waitForHud('guild.line', 8_000);
    const mate = ((await harness.snap()).social.guild.members as any[]).find(
      (m) => m.name === '同门道人丙',
    );

    // Act
    await harness.tapHud(`guild.member.${mate.idx}`);
    await harness.waitForHud('guild.picked', 5_000);

    // Assert
    await refuseHere();
    await harness.tapHud(`guild.kick.${mate.idx}`);
    await harness.waitForHud('prompt.input', 5_000);
    await refuseHere();
    await harness.tapHud('prompt.cancel');
    await harness.tapHud('sheet.social.close');
  });

  it("TC-21.10: another guild's card", async () => {
    // Arrange
    await harness.tapHud('menu.more');
    await harness.tapHud('more.social');
    await harness.tapHud('sheet.social.tab.nearby');
    const row = ((await harness.snap()).social.nearby as any[]).find((p) => p.name === '摆摊道人乙');

    // Act
    await harness.tapHud(`social.nearby_guild_look.${row.idx}`);
    await harness.waitForHud('guild.look.card', 8_000);

    // Assert
    await refuseHere();
    await harness.tapHud('guild.look.close');
    await harness.tapHud('sheet.social.close');
  });

  it('TC-21.11: the trade page', async () => {
    // Arrange
    await peer.act('vending_toggle');
    await peer.act('walk_to', '', 6680, 8458);
    await sleep(1_500);
    await harness.tapHud('menu.more');
    await harness.tapHud('more.social');
    await harness.tapHud('sheet.social.tab.nearby');
    const row = ((await harness.snap()).social.nearby as any[]).find((p) => p.name === '摆摊道人乙');
    await harness.tapHud(`social.nearby_trade.${row.idx}`);
    const asked = await peer.waitUntil(
      async () => (await peer.snap())?.prompt ?? null,
      8_000,
      'the peer is asked to trade',
    );

    // Act
    await peer.act('prompt_decide', `${asked.subKind}:${asked.target}`, 1);
    await harness.waitForHud('trade.cancel', 8_000);

    // Assert
    await harness.act('upgrade_skill', HIGH_TIER);
    await readable('你正在交易中');
    await harness.tapHud('trade.cancel');
    await harness.waitUntil(
      async () => ((await harness.hudMap())['sheet.social'] ? null : true),
      5_000,
      'the trade page closes with the trade',
    );
  });

  it('TC-21.12: the warehouse', async () => {
    // Arrange
    await harness.tapHud('menu.inventory');
    await harness.tapHud('bag.slot.0');
    await harness.tapHud('bag.use_btn');
    await harness.tapHud('sheet.bag.close');
    await harness.waitForHud('dialogue.input', 6_000);
    await harness.fillInput('dialogue.input', '仓库管理员');
    await sleep(100);
    await harness.tapHud('dialogue.submit');
    await sleep(400);

    // Act
    await visitNpc('仓库管理员', 'sheet.storage');

    // Assert: also with 选格移动 on, which has the longest title row.
    await refuseHere();
    await harness.tapHud('storage.move_toggle');
    await sleep(300);
    await refuseHere();
    await harness.tapHud('sheet.storage.close');
  });

  it('TC-21.13: 仙侣助手 with a change that is not applied, and the question on leaving', async () => {
    // Arrange: 应用设置 and 放弃改动 stand in the title row.
    await harness.tapHud('menu.more');
    await harness.tapHud('more.assistant');
    await harness.tapHud('assistant.opt.sit');
    await harness.waitUntil(
      async () => ((await harness.snap()).assistant.dirty ? true : null),
      5_000,
      'a change waits for 应用设置',
    );

    // Act, Assert
    await refuseHere();
    await harness.tapHud('sheet.assistant.close');
    await harness.waitForHud('assistant.leaving', 5_000);
    await refuseHere();
    await harness.tapHud('assistant.leaving.discard');
  });

  it('TC-21.14: the exit menu of the Back key', async () => {
    // Arrange
    await harness.waitUntil(
      async () => ((await harness.hudMap())['sheet.assistant'] ? null : true),
      5_000,
      'no window open',
    );

    // Act
    harness.pressBack();
    await harness.waitForHud('exit.return', 5_000);

    // Assert
    await refuseHere();
    await harness.tapHud('exit.return');
    await harness.waitUntil(
      async () => ((await harness.hudMap())['hud.notice'] ? null : true),
      5_000,
      'the strip leaves with the menu',
    );
  });

  it('TC-21.15: the world map and the search of the map page', async () => {
    // Arrange
    await harness.tapHud('hud.minimap');

    // Act, Assert
    await harness.tapHud('map.world_btn');
    await harness.waitForHud('map.world_canvas', 4_000);
    await refuseHere();
    await harness.tapHud('map.world_btn');
    await harness.fillInput('map.filter', '80，104');
    await harness.waitForHud('map.goto', 4_000);
    await refuseHere();
    await harness.tapHud('sheet.map.close');
  });

  it('TC-21.16: with a key waiting for its place the refusal stands in the log, over no key', async () => {
    for (const key of ['hud.jump', 'hud.companion']) {
      // Arrange
      const [x, y, w, h] = await harness.waitForHud(key, 5_000);
      const at = [x + w / 2, y + h / 2].map((n) => String(Math.round(n)));
      harness.adb('shell', 'input', 'swipe', ...at, ...at, '600');
      await harness.waitForHud('hud.aim.cancel', 3_000);

      // Act
      await harness.act('upgrade_skill', HIGH_TIER);
      await sleep(800);

      // Assert
      const log = (await harness.snap()).hud.log.system as any[];
      const rects = await harness.hudMap();
      expect(log.some((line) => line.text.includes(NO_POINTS))).toBe(true);
      expect(rects['hud.notice']).toBeUndefined();
      const [cx, cy, cw, ch] = rects['hud.aim'];
      const under = Object.entries(rects)
        .filter(([id]) => /^(hud|menu|more)\./.test(id) && !id.startsWith('hud.aim'))
        .filter(([, r]) => r[0] < cx + cw && cx < r[0] + r[2] && r[1] < cy + ch && cy < r[1] + r[3]);
      expect(under.map(([id]) => id)).toEqual([]);
      await harness.tapHud('hud.aim.cancel');
    }
  });
});
