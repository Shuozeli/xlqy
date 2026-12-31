import { afterAll, beforeAll, describe, expect, it, vi } from 'vitest';
import { MobileDeviceHarness, v3Key, v3Record, v3Text } from './harness';

const HERO = '寻宝客丙';
const FRIEND = '伏魔客丁';

const WORLD = {
  format: 'xlqy-test-world',
  id: 'mobile/v3-pages',
  random_seed: 260824,
  clock: { kind: 'system' },
  accounts: [
    {
      id: 'v3-pages-account',
      password: { kind: 'test-default' },
      characters: [
        {
          id: 'v3-pages-player',
          name: HERO,
          archetype: 'fresh-character',
          profession: 'buddhist',
          gender: 'male',
          level: 60,
          ascension: 1,
          numen: 50000,
          attributes: { strength: 300, celerity: 300, body: 300, soul: 300 },
          currencies: { gold: 10000000 },
          location: { map: '杭州城', x: 9568, y: 11248 },
          bag: [{ slot: 0, item: '伪装符', quantity: 1 }],
        },
      ],
    },
    {
      id: 'v3-pages-friend',
      password: { kind: 'test-default' },
      characters: [
        {
          id: 'v3-pages-friend-player',
          name: FRIEND,
          archetype: 'fresh-character',
          profession: 'taoist',
          gender: 'female',
          level: 60,
          ascension: 1,
          location: { map: '杭州城', x: 9728, y: 11248 },
        },
      ],
    },
  ],
  guilds: [],
};

const GOLD_LINE = { id: 'attack_pct', label: '攻击百分比', value: 12, unit: '%', is_gold: true };

const V3_GOODS = {
  [HERO]: v3Record({
    pieces: [
      { name: '青龙刀', tier: 'immortal', level: 20, affixes: [GOLD_LINE] },
      { name: '虎影刀', tier: 'spirit', level: 10 },
      { name: '金鳞刀', tier: 'mortal', level: 1 },
      { name: '金鳞刀', tier: 'mortal', level: 1 },
    ],
    stacks: [
      { name: '天兽令', category: 'scrolls_tokens', quantity: 11 },
      { name: '秘境卷轴', category: 'scrolls_tokens', quantity: 1 },
      { name: '铁矿石', category: 'materials', quantity: 20 },
    ],
    // The last two come with luck in 万兽仙坛; owned already, they change nothing
    titles: ['old_friend', 'first_rare_pet', 'first_mythic_pet'],
  }),
  [FRIEND]: v3Record({ titles: ['boss_slayer_rare'], worn: 'boss_slayer_rare' }),
};

describe('24 · 百宝囊, 滤装规则, 打宝指南, 万兽仙坛 and 称号殿', () => {
  const harness = new MobileDeviceHarness();
  const page = (ready: (page: any) => boolean, label: string) => harness.v3PageWhen(ready, label);
  const labels = (shown: any): string[] => (shown.picks ?? []).map((pick: any) => pick.key.label);
  const pick = async (name: string) => {
    const of = (shown: any) => (shown.picks ?? []).find((row: any) => row.key.label === name);
    const { key } = of(await page(of, `${name} in the list`));
    await harness.tapHud(key.id);
    return page((shown) => v3Key(shown, key.id)?.style === 'active', `${name} chosen`);
  };
  /** The key of the card or foot whose place starts with `id`. */
  const press = async (id: string) => {
    const of = (shown: any) =>
      [...(shown.cards ?? []).flatMap((card: any) => card.keys), ...(shown.foot ?? [])].find(
        (key: any) => key.id.startsWith(id) && !key.off,
      );
    await harness.tapHud(of(await page(of, `${id} can be pressed`)).id);
  };
  const open = async (sheet: string) => {
    await harness.tapHud('menu.more');
    await harness.tapHud(`more.${sheet}`);
    return page((shown) => shown.sheet === sheet, `the window ${sheet}`);
  };

  beforeAll(async () => {
    await harness.start({ worldJson: WORLD, v3Records: V3_GOODS, recordSlug: 'e2e_24_v3_pages' });
    await harness.launchApp({ clearData: true });
    await harness.loginExisting({ account: 'v3-pages-account' });
  });

  afterAll(async () => {
    await harness.stop();
  });

  it('TC-24.1: 百宝囊 shows pieces with their lines, by kind and by name', async () => {
    // Act
    await open('vault');

    // Assert
    const all = await page((shown) => shown.picks?.length === 4, 'four pieces');
    expect(labels(all)).toEqual(['青龙刀', '虎影刀', '金鳞刀', '金鳞刀']);
    // Violet light around the 仙器, none around the others
    expect(all.picks.map((row: any) => row.light)).toEqual([2, 0, 0, 0]);
    expect(v3Text(await pick('青龙刀'))).toContain('★ 天生：攻击百分比 +12%');

    // Act: only by name
    await harness.fillInput('v3.search', '虎影');
    await harness.tapHud('v3.search.go');

    // Assert
    expect(labels(await page((shown) => shown.picks?.length === 1, 'one found'))).toEqual(['虎影刀']);
    await harness.tapHud('v3.search.clear');
    await page((shown) => shown.picks?.length === 4, 'all again');
  });

  it('TC-24.2: 去工坊附魔 takes the piece along', async () => {
    // Arrange
    await pick('青龙刀');

    // Act
    await press('v3.vault_workshop.v3:');

    // Assert
    await harness.waitForHud('sheet.craft', 8_000);
    const shop = await page((shown) => shown.sheet === 'craft' && shown.tab === 'enchant', '附魔');
    expect(shop.picks.find((row: any) => row.key.style === 'active').key.label).toBe('青龙刀');
    await harness.tapHud('sheet.craft.close');
    await open('vault');
  });

  it('TC-24.3: 滤装规则 is saved and 一键回收 asks before it takes the rest', async () => {
    // Arrange
    await harness.tapV3('v3.filter_open');
    await harness.tapV3('v3.filter_edit.keep_immortal.0');

    // Act
    await harness.tapV3('v3.filter_save');
    if (v3Text(await harness.v3Page()).includes('当前背包')) await harness.tapV3('v3.filter_open');
    await page((shown) => v3Text(shown).includes('可回收 3 件'), 'three pieces outside the rule');
    await harness.tapV3('v3.vault_recycle_all');

    // Assert: the first tap only asks.
    const asked = await page((shown) => v3Key(shown, 'v3.vault_recycle_all')?.label.startsWith('确认'), 'asks');
    expect(labels(asked)).toHaveLength(4);
    await harness.tapV3('v3.vault_recycle_all');
    const left = await page((shown) => !labels(shown).includes('金鳞刀'), 'the rest is gone');
    expect(labels(left)).toContain('青龙刀');
    expect(labels(left)).not.toContain('虎影刀');
  });

  it('TC-24.4: 穿戴 puts a piece on with its lines', async () => {
    // Arrange
    await pick('青龙刀');

    // Act
    await press('v3.vault_wear');

    // Assert
    await harness.waitUntil(
      async () =>
        (((await harness.snap())?.equip ?? []) as any[]).some((slot) => slot.item?.name === '青龙刀')
          ? true
          : null,
      8_000,
      '青龙刀 worn',
    );
    const worn = ((await harness.snap()).equip as any[]).find((slot) => slot.item?.name === '青龙刀');
    expect(worn.item.light).toBe(2);
    await vi.waitFor(
      async () => expect((await harness.renderReport()).power?.delta).toBeGreaterThan(0),
      { timeout: 4_000, interval: 100 },
    );
    await page((shown) => !labels(shown).includes('青龙刀'), 'out of 百宝囊');
  });

  it('TC-24.5: 天兽令 in the ordinary bag opens 万兽仙坛', async () => {
    // Arrange
    await harness.tapHud('sheet.vault.close');
    await harness.tapHud('menu.inventory');
    await harness.waitForHud('sheet.bag', 8_000);
    const token = ((await harness.snap()).bag.items as any[]).find((item) => item.name === '天兽令');
    expect(token.qty).toBe(11);

    // Act
    await harness.tapHud(`bag.slot.${token.slot}`);
    await harness.tapHud('bag.use_btn');

    // Assert
    await harness.waitForHud('sheet.altar', 8_000);
    await page((shown) => shown.sheet === 'altar' && shown.tab === 'gacha', '万兽仙坛');
  });

  it('TC-24.6: ten calls take ten 天兽令 and show ten results', async () => {
    // Act
    await harness.tapV3('v3.gacha_pull_ten');

    // Assert
    const after = await page((shown) => shown.wheel?.won.length === 10, 'ten cards');
    expect(v3Text(after)).toContain('天兽令 1 枚');
    expect(v3Key(after, 'v3.gacha_pull_ten').off).toBe(true);
    // The cards turn over by themselves; the same key puts them away once all are open,
    // so pressing it to turn them (a unit test does) can come too late here.
    await page((shown) => shown.wheel.allOpen, 'all cards turned over');
    await harness.tapV3('v3.gacha_next');
    await page((shown) => shown.wheel.phase === 'idle', 'the cards put away');

    // Act, Assert: the light runs over the ring before the prize is told
    await harness.tapV3('v3.gacha_pull');
    const running = await page((shown) => shown.wheel.phase === 'spin', 'the light runs');
    expect(running.wheel.won).toEqual([]);
    const { wheel } = await page((shown) => shown.wheel.phase === 'one', 'one prize');
    expect(wheel.slots.map((slot: any) => slot.label)).toHaveLength(16);
    expect(wheel.won[0].label).not.toBe('');
    await harness.tapHud('sheet.altar.tab.history');
    await page((shown) => shown.tab === 'history' && shown.cards.length === 11, 'eleven remembered');
    await harness.tapHud('sheet.altar.tab.rates');
    expect(v3Text(await page((shown) => shown.tab === 'rates', 'rates'))).toContain('0.6%');
  });

  it('TC-24.7: 称号殿 previews any title, and the one I wear floats over my head', async () => {
    // Arrange
    const worn = async () => (await harness.renderReport()).titles;
    await harness.tapHud('sheet.altar.tab.titles');
    const all = await page((shown) => shown.tab === 'titles' && shown.cards.length > 5, 'the titles');
    expect((await worn()).worn).toEqual([]);

    // Act: one I do not have
    await harness.tapV3('v3.title_show.boss_slayer_rare');

    // Assert
    const shown = await page((now) => now.stage?.title === '五神镇压者', 'the preview');
    expect(v3Text(shown.stage)).toContain('炎龙镇世特效');
    expect(v3Text(shown.stage)).toContain('未解锁');
    await harness.waitForHud('v3.stage', 4_000);

    // Act: one that is mine
    await harness.tapV3('v3.title_owned');
    await page((now) => now.cards.length < all.cards.length, 'only mine');
    await harness.tapV3('v3.title_wear.old_friend');

    // Assert
    await page((now) => v3Text(now).includes('佩戴：【仙侣故人】') && now.stage.title === '仙侣故人', 'worn');
    await vi.waitFor(async () => {
      expect((await worn()).worn).toMatchObject([
        { actor: 'player.local', title: '仙侣故人', tier: 2, lettering: true, ring: false },
      ]);
    }, 8_000);

    // Act, Assert: hidden again
    await press('v3.title_hide');
    await page((now) => v3Text(now).includes('头顶外观：已隐藏'), 'hidden');
    await vi.waitFor(async () => expect((await worn()).worn).toEqual([]), 8_000);
    await harness.tapHud('sheet.altar.close');
  });

  it('TC-24.12: I see the title and the ring of another player', async () => {
    // Arrange
    const friend = await harness.spawnPeer();

    // Act
    await friend.loginExisting({ account: 'v3-pages-friend' });

    // Assert
    const seen = { title: '五神镇压者', tier: 4, lettering: true, ring: true };
    await vi.waitFor(async () => {
      expect((await harness.renderReport()).titles.worn).toMatchObject([seen]);
      expect((await friend.renderReport()).titles.worn).toMatchObject([{ ...seen, actor: 'player.local' }]);
    }, 15_000);
  });

  it('TC-24.8: the power on the main screen opens 打宝指南', async () => {
    // Act
    await harness.tapHud('hud.power');

    // Assert
    const maps = await page((shown) => shown.sheet === 'farm' && shown.cards?.length > 3, 'the maps');
    expect(v3Text(maps)).toMatch(/综合战力 .*\n/);
    expect(v3Text(maps)).toContain('提分建议：');
    await harness.tapV3('v3.farm_filter.1');
    const wild = await page((shown) => v3Key(shown, 'v3.farm_filter.1')?.style === 'active', '华中 only');
    expect(wild.cards.length).toBeLessThan(maps.cards.length);
    await harness.tapV3('v3.farm_filter.0');
  });

  it('TC-24.9: 天时灵气 and 通天榜 come from the server', async () => {
    // Act
    await harness.tapHud('sheet.farm.tab.sky');

    // Assert
    const sky = await page((shown) => shown.tab === 'sky' && shown.cards.length > 0, 'the tides');
    expect(v3Text(sky)).toContain('灵气潮汐');
    await harness.tapHud('sheet.farm.tab.tower');
    const tower = await page((shown) => shown.tab === 'tower', '通天榜');
    expect(v3Key(tower, 'v3.tower_challenge').off).toBe(false);
  });

  it('TC-24.10: a recommended map is one tap away', async () => {
    // Arrange
    await harness.tapHud('sheet.farm.tab.maps');
    const maps = await page((shown) => shown.tab === 'maps' && shown.cards.length > 0, 'the maps');
    const before = (await harness.snap()).hero.map;
    const travel = maps.cards
      .flatMap((card: any) => card.keys)
      .find((key: any) => key.verb === 'farm_travel' && key.arg !== before);

    // Act
    await harness.tapV3(travel.id);

    // Assert
    await harness.waitUntil(
      async () => ((await harness.snap())?.hero?.map === travel.arg ? true : null),
      15_000,
      `in ${travel.arg}`,
    );
  });

  it('TC-24.11: 秘境 takes its fee and brings the hero in', async () => {
    // Arrange
    if (!(await harness.hudMap())['sheet.farm']) await open('farm');
    await harness.tapHud('sheet.farm.tab.realm');
    const realm = await page((shown) => shown.tab === 'realm' && shown.cards.length > 0, 'the realms');
    const { gold } = (await harness.snap()).hero;
    const key = realm.cards.flatMap((card: any) => card.keys).find((one: any) => !one.off);

    // Act
    await harness.tapV3(key.id);

    // Assert
    await harness.waitUntil(
      async () => ((await harness.snap()).hero.gold < gold ? true : null),
      15_000,
      'the fee is paid',
    );
    expect((await harness.hudMap())['sheet.farm']).toBeUndefined();
    harness.assertNoJsExceptions();
  });

  it('TC-24.12: 解除变身 appears when transformed and reverts body on tap', async () => {
    // Arrange: use 伪装符 from the bag to enter a transformed body state.
    await harness.tapHud('menu.inventory');
    await harness.waitForHud('sheet.bag', 5_000);
    const card = ((await harness.snap()).bag.items as any[]).find((i) => i.name === '伪装符');
    expect(card).toBeDefined();
    await harness.tapHud(`bag.slot.${card.slot}`);
    await harness.tapHud('bag.use_btn');
    await harness.waitUntil(
      async () => ((await harness.snap())?.hero?.bodyTransformed ? true : null),
      8_000,
      'hero entered transformed body state',
    );
    await harness.tapHud('sheet.bag.close');
    await harness.waitForHud('hud.revert_body', 5_000);

    // Act: tap 解除变身 below the power badge.
    await harness.tapHud('hud.revert_body');

    // Assert: transformed body clears and the button hides again.
    await harness.waitUntil(
      async () => ((await harness.snap())?.hero?.bodyTransformed === false ? true : null),
      8_000,
      'hero body reverted',
    );
    await harness.waitUntil(
      async () => ((await harness.hudMap())['hud.revert_body'] ? null : true),
      4_000,
      'hud.revert_body hidden after revert',
    );
    harness.assertNoJsExceptions();
  });
});
