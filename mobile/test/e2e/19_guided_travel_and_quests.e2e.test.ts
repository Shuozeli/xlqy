import { afterAll, beforeAll, describe, expect, it } from 'vitest';
import { MobileDeviceHarness } from './harness';

/** 自动寻路 (walk to a person on another map) and 自动任务 (hunt, hand in). */
const character = (id: string, name: string, x: number, y: number, extra = {}) => ({
  id,
  name,
  archetype: 'fresh-character',
  profession: 'taoist',
  gender: 'female',
  level: 90,
  ascension: 3,
  attributes: { strength: 10000, celerity: 10000, body: 5000, soul: 5000 },
  currencies: { gold: 1000 },
  location: { map: '杭州城', x, y },
  ...extra,
});

const WORLD = {
  format: 'xlqy-test-world',
  id: 'mobile/guided-travel-and-quests',
  random_seed: 261213,
  clock: { kind: 'system' },
  accounts: [
    {
      id: 'guide-suite-account',
      password: { kind: 'test-default' },
      characters: [
        character('guide-traveller', '寻路旅人甲', 2000, 1600),
        character('guide-newcomer', '刚来的新人', 7600, 9500, { level: 1, ascension: 0 }),
        character('guide-quester', '自动任务乙', 7136, 9904, {
          // 仙侣助手 only fights with skills that are on the quick bar.
          equipment: [{ slot: 'weapon', item: '青霜剑' }],
          skills: [{ skill: '道家/剑术/001', level: 5 }],
          quick_skills: [{ slot: 0, skill: '道家/剑术/001' }],
          tasks: {
            variables: { 消灭害虫: 1 },
            active: [
              {
                id: '【启缘篇】消灭害虫',
                title: '【启缘篇】消灭害虫',
                step: 1,
                kill_objectives: [
                  {
                    id: 'checkpoint/【启缘篇】消灭害虫/花蝴蝶',
                    target: '花蝴蝶',
                    required: 20,
                    initial: 18,
                  },
                ],
              },
            ],
          },
        }),
      ],
    },
  ],
  guilds: [],
};

describe('19 · Guided travel and guided quests', () => {
  const harness = new MobileDeviceHarness();

  beforeAll(async () => {
    await harness.start({ worldJson: WORLD, recordSlug: 'e2e_19_guided_travel_and_quests' });
  });

  afterAll(async () => {
    await harness.stop();
  });

  const guide = async () => (await harness.snap())?.guide;

  async function login(name: string): Promise<void> {
    await harness.launchApp({ clearData: true });
    await harness.waitForHud('login.panel', 30_000);
    await harness.fillInput('login.account', 'guide-suite-account');
    await harness.fillInput('login.password', 'pass1234');
    await harness.tapHud('login.submit');
    await harness.waitForHud('select.panel', 12_000);
    const chars = (await harness.snap()).session.characters as Array<{ name: string }>;
    await harness.tapHud(`select.slot.${chars.findIndex((c) => c.name === name)}`);
    await harness.tapHud('select.enter');
    await harness.waitUntil(
      async () => ((await harness.snap())?.hero?.name === name ? true : null),
      30_000,
      `${name} in game`,
    );
  }

  it('walks to a person on another map, and the stick stops the walk', async () => {
    await login('寻路旅人甲');
    await harness.tapHud('hud.map_pill');
    await harness.waitForHud('sheet.map', 5_000);
    await harness.fillInput('map.filter', '天目山');
    await harness.tapHud('map.world.0');
    await harness.waitUntil(
      async () => ((await guide())?.route?.length > 0 ? true : null),
      5_000,
      'a route to 天目山',
    );
    await harness.waitUntil(
      async () => ((await harness.snap())?.hero?.map === '天目山' ? true : null),
      90_000,
      'the character walked through the portal to 天目山',
    );

    await harness.act('stick', '', 1000, 0);
    await harness.act('stick_stop');
    await harness.waitUntil(
      async () => ((await guide())?.active === false ? true : null),
      5_000,
      'the stick stopped the guide',
    );
  }, 180_000);

  it('leads a newcomer without a quest to the person with the first one', async () => {
    await harness.act('logout', 'login');
    await login('刚来的新人');
    await harness.waitForHud('hud.quest.auto', 8_000);
    expect((await guide())?.tip?.npc).toBe('严老汉');

    await harness.tapHud('hud.quest');
    await harness.waitUntil(
      async () => ((await harness.snap())?.convo ? true : null),
      60_000,
      'the newcomer talks to 严老汉',
    );
  }, 120_000);

  it('hunts the open goal and hands the quest in', async () => {
    await harness.act('logout', 'login');
    await login('自动任务乙');
    const title = await harness.waitForHud('hud.quest.auto', 8_000);
    expect(title).toBeDefined();
    const gold = (await harness.snap()).hero.gold as number;

    await harness.tapHud('hud.quest.auto');
    await harness.waitUntil(
      async () => ((await guide())?.auto ? true : null),
      5_000,
      'guided quest started',
    );
    const startedAt = Date.now();
    const trail: string[] = [];
    let last = '';
    const done = harness.waitUntil(
      async () => {
        const snap = await harness.snap();
        const { status, quest } = snap?.guide ?? {};
        const { x, y, autoplay, dead } = snap?.hero ?? {};
        last = JSON.stringify({ x, y, autoplay, dead, convo: snap?.convo, reconnect: snap?.reconnectMsg });
        const line = `${status} | ${quest?.goal}`;
        if (!trail.at(-1)?.endsWith(line)) {
          trail.push(`${Math.round((Date.now() - startedAt) / 1000)}s ${line}`);
        }
        const wine = (snap?.bag?.items ?? []).some((i: any) => i.name === '清酒');
        return wine && snap.hero.gold > gold ? true : null;
      },
      360_000,
      'two 花蝴蝶 killed, 严老汉 visited and the reward received',
    );
    await done.catch((error) => {
      const front = harness.adb('shell', 'dumpsys window | grep mCurrentFocus');
      throw new Error(`${error.message}\n${trail.join('\n')}\n${last}\n${front}`);
    });
  }, 420_000);
});
