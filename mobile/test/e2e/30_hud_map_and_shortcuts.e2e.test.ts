import { afterAll, beforeAll, describe, expect, it } from 'vitest';
import { MobileDeviceHarness, v3Record } from './harness';

const HERO = '捷径行者壬';
const HOME = { map: '杭州城', x: 9568, y: 11248 };
const INLAY = 12;
/** The kinds of 百宝囊. */
const MATERIALS = 2;
const PETS = 6;

const WORLD = {
  format: 'xlqy-test-world',
  id: 'mobile/hud-map-and-shortcuts',
  random_seed: 260830,
  clock: { kind: 'system' },
  accounts: [
    {
      id: 'shortcuts-account',
      password: { kind: 'test-default' },
      characters: [
        {
          id: 'shortcuts-player',
          name: HERO,
          archetype: 'fresh-character',
          profession: 'taoist',
          gender: 'female',
          level: 60,
          ascension: 2,
          attributes: { strength: 200, celerity: 200, body: 200, soul: 200 },
          currencies: { gold: 1000000 },
          pools: { life: 1234 },
          location: HOME,
          equipment: [
            { slot: 'weapon', item: '青霜剑' },
            { slot: 'pet', item: '雪刃虎', pet_level: 60 },
            { slot: 'mount', item: '苍松' },
          ],
          bag: [
            { slot: 0, item: '坐骑灵羽', quantity: 50 },
            { slot: 1, item: '青锋剑', item_class: 1, quality: 1 },
          ],
          // A full bag: what 3.0 gives stays in 百宝囊.
          bag_ranges: [{ first_slot: 2, last_slot: 999, item: '青锋剑', item_class: 1, quality: 1 }],
          skills: [{ skill: '道家/剑术/001', level: 5 }],
        },
      ],
    },
  ],
  guilds: [],
};

const V3_GOODS = {
  [HERO]: v3Record({
    stacks: [
      { name: '仙灵兽', category: 'pets_mounts', quantity: 1 },
      { name: '铁矿石', category: 'materials', quantity: 20 },
    ],
  }),
};

describe('30 · HUD, map and the keys that lead somewhere else', () => {
  const harness = new MobileDeviceHarness();
  const when = (ready: (snap: any) => unknown, label: string) =>
    harness.waitUntil(async () => {
      const snap = await harness.snap();
      return snap && ready(snap) ? snap : null;
    }, 8_000, label);
  const more = async (key: string) => {
    await harness.tapHud('menu.more');
    await harness.tapHud(`more.${key}`);
  };
  const bag = async () => {
    await harness.tapHud('menu.inventory');
    await harness.waitForHud('sheet.bag', 8_000);
  };
  const page = (ready: (page: any) => boolean, label: string) => harness.v3PageWhen(ready, label);
  /** The key of a card whose place starts with `id`. */
  const press = async (id: string) => {
    const of = (shown: any) =>
      (shown.cards ?? []).flatMap((card: any) => card.keys).find((key: any) => key.id.startsWith(id) && !key.off);
    await harness.tapHud(of(await page(of, `${id} can be pressed`)).id);
  };

  beforeAll(async () => {
    await harness.start({ worldJson: WORLD, v3Records: V3_GOODS, recordSlug: 'e2e_30_shortcuts' });
    await harness.launchApp({ clearData: true });
  });

  afterAll(async () => {
    await harness.stop();
  });

  it('TC-30.1: 显示 on the login page shows and hides the password', async () => {
    // Arrange
    await harness.waitForHud('login.panel', 20_000);
    const label = async () => (await harness.hudTexts())['login.show_password'];
    expect(await label()).toBe('显示');

    // Act
    await harness.tapHud('login.show_password');

    // Assert
    await harness.waitUntil(async () => ((await label()) === '隐藏' ? true : null), 5_000, 'shown');
    await harness.tapHud('login.show_password');
    await harness.waitUntil(async () => ((await label()) === '显示' ? true : null), 5_000, 'hidden');
  });

  it('TC-30.2: the HUD tells life, strength and experience, the time and the delay', async () => {
    // Act
    await harness.loginExisting({ account: 'shortcuts-account' });

    // Assert
    const { hero } = await harness.snap();
    await harness.waitUntil(
      async () => ((await harness.hudTexts())['hud.net']?.includes('ms') ? true : null),
      15_000,
      'the delay is measured',
    );
    const texts = await harness.hudTexts();
    expect(texts['hud.hero.hp']).toContain(String(hero.hp[1]));
    expect(texts['hud.hero.mp']).toContain(String(hero.mp[1]));
    expect(texts['hud.hero.thew']).toContain(String(hero.thew[1]));
    expect((await harness.hudMap())['hud.hero.exp']).toBeDefined();
    expect(texts['hud.net']).toMatch(/\d\d:\d\d/);
  });

  it('TC-30.3: the card of the pet opens the bag', async () => {
    // Act
    await harness.tapHud('hud.pet');

    // Assert
    await harness.waitForHud('sheet.bag', 5_000);
    await harness.tapHud('sheet.bag.close');
  });

  it('TC-30.4: the rows of the day fold, and lead to 活动', async () => {
    // Arrange
    await more('activity');
    await harness.waitForHud('sheet.activity', 8_000);
    await harness.tapHud('sheet.activity.tab.tasks');
    await harness.tapHud('daily.task.0.choose');
    await when((snap) => snap.activity?.daily?.tasks?.options?.[0]?.state === 'chosen', 'a task of the day is picked');
    await harness.tapHud('sheet.activity.close');
    const row = async () => (await harness.hudMap())['hud.tracker.row.0'] !== undefined;
    await harness.waitForHud('hud.tracker.head', 5_000);

    // Act, Assert: it opens folded
    expect(await row()).toBe(false);
    await harness.tapHud('hud.tracker.head');
    await harness.waitForHud('hud.tracker.row.0', 5_000);
    await harness.tapHud('hud.tracker.head');
    await harness.waitUntil(async () => ((await row()) ? null : true), 5_000, 'folded again');
    await harness.tapHud('hud.tracker.head');
    await harness.tapHud('hud.tracker.row.0');
    await harness.waitForHud('sheet.activity', 5_000);
    await harness.tapHud('sheet.activity.close');
  });

  it('TC-30.5: a tap on a skill tells what it does', async () => {
    // Arrange
    await harness.tapHud('menu.more');
    await harness.tapHud('menu.skill');
    await harness.waitForHud('sheet.skills', 5_000);

    // Act
    const { id, page: at } = (await harness.snap()).skills.list.find((one: any) => one.id === '道家/剑术/001');
    await harness.tapHud(`sheet.skills.tab.${at}`);
    await harness.tapHud(`skills.card.${id}`);

    // Assert
    await harness.waitForHud('skills.hint', 5_000);
    const skill = (await harness.snap()).skills.list.find((one: any) => one.id === id);
    expect(skill.hint.length).toBeGreaterThan(2);
    await harness.tapHud('sheet.skills.close');
  });

  it('TC-30.6: a person is searched on the map; the stick stops the walk', async () => {
    // Arrange
    await harness.tapHud('hud.map_pill');
    await harness.waitForHud('map.filter', 5_000);
    await harness.fillInput('map.filter', '新手指导员');

    // Act
    await harness.tapHud('map.npc.0');

    // Assert
    await when((snap) => snap.guide?.active, 'on the way');

    // Act
    await harness.act('stick', '', 0, -1000);

    // Assert
    await when((snap) => !snap.guide?.active, 'the walk has stopped');
    await harness.act('stick_stop');
  });

  it('TC-30.7: a portal of the list is walked to', async () => {
    // Arrange
    await harness.tapHud('hud.map_pill');

    // Act
    await harness.tapHud('map.portal.0');

    // Assert
    await when((snap) => snap.minimap?.dest, 'the way on the map');
    await harness.act('stick', '', 0, -1000);
    await harness.act('stick_stop');
    await when((snap) => !snap.minimap?.dest, 'the walk has stopped');
  });

  it('TC-30.8: the row of keys above folds and comes back', async () => {
    // Arrange
    const row = async () => (await harness.hudMap())['more.activity'] !== undefined;
    expect(await row()).toBe(true);

    for (const wanted of [false, true]) {
      // Act
      await harness.tapHud('hud.top_fold');

      // Assert
      await harness.waitUntil(async () => ((await row()) === wanted ? true : null), 5_000, `the keys: ${wanted}`);
    }
  });

  it('TC-30.9: 前往强化 and 批量回收 of the bag open their pages of 工坊', async () => {
    // Arrange
    await bag();
    const at = (await harness.snap()).equip.findIndex((one: any) => one.item?.name === '青霜剑');
    await harness.tapHud(`bag.equip.${at}`);

    // Act
    await harness.tapHud('bag.go_enhance');

    // Assert
    await harness.waitForHud('sheet.craft', 5_000);
    await harness.tapHud('sheet.craft.close');

    // Act
    await bag();
    await harness.tapHud('bag.recycle');

    // Assert
    await page((shown) => shown.sheet === 'craft' && shown.tab === 'recycle', '回收');
    await harness.tapHud('sheet.craft.close');
  });

  it('TC-30.10: 镶嵌 of the life skills opens the page of the gems', async () => {
    // Arrange
    await more('craft');
    await harness.tapHud('sheet.craft.tab.make');
    await harness.tapHud(`craft.op.${INLAY}`);
    await harness.tapHud('craft.put.1');

    // Act
    await harness.tapHud('craft.start');

    // Assert
    await page((shown) => shown.sheet === 'craft' && shown.tab === 'inlay', '镶嵌');
  });

  it('TC-30.11: 坐骑升阶 takes feathers and raises the worn mount', async () => {
    // Arrange
    await harness.tapHud('sheet.craft.tab.pet');
    const row = (shown: any) => (shown.picks ?? []).find((pick: any) => pick.key.label.includes('苍松'));
    await harness.tapHud(row(await page(row, 'the mount in the list')).key.id);

    // Act
    await press('v3.mount_tier');

    // Assert
    await page((shown) => JSON.stringify(shown).includes('升阶 1/10阶'), 'one tier up');
    expect((await harness.snap()).bag.items.find((one: any) => one.name === '坐骑灵羽').qty).toBeLessThan(50);
    await harness.tapHud('sheet.craft.close');
  });

  it('TC-30.12: 百宝囊 keeps what a full bag has no room for, and says so', async () => {
    // Arrange
    const kind = async (at: number, name: string) => {
      await harness.tapV3(`v3.vault_category.${at}`);
      const row = (shown: any) => (shown.picks ?? []).find((pick: any) => pick.key.label.includes(name));
      await harness.tapHud(row(await page(row, `${name} in the list`)).key.id);
    };
    await more('vault');
    await kind(PETS, '仙灵兽');
    await page((shown) => JSON.stringify(shown).includes('普通背包 1000/1000'), 'how full the ordinary bag is');

    // Act
    await press('v3.vault_summon');

    // Assert
    await when((snap) => JSON.stringify(snap).includes('普通背包已满（1000/1000），请先腾出一格'), 'the reason');

    // Act
    await kind(MATERIALS, '铁矿石');
    await press('v3.vault_sell_stack');

    // Assert
    await harness.waitForHud('sheet.vending', 8_000);
    harness.assertNoJsExceptions();
  });
});
