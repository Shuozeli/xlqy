import { afterAll, beforeAll, describe, expect, it } from 'vitest';
import { MobileDeviceHarness, sleep } from './harness';

const SUITE_06_WORLD = {
  format: 'xlqy-test-world',
  id: 'mobile/dialogue-and-task-lifecycle',
  random_seed: 260606,
  clock: { kind: 'system' },
  accounts: [
    {
      id: 'task-suite-account',
      password: { kind: 'test-default' },
      characters: [
        {
          id: 'story-dialogue-char',
          name: '剧情探索甲',
          archetype: 'fresh-character',
          profession: 'taoist',
          gender: 'female',
          level: 90,
          ascension: 3,
          location: { map: '杭州城', x: 20780, y: 8944 },
          bag: [{ slot: 0, item: '奇门遁甲符', quantity: 1 }],
        },
        {
          id: 'task-accept-char',
          name: '任务猎人乙',
          archetype: 'fresh-character',
          profession: 'taoist',
          gender: 'male',
          level: 90,
          ascension: 3,
          location: { map: '杭州城', x: 8142, y: 7777 },
        },
        {
          id: 'task-turnin-char',
          name: '任务交付丙',
          archetype: 'fresh-character',
          profession: 'taoist',
          gender: 'female',
          level: 90,
          ascension: 3,
          attributes: {
            strength: 10000,
            celerity: 10000,
            body: 500,
            soul: 500,
          },
          currencies: { gold: 1000 },
          location: { map: '杭州城', x: 7136, y: 9904 },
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
                    initial: 19,
                  },
                ],
              },
            ],
          },
        },
      ],
    },
  ],
  guilds: [],
};

describe('06 · Multi-Page/Branch/Input NPC Dialogue & Full Task Lifecycle', () => {
  const harness = new MobileDeviceHarness();

  beforeAll(async () => {
    await harness.start({
      worldJson: SUITE_06_WORLD,
      recordSlug: 'e2e_06_dialogue_and_task_lifecycle',
    });
  });

  afterAll(async () => {
    await harness.stop();
  });

  async function drainDialogue(preferKeywords: string[] = []): Promise<void> {
    const deadline = Date.now() + 20_000;
    while (Date.now() < deadline) {
      const convo = (await harness.snap())?.convo;
      if (!convo) return;
      const choices = (convo.choices ?? []) as Array<{ idx: number; label: string }>;
      const prevSig = JSON.stringify([convo.page, convo.text, choices]);
      if (choices.length > 0) {
        const picked =
          choices.find((ch) => preferKeywords.some((kw) => ch.label.includes(kw))) ?? choices[0];
        await harness.tapHud(`dialogue.choice.${picked.idx}`);
      } else {
        await harness.tapHud('dialogue.continue');
      }
      await harness.waitUntil(
        async () => {
          const next = (await harness.snap())?.convo;
          if (!next) return true;
          return JSON.stringify([next.page, next.text, next.choices ?? []]) !== prevSig
            ? true
            : null;
        },
        6_000,
        'dialogue step advanced during drainDialogue',
      );
    }
  }

  async function selectCharacter(name: string): Promise<void> {
    const chars = ((await harness.snap()).session.characters ?? []) as Array<{ name: string }>;
    const idx = chars.findIndex((c) => c.name === name);
    expect(idx).toBeGreaterThanOrEqual(0);
    await harness.tapHud(`select.slot.${idx}`);
    await sleep(100);
    await harness.tapHud('select.enter');
    await harness.waitUntil(
      async () => {
        const [st, r] = await Promise.all([harness.snap(), harness.renderReport()]);
        return st?.inGame && st?.hero?.name === name && r.map?.background?.ready && r.player?.sprite_drawn
          ? true
          : null;
      },
      15_000,
      `entered world as ${name}`,
    );
  }

  async function talkToNearbyNpc(npcName: string): Promise<void> {
    const npcId = await harness.waitUntil(
      async () => {
        const r = await harness.renderReport();
        const ent = (r.entities ?? []).find((e: any) => e.name === npcName);
        return ent?.id ? (ent.id as string) : null;
      },
      8_000,
      `nearby NPC ${npcName}`,
    );
    const talks = ((await harness.snap())?.interact?.talk ?? []) as Array<{ id: string }>;
    if (talks[0]?.id === npcId) {
      await harness.tapHud('hud.talk');
    } else {
      await harness.act('interact', npcId);
    }
    await harness.waitUntil(
      async () => (Boolean((await harness.snap())?.convo) ? true : null),
      10_000,
      `dialogue opened with ${npcName}`,
    );
  }

  async function pickDialogueChoiceContaining(substr: string): Promise<void> {
    const deadline = Date.now() + 25_000;
    while (Date.now() < deadline) {
      const convo = (await harness.snap())?.convo;
      if (!convo) break;
      const choices = (convo.choices ?? []) as Array<{ idx: number; label: string }>;
      const match =
        choices.find((c) => c.label.trim() === substr) ??
        choices.find((c) => c.label.includes(substr) && !c.label.includes(`不${substr}`));
      if (match) {
        const prevSig = JSON.stringify([convo.text, choices]);
        await harness.tapHud(`dialogue.choice.${match.idx}`);
        await harness.waitUntil(
          async () => {
            const next = (await harness.snap())?.convo;
            if (!next) return true;
            return JSON.stringify([next.text, next.choices ?? []]) !== prevSig ? true : null;
          },
          6_000,
          `dialogue advanced after picking "${substr}"`,
        );
        return;
      }
      if (choices.length === 0) {
        const prevSig = JSON.stringify([convo.page, convo.text, choices]);
        await harness.tapHud('dialogue.continue');
        await harness.waitUntil(
          async () => {
            const next = (await harness.snap())?.convo;
            if (!next) return true;
            return JSON.stringify([next.page, next.text, next.choices ?? []]) !== prevSig
              ? true
              : null;
          },
          6_000,
          `dialogue advanced via continue while seeking "${substr}"`,
        );
      } else {
        await sleep(160);
      }
    }
    throw new Error(`Choice containing "${substr}" not found in dialogue`);
  }

  it('TC-06.1..06.9: paginates stories, branches choices, submits input prompts, queries/accepts/hints/autofinds/abandons tasks, and turns in completed objectives', async () => {
    await harness.launchApp({ clearData: true });
    await harness.fillInput('login.account', 'task-suite-account');
    await harness.fillInput('login.password', 'pass1234');
    await harness.tapHud('login.submit');
    await harness.waitForHud('select.panel', 12_000);
    await selectCharacter('剧情探索甲');

    // TC-06.1, TC-06.2 & TC-06.3: Talk to 故事老人 -> continue -> 2 branch options -> multi-page story pagination
    await talkToNearbyNpc('故事老人');
    await harness.tapHud('dialogue.continue');
    await harness.waitUntil(
      async () => (((await harness.snap())?.convo?.choices ?? []).length >= 2 ? true : null),
      5_000,
      '故事老人 2 branch options visible',
    );
    await harness.tapHud('dialogue.choice.0');
    const page1Text = await harness.waitUntil(
      async () => {
        const txt = String((await harness.snap())?.convo?.text ?? '');
        return txt.length > 5 ? txt : null;
      },
      5_000,
      '故事老人 branch 0 page 1 text loaded',
    );
    await harness.tapHud('dialogue.continue');
    await harness.waitUntil(
      async () => {
        const nextText = (await harness.snap())?.convo?.text;
        return nextText && nextText !== page1Text ? true : null;
      },
      5_000,
      'multi-page story advanced locally via dialogue.continue',
    );
    for (let step = 0; step < 8; step++) {
      const c = (await harness.snap())?.convo;
      if (!c) break;
      await harness.tapHud('dialogue.continue');
      await sleep(260);
    }
    await harness.waitUntil(
      async () => ((await harness.snap())?.convo === null ? true : null),
      5_000,
      'completed all pages of 故事老人 story',
    );

    // TC-06.4: Input-type dialogue via 奇门遁甲符 ("输入NPC名称" -> "智者" -> consumes talisman & teleports!)
    const posBeforeInput = (await harness.snap()).hero;
    await harness.tapHud('menu.inventory');
    await harness.waitForHud('sheet.bag', 5_000);
    await harness.tapHud('bag.slot.0');
    await sleep(100);
    await harness.tapHud('bag.use_btn');
    await harness.tapHud('sheet.bag.close');

    await harness.waitForHud('dialogue.input', 6_000);
    await harness.fillInput('dialogue.input', '智者');
    await sleep(100);
    await harness.tapHud('dialogue.submit');
    await harness.waitUntil(
      async () => {
        const s = await harness.snap();
        const talismanGone = !(s?.bag?.items ?? []).some((i: any) => i.name === '奇门遁甲符');
        const moved = Math.hypot(s.hero.x - posBeforeInput.x, s.hero.y - posBeforeInput.y) > 200;
        return !s.convo && talismanGone && moved ? true : null;
      },
      8_000,
      'dialogue.submit consumed 奇门遁甲符 and teleported to 智者',
    );

    // Switch to Character #2 (任务猎人乙) for TC-06.5, TC-06.6, TC-06.7, TC-06.9
    await harness.act('logout', 'login');
    await harness.waitForHud('login.panel', 10_000);
    await harness.fillInput('login.account', 'task-suite-account');
    await harness.fillInput('login.password', 'pass1234');
    await harness.tapHud('login.submit');
    await harness.waitForHud('select.panel', 12_000);
    await selectCharacter('任务猎人乙');

    // TC-06.5: Available task query tab + navigate button
    await harness.tapHud('menu.task');
    await harness.waitForHud('sheet.tasks', 5_000);
    await harness.tapHud('sheet.tasks.tab.query');
    await harness.waitUntil(
      async () => (((await harness.snap())?.tasks?.query ?? []).length > 0 ? true : null),
      8_000,
      'available task query rows populated from server',
    );
    await harness.tapHud('tasks.query_go.0');
    await sleep(350);
    await harness.act('stick_stop');
    await sleep(150);

    // TC-06.6: Accept 【启缘篇】消灭害虫 via 新手指导员 -> 严老汉
    await talkToNearbyNpc('新手指导员');
    await pickDialogueChoiceContaining('新手任务');
    await pickDialogueChoiceContaining('消灭害虫');
    await pickDialogueChoiceContaining('需要');
    await sleep(400);

    await talkToNearbyNpc('严老汉');
    await pickDialogueChoiceContaining('既然这样');
    await drainDialogue();

    await harness.waitUntil(
      async () => {
        const qs = (await harness.snap())?.tasks?.quests ?? [];
        return qs.some((q: any) => q.title.includes('消灭害虫')) ? true : null;
      },
      8_000,
      '【启缘篇】消灭害虫 accepted into active quests (0 / 20)',
    );

    // TC-06.7 & TC-06.9: Task Hint, Auto-Find Navigation, and Abandon Task!
    await harness.tapHud('menu.task');
    await harness.waitForHud('sheet.tasks', 5_000);
    const pestQuest = ((await harness.snap()).tasks.quests as any[]).find((q) =>
      q.title.includes('消灭害虫'),
    );
    expect(pestQuest).toBeDefined();
    await harness.tapHud(`tasks.row.${pestQuest.idx}`);
    await sleep(120);
    await harness.tapHud('tasks.hint');
    await sleep(400);
    if ((await harness.snap())?.convo) {
      await drainDialogue();
    }
    if (!(await harness.hudMap())['sheet.tasks']) {
      await harness.tapHud('menu.task');
      await harness.waitForHud('sheet.tasks', 5_000);
      await harness.tapHud(`tasks.row.${pestQuest.idx}`);
      await sleep(120);
    }
    await harness.tapHud('tasks.autofind');
    await sleep(400);
    await harness.act('stick_stop');
    await sleep(150);

    await harness.tapHud('menu.task');
    await harness.waitForHud('sheet.tasks', 5_000);
    const pestQuest2 = ((await harness.snap()).tasks.quests as any[]).find((q) =>
      q.title.includes('消灭害虫'),
    );
    await harness.tapHud(`tasks.row.${pestQuest2.idx}`);
    await sleep(120);
    await harness.tapHud('tasks.abandon');
    await harness.waitForHud('prompt.confirm', 5_000);
    await harness.tapHud('prompt.confirm');
    await harness.waitUntil(
      async () => {
        const qs = (await harness.snap())?.tasks?.quests ?? [];
        return !qs.some((q: any) => q.title.includes('消灭害虫')) ? true : null;
      },
      8_000,
      'abandoned 【启缘篇】消灭害虫 removed from active quests',
    );
    await harness.tapHud('sheet.tasks.close');

    // Switch to Character #3 (任务交付丙, 19/20 花蝴蝶 beside 严老汉) for TC-06.8: Complete final kill & turn in for rewards!
    await harness.act('logout', 'login');
    await harness.waitForHud('login.panel', 10_000);
    await harness.fillInput('login.account', 'task-suite-account');
    await harness.fillInput('login.password', 'pass1234');
    await harness.tapHud('login.submit');
    await harness.waitForHud('select.panel', 12_000);
    await selectCharacter('任务交付丙');

    const preTurnInGold = (await harness.snap()).hero.gold as number;
    const hPos = (await harness.snap()).hero;
    await harness.debugSimPost(
      `/debug/simulation/combat/showcase?map=${encodeURIComponent(hPos.map)}&name=${encodeURIComponent('花蝴蝶')}&x=${hPos.x + 392 + 48}&y=${hPos.y}&count=1&reset=true`,
    );
    await harness.waitUntil(
      async () => {
        const r = await harness.renderReport();
        return (r.entities ?? []).some((e: any) => e.name === '花蝴蝶') ? true : null;
      },
      6_000,
      '花蝴蝶 spawned for 20th kill',
    );
    await harness.tapHud('hud.cycle_target');
    await sleep(120);
    await harness.tapHud('hud.attack');

    await harness.waitUntil(
      async () => {
        const q = ((await harness.snap())?.tasks?.quests ?? []).find((t: any) =>
          t.title.includes('消灭害虫'),
        );
        return q?.objectives?.[0]?.complete === true ? true : null;
      },
      10_000,
      'task objective reached 20 / 20 ✓',
    );

    // Turn in to 严老汉 and collect gold + 清酒 + 蓝染巾!
    await talkToNearbyNpc('严老汉');
    await drainDialogue(['害虫', '蝴蝶']);

    await harness.waitUntil(
      async () => {
        const s = await harness.snap();
        const hasWine = (s?.bag?.items ?? []).some((i: any) => i.name === '清酒');
        return s.hero.gold > preTurnInGold && hasWine ? true : null;
      },
      10_000,
      'task turned in and rewarded gold + 清酒',
    );

    harness.assertNoJsExceptions();
  });
});
