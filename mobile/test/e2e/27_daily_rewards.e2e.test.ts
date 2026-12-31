import { afterAll, beforeAll, describe, expect, it } from 'vitest';
import { MobileDeviceHarness } from './harness';

const HERO = '日课勤修戊';
const WORLD = {
  format: 'xlqy-test-world',
  id: 'mobile/daily-rewards',
  random_seed: 260827,
  clock: { kind: 'system' },
  accounts: [
    {
      id: 'daily-rewards-account',
      password: { kind: 'test-default' },
      characters: [
        {
          id: 'daily-rewards-player',
          name: HERO,
          archetype: 'fresh-character',
          profession: 'buddhist',
          gender: 'male',
          level: 60,
          ascension: 2,
          attributes: { strength: 200, celerity: 200, body: 200, soul: 200 },
          currencies: { gold: 100000 },
          location: { map: '杭州城', x: 8142, y: 7777 },
          // Ten stars: the first achievement waits to be claimed.
          equipment: [{ slot: 'weapon', item: '霜冥刃', item_class: 3, quality: 3, enchant: 10 }],
          // Who gathers gets tasks that want materials.
          skills: ['挖矿', '采集', '剥取'].map((skill) => ({ skill: `生活/${skill}`, level: 9 })),
        },
      ],
    },
  ],
  guilds: [],
};

describe('27 · the rewards of the activity page', () => {
  const harness = new MobileDeviceHarness();
  const activity = async () => (await harness.snap())?.activity;
  const tasks = async () => (await activity())?.daily?.tasks;
  const cards = async () => ((await activity())?.daily?.cards ?? []) as any[];

  /** Put `count` of an item in the bag, by mail. */
  const receive = async (item: string, count: number) => {
    await harness.debugSimPost(
      `/debug/simulation/mailbox/send?name=${encodeURIComponent(HERO)}&title=${encodeURIComponent('材料')}&item=${encodeURIComponent(item)}&count=${count}&gold=1`,
    );
    await harness.tapHud('menu.more');
    await harness.tapHud('more.mail');
    await harness.waitUntil(
      async () => (((await harness.snap())?.mailbox?.rows ?? []).length > 0 ? true : null),
      8_000,
      `the mail with ${item}`,
    );
    await harness.tapHud('mail.claim_all');
    await harness.waitUntil(
      async () => ((await harness.snap()).mailbox.rows.every((row: any) => !row.claimable) ? true : null),
      8_000,
      `${item} taken`,
    );
    await harness.tapHud('mail.del_read');
    await harness.waitUntil(
      async () => ((await harness.snap()).mailbox.rows.length === 0 ? true : null),
      8_000,
      'the mail is gone',
    );
    await harness.tapHud('sheet.mail.close');
  };
  const open = async (tab: string) => {
    if (!(await harness.hudMap())['sheet.activity']) {
      await harness.tapHud('menu.more');
      await harness.tapHud('more.activity');
      await harness.waitForHud('sheet.activity', 8_000);
    }
    await harness.tapHud(`sheet.activity.tab.${tab}`);
  };

  beforeAll(async () => {
    await harness.start({ worldJson: WORLD, recordSlug: 'e2e_27_daily_rewards' });
    await harness.launchApp({ clearData: true });
    await harness.loginExisting({ account: 'daily-rewards-account' });
  });

  afterAll(async () => {
    await harness.stop();
  });

  it('TC-27.1: the goals of the day run by themselves and have no 放弃', async () => {
    // Act
    await open('daily');

    // Assert
    const { quests, daily } = await activity();
    expect(quests.length).toBeGreaterThan(0);
    expect(daily.acceptable).toBe(0);
    expect((await harness.hudMap())['daily.accept_all']).toBeDefined();
    expect(Object.keys(await harness.hudMap()).filter((id) => id.startsWith('activity.quest.abandon.'))).toEqual([]);
  });

  it('TC-27.2: a task of the day that was picked goes back with 放弃', async () => {
    // Arrange
    await open('tasks');
    const first = async () => (await tasks())?.options?.[0]?.state;
    await harness.tapHud('daily.task.0.choose');
    await harness.waitUntil(async () => ((await first()) === 'chosen' ? true : null), 8_000, 'picked');
    await harness.tapHud('sheet.activity.close');
    await open('daily');
    const at = (await activity()).quests.findIndex((one: any) => one.canGiveUp);

    // Act
    await harness.tapHud(`activity.quest.abandon.${at}`);
    await harness.tapHud('prompt.confirm');

    // Assert
    await harness.waitUntil(async () => ((await first()) === 'open' ? true : null), 8_000, 'back among the options');
  });

  it('TC-27.3: 收购 takes the material of today and pays for it', async () => {
    // Arrange
    await open('purchase');
    const wanted = await harness.waitUntil(async () => (await tasks())?.purchases?.[0] ?? null, 8_000, 'purchases');
    const left = (await tasks()).purchasesLeft as number;
    await harness.tapHud('sheet.activity.close');
    await receive(wanted.material, wanted.count);
    await open('purchase');
    await harness.waitUntil(
      async () => ((await tasks()).purchases[0].have >= wanted.count ? true : null),
      8_000,
      `${wanted.count} ${wanted.material} counted`,
    );

    // Act
    await harness.tapHud('daily.task.0.sell');

    // Assert
    await harness.waitUntil(async () => ((await tasks()).purchasesLeft === left - 1 ? true : null), 8_000, 'one sold');
    expect((await tasks()).purchases[0].have).toBe(0);
    expect((await tasks()).notice).toContain(`收购了${wanted.material}`);
  });

  it('TC-27.4: a material task is delivered and gives the reward that is picked', async () => {
    // Arrange
    await open('tasks');
    const task = await harness.waitUntil(
      async () => ((await tasks())?.options ?? []).find((one: any) => one.deliver && one.state === 'open') ?? null,
      8_000,
      'a task that wants materials',
    );
    await harness.tapHud(`daily.task.${task.index}.choose`);
    const now = async () => (await tasks()).options.find((one: any) => one.index === task.index);
    await harness.waitUntil(async () => ((await now()).state === 'chosen' ? true : null), 8_000, 'chosen');
    await harness.tapHud('sheet.activity.close');
    await receive(/^上交(.+) ×/.exec(task.title)![1], task.required);
    await open('tasks');
    await harness.waitUntil(async () => ((await now()).ready ? true : null), 8_000, 'enough of it');

    // Act
    await harness.tapHud(`daily.task.${task.index}.deliver`);
    await harness.waitUntil(async () => ((await now()).state === 'done' ? true : null), 8_000, 'delivered');
    const picks = (await tasks()).rewards.find((one: any) => one.deliver).count as number;
    await harness.tapHud('daily.pick_deliver.0');

    // Assert
    await harness.waitUntil(
      async () => {
        const row = (await tasks()).rewards.find((one: any) => one.deliver);
        return (row?.count ?? 0) === picks - 1 ? true : null;
      },
      8_000,
      'the reward is picked',
    );
  });

  it('TC-27.5: an achievement is claimed once and says what it gave', async () => {
    // Arrange
    await open('weekly');
    const mine = async () =>
      (((await activity())?.weekly?.achievements ?? []) as any[]).find((one) => one.id === 'enhance_10');
    await harness.waitUntil(async () => ((await mine())?.achieved ? true : null), 8_000, '初露锋芒 reached');
    const { gold } = (await harness.snap()).hero;

    // Act
    await harness.tapHud('activity.achievement.enhance_10');

    // Assert
    await harness.waitUntil(async () => ((await mine()).claimed ? true : null), 8_000, 'claimed');
    expect((await harness.snap()).hero.gold).toBeGreaterThan(gold);
    await harness.waitUntil(
      async () => ((await harness.hudMap())['activity.achievement.enhance_10'] ? null : true),
      4_000,
      'the button is gone',
    );
  });

  it('TC-27.5b: weekly chests display thresholds and respond to tap', async () => {
    // Arrange
    await open('weekly');
    await harness.waitForHud('activity.weekly.0', 5_000);
    const hud = await harness.hudMap();
    expect(hud['activity.weekly.0']).toBeDefined();
    expect(hud['activity.weekly.1']).toBeDefined();
    expect(hud['activity.weekly.2']).toBeDefined();
    const texts = await harness.hudTexts();
    expect(texts['activity.weekly.0']).toContain('300');
    expect(texts['activity.weekly.1']).toContain('500');
    expect(texts['activity.weekly.2']).toContain('700');

    // Act
    const before = ((await activity())?.weekly?.chests ?? [])[0];
    await harness.tapHud('activity.weekly.0');

    // Assert
    if (before?.claimable) {
      await harness.waitUntil(
        async () => (((await activity())?.weekly?.chests ?? [])[0]?.claimed ? true : null),
        8_000,
        'weekly chest 0 claimed',
      );
    } else {
      await harness.waitUntil(
        async () => ((await activity())?.weekly?.chests?.length === 3 ? true : null),
        4_000,
        'weekly chest state settled',
      );
    }
  });

  it('TC-27.6: 前往 on a card closes the page and walks there', async () => {
    // Arrange
    await open('daily');
    const card = (await cards()).find((one) => one.leaves && one.button === '前往');
    expect(card).toBeDefined();

    // Act
    await harness.tapHud(`daily.card.${card.id}.act`);

    // Assert
    await harness.waitUntil(
      async () => ((await harness.hudMap())['sheet.activity'] === undefined ? true : null),
      5_000,
      'the page is closed',
    );
    harness.assertNoJsExceptions();
  });
});
