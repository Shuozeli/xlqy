import { afterAll, beforeAll, describe, expect, it } from 'vitest';
import { MobileDeviceHarness } from './harness';

const WORLD = {
  format: 'xlqy-test-world',
  id: 'mobile/assistant-pages',
  random_seed: 260828,
  clock: { kind: 'system' },
  accounts: [
    {
      id: 'assistant-pages-account',
      password: { kind: 'test-default' },
      characters: [
        {
          id: 'assistant-pages-player',
          name: '助手细调己',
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
          bag: [{ slot: 0, item: '元神丹', quantity: 3 }],
          skills: [{ skill: '道家/剑术/001', level: 5 }],
          quick_skills: [{ slot: 0, skill: '道家/剑术/001' }],
        },
      ],
    },
  ],
  guilds: [],
};

describe('28 · 仙侣助手: the settings and pages the fighting suites leave out', () => {
  const harness = new MobileDeviceHarness();
  const assistant = async () => (await harness.snap())?.assistant;
  const when = (ready: (now: any) => boolean, label: string) =>
    harness.waitUntil(async () => {
      const now = await assistant();
      return now && ready(now) ? now : null;
    }, 8_000, label);
  const tab = (id: string) => harness.tapHud(`sheet.assistant.tab.${id}`);
  const open = async () => {
    await harness.tapHud('menu.more');
    await harness.tapHud('more.assistant');
    await harness.waitForHud('sheet.assistant', 8_000);
    await when((now) => now.synchronized, 'the settings of the server');
  };

  beforeAll(async () => {
    await harness.start({ worldJson: WORLD, recordSlug: 'e2e_28_assistant_pages' });
    await harness.launchApp({ clearData: true });
    await harness.loginExisting({ account: 'assistant-pages-account' });
    await open();
  });

  afterAll(async () => {
    await harness.stop();
  });

  it('TC-28.1: 显示血量数字 is saved with the other settings', async () => {
    // Arrange
    await tab('basic');
    const { showLife } = await assistant();

    // Act
    await harness.tapHud('assistant.opt.show_life');
    await when((now) => now.dirty, 'something to save');
    await harness.applyAssistant();

    // Assert
    expect((await assistant()).showLife).toBe(!showLife);
  });

  it('TC-28.2: a grade of monsters is left out and taken back', async () => {
    // Arrange
    const [grade] = (await assistant()).attackGrades;
    const is = (now: any) => now.attackGrades.find((one: any) => one.grade === grade.grade).on;

    // Act
    await harness.tapHud(`assistant.grade.${grade.grade}`);

    // Assert
    await when((now) => is(now) !== grade.on, `${grade.label} changed`);
    await harness.applyAssistant();
    await harness.tapHud(`assistant.grade.${grade.grade}`);
    await when((now) => is(now) === grade.on, `${grade.label} as before`);
    await harness.applyAssistant();
  });

  it('TC-28.3: 效率保护 has a switch and a time', async () => {
    // Arrange
    await tab('guard');
    const before = (await assistant()).efficiency;

    // Act
    await harness.tapHud('assistant.efficiency.toggle');
    await when((now) => now.efficiency.enabled !== before.enabled, 'switched');
    await harness.tapHud('assistant.efficiency.interval.up');

    // Assert
    await when((now) => now.efficiency.interval > before.interval, 'a longer time');
    await harness.applyAssistant();
    expect((await assistant()).dirty).toBe(false);
  });

  it('TC-28.4: a support skill has a switch of its own', async () => {
    // Arrange
    await tab('skills');
    const [before] = (await assistant()).supportSkills;

    // Act
    await harness.tapHud('assistant.skill.support.0.toggle');

    // Assert
    await when((now) => now.supportSkills[0].enabled !== before.enabled, 'switched');
    await harness.applyAssistant();
  });

  it('TC-28.5: a name nearby goes into the list with one tap', async () => {
    // Arrange
    await harness.eval(`window.xlqy_cmd && window.xlqy_cmd("previewreward npc-template/npc-list/山鸡")`);
    await tab('filters');
    const { nearby } = await when((now) => now.nearby.combat.length > 0, 'monsters nearby');

    // Act
    await harness.tapHud('assistant.filter.near.0');

    // Assert
    await when((now) => now.filters.combat.text.includes(nearby.combat[0]), `${nearby.combat[0]} in the list`);
    await harness.applyAssistant();
  });

  it('TC-28.6: 物品 uses what is chosen, and opens a shop and the warehouse', async () => {
    // Arrange
    const pills = async () =>
      (((await harness.snap())?.bag?.items ?? []) as any[]).find((item) => item.name === '元神丹')?.qty ?? 0;
    await tab('items');
    await harness.tapHud('assistant.items.container.1');
    const { items } = await when(
      (now) => now.items.rows.some((row: any) => row.name === '元神丹'),
      'the pills listed',
    );

    // Act
    await harness.tapHud(`assistant.items.row.${items.rows.find((row: any) => row.name === '元神丹').idx}`);
    await harness.tapHud('assistant.items.use');

    // Assert
    await harness.waitUntil(async () => ((await pills()) === 2 ? true : null), 8_000, 'one pill used');

    // Act, Assert
    await harness.tapHud('assistant.items.storage');
    await harness.waitForHud('sheet.storage', 8_000);
    await harness.tapHud('sheet.storage.close');
    await open();
    await tab('items');
    await harness.tapHud('assistant.items.shop');
    await harness.tapHud('assistant.items.shop.choice.0');
    await harness.waitForHud('sheet.shop', 8_000);
    await harness.tapHud('sheet.shop.close');
  });

  it('TC-28.7: 任务 lists what was done and how often', async () => {
    // Arrange
    if (!(await harness.hudMap())['sheet.assistant']) await open();
    await tab('tasks');

    // Act
    await harness.tapHud('assistant.tasks.refresh');

    // Assert
    await harness.waitForHud('assistant.tasks.row.0', 8_000);
    await harness.waitUntil(
      async () => ((await harness.hudTexts())['assistant.tasks.row.0'].includes('完成过') ? true : null),
      8_000,
      'the number of the server',
    );
    await harness.tapHud('sheet.assistant.close');
  });

  it('TC-28.8: 学习助手 opens the talk that teaches', async () => {
    // Arrange
    await open();
    await tab('exchange');

    // Act
    await harness.tapHud('assistant.learn.2');

    // Assert
    const convo = await harness.waitUntil(async () => (await harness.snap())?.convo ?? null, 8_000, 'a talk');
    expect(convo.choices.length + convo.text.length).toBeGreaterThan(0);
    await harness.leaveDialogue();
  });

  it('TC-28.9: conflict banner reloads server authority on tap', async () => {
    // Arrange: establish a saved revision, then submit a stale revision write.
    await open();
    await tab('basic');
    await harness.eval(`window.xlqy_cmd && window.xlqy_cmd("assistantconfigstale")`);
    await when((now) => now.conflict === true, 'conflict banner shown');
    await harness.waitForHud('assistant.reload', 5_000);

    // Act
    await harness.tapHud('assistant.reload');

    // Assert
    await when((now) => !now.conflict && !now.dirty, 'conflict cleared by reload');
  });

  it('TC-28.10: legacy filter rules are cleared from the filter page', async () => {
    // Arrange: seed a legacy combat filter rule so the banner and clear button appear.
    await harness.eval(`window.xlqy_cmd && window.xlqy_cmd("assistantlegacyfilter")`);
    await when((now) => (now.legacyFilters?.length ?? 0) > 0, 'legacy filter present');
    await harness.waitForHud('assistant.legacy_go', 5_000);

    // Act
    await harness.tapHud('assistant.legacy_go');
    await harness.waitForHud('assistant.filter.legacy.combat', 5_000);
    await harness.tapHud('assistant.filter.legacy.combat');

    // Assert
    await when((now) => (now.legacyFilters?.length ?? 0) === 0, 'legacy filter discarded');
    await harness.tapHud('sheet.assistant.close');
    harness.assertNoJsExceptions();
  });
});
