import { afterAll, beforeAll, describe, expect, it } from 'vitest';
import { MobileDeviceHarness } from './harness';

/** More mails than one page of the list holds. */
const MAILS = 25;

const WORLD = {
  format: 'xlqy-test-world',
  id: 'mobile/settings-hud-bag-and-mail',
  random_seed: 260826,
  clock: { kind: 'system' },
  accounts: [
    {
      id: 'small-things-account',
      password: { kind: 'test-default' },
      characters: [
        {
          id: 'small-things-player',
          name: '琐事行者丁',
          archetype: 'fresh-character',
          profession: 'taoist',
          gender: 'female',
          level: 60,
          ascension: 2,
          attributes: { strength: 200, celerity: 200, body: 200, soul: 200 },
          currencies: { gold: 100000 },
          pools: { life: 100 },
          location: { map: '杭州城', x: 8142, y: 7777 },
          equipment: [{ slot: 'weapon', item: '青霜剑' }],
          bag: [
            { slot: 0, item: '元神丹', quantity: 6 },
            { slot: 1, item: '金鳞刀', item_class: 0, quality: 0 },
          ],
        },
      ],
    },
  ],
  guilds: [],
};

describe('26 · settings, HUD, bag, mail: the small switches', () => {
  const harness = new MobileDeviceHarness();
  const settings = async () => (await harness.snap())?.settings;
  const open = async (key: string) => {
    await harness.tapHud('menu.more');
    await harness.tapHud(`more.${key}`);
    await harness.waitForHud(`sheet.${key}`, 8_000);
  };
  const option = async (idx: number) =>
    ((await settings()).options as any[]).find((row) => row.idx === idx).checked as boolean;

  beforeAll(async () => {
    await harness.start({ worldJson: WORLD, recordSlug: 'e2e_26_settings_hud_bag_mail' });
    await harness.launchApp({ clearData: true });
    await harness.loginExisting({ account: 'small-things-account' });
  });

  afterAll(async () => {
    await harness.stop();
  });

  it('TC-26.1: every switch of the settings changes and changes back', async () => {
    // Arrange
    await open('settings');
    const listed = ((await settings()).options as any[]).map((row) => row.idx as number);
    expect(listed.length).toBeGreaterThan(10);

    for (const idx of listed) {
      for (const wanted of [!(await option(idx)), await option(idx)]) {
        // Act
        await harness.tapHud(`settings.opt.${idx}`);

        // Assert
        await harness.waitUntil(
          async () => ((await option(idx)) === wanted ? true : null),
          5_000,
          `switch ${idx} is ${wanted}`,
        );
      }
    }
  });

  it('TC-26.2: 帧率上限 is 30 and 60', async () => {
    for (const fps of [30, 60]) {
      // Act
      await harness.tapHud(`settings.fps.${fps}`);

      // Assert
      await harness.waitUntil(
        async () => ((await settings()).frameCap === fps ? true : null),
        5_000,
        `${fps} frames`,
      );
    }
  });

  it('TC-26.3: 恢复默认设置 puts every switch back', async () => {
    // Arrange
    const [first] = (await settings()).options as any[];
    await harness.tapHud('settings.reset');
    await harness.tapHud('settings.reset');
    const start = await option(first.idx);
    await harness.tapHud(`settings.opt.${first.idx}`);
    await harness.waitUntil(async () => ((await option(first.idx)) !== start ? true : null), 5_000, 'changed');

    // Act
    await harness.tapHud('settings.reset');

    // Assert
    await harness.waitUntil(async () => ((await option(first.idx)) === start ? true : null), 5_000, 'as it was');
    await harness.tapHud('sheet.settings.close');
  });

  it('TC-26.4: 批量使用 opens the typed number of a stack', async () => {
    // Arrange
    const pills = async () =>
      (((await harness.snap())?.bag?.items ?? []) as any[]).find((item) => item.name === '元神丹')?.qty ?? 0;
    const { numen } = (await harness.snap()).character;
    await harness.tapHud('menu.inventory');
    await harness.tapHud('bag.slot.0');
    await harness.tapHud('bag.batch_btn');
    await harness.fillInput('bag.batch_input', '4');

    // Act
    await harness.tapHud('bag.batch_submit');

    // Assert
    await harness.waitUntil(async () => ((await pills()) === 2 ? true : null), 8_000, 'two pills left');
    expect((await harness.snap()).character.numen).toBeGreaterThan(numen);
    await harness.tapHud('sheet.bag.close');
  });

  it('TC-26.5: 自动回收 remembers its switch, its level and its tiers', async () => {
    // Arrange
    const auto = async () => (await harness.snap())?.recycle?.auto;
    await open('craft');
    await harness.tapHud('sheet.craft.tab.recycle');
    const before = await harness.waitUntil(async () => (await auto()) ?? null, 8_000, 'the rules');

    // Act
    await harness.tapHud('craft.auto_recycle');
    await harness.waitUntil(async () => ((await auto()).enabled !== before.enabled ? true : null), 5_000, 'switched');
    await harness.tapHud('craft.auto_recycle.up');
    await harness.waitUntil(
      async () => ((await auto()).maxLevel === before.maxLevel + 5 ? true : null),
      5_000,
      'five levels more',
    );
    await harness.tapHud('craft.auto_recycle.class.1');

    // Assert
    await harness.waitUntil(
      async () => ((await auto()).classMask === (before.classMask ^ 2) ? true : null),
      5_000,
      '法器 switched',
    );
    await harness.tapHud('craft.auto_recycle');
    await harness.waitUntil(async () => ((await auto()).enabled === before.enabled ? true : null), 5_000, 'and back');
    await harness.tapHud('sheet.craft.close');
  });

  it('TC-26.6: the mails turn page by page', async () => {
    // Arrange
    for (let k = 0; k < MAILS; k += 1) {
      await harness.debugSimPost(
        `/debug/simulation/mailbox/send?name=${encodeURIComponent('琐事行者丁')}&title=${encodeURIComponent(`信${k}`)}&item=${encodeURIComponent('金创药')}&count=1&gold=1`,
      );
    }
    const mailbox = async () => (await harness.snap())?.mailbox;
    const ids = async () => ((await mailbox()).rows as any[]).map((row) => row.id);
    await open('mail');
    await harness.waitUntil(async () => ((await mailbox())?.pages > 1 ? true : null), 8_000, 'two pages');
    const first = await ids();

    // Act
    await harness.tapHud('mail.next');

    // Assert
    await harness.waitUntil(async () => ((await mailbox()).page === 1 ? true : null), 5_000, 'page two');
    expect(await ids()).not.toEqual(first);
    await harness.tapHud('mail.prev');
    await harness.waitUntil(async () => ((await mailbox()).page === 0 ? true : null), 5_000, 'page one');
    expect(await ids()).toEqual(first);
    await harness.tapHud('sheet.mail.close');
  });

  it('TC-26.7: 问题反馈 is sent, answered, and the next one has to wait', async () => {
    // Arrange
    const feedback = async () => (await harness.snap())?.feedback;
    const send = async (text: string) => {
      await harness.fillInput('feedback.text', text);
      await harness.waitUntil(async () => ((await feedback()).draft === text ? true : null), 5_000, 'written');
      await harness.tapHud('feedback.send');
      await harness.waitUntil(async () => ((await feedback()).notice !== '' ? true : null), 8_000, 'an answer');
    };
    await open('settings');
    await harness.tapHud('settings.feedback');
    await harness.waitForHud('feedback.text', 8_000);

    // Act
    await send('背包打不开');
    const first = await feedback();
    const cleared = (await harness.hudTexts())['feedback.text'];
    await send('还有一个问题');
    const second = await feedback();

    // Assert
    expect([first.stored, first.draft, cleared]).toEqual([true, '', '']);
    expect([second.stored, second.draft]).toEqual([false, '还有一个问题']);
    await harness.tapHud('sheet.feedback.close');
    harness.assertNoJsExceptions();
  });
});
