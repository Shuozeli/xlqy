import { afterAll, beforeAll, describe, expect, it } from 'vitest';
import { MobileDeviceHarness, sleep } from './harness';

/** Maps the 土地卷轴 reaches under 华东 where a level 22 character gets its kill tasks. */
const SCROLL_MAPS = ['天台山', '天目山', '雁荡山', '仙霞岭秘道'];

const SUITE_14_WORLD = {
  format: 'xlqy-test-world',
  id: 'mobile/daily-commissions-loops-and-dungeons',
  random_seed: 261120,
  clock: { kind: 'system' },
  accounts: [
    {
      id: 'daily-full-account',
      password: { kind: 'test-default' },
      characters: [
        {
          id: 'daily-comm-player',
          name: '仙途日常甲',
          archetype: 'fresh-character',
          profession: 'taoist',
          gender: 'female',
          level: 22,
          ascension: 0,
          attributes: {
            strength: 500000,
            celerity: 200,
            body: 100000,
            soul: 500000,
            fight_points: 200,
            life_skill_points: 200,
          },
          currencies: { gold: 50000 },
          location: { map: '杭州城', x: 16605, y: 6309 }, // beside 钟步庭!
          equipment: [
            { slot: 'weapon', item: '青霜剑' },
            { slot: 'mount', item: '苍松' },
            {
              slot: 'pet',
              item: '雪刃虎',
              bound: true,
              pet_level: 60,
              pet_faith: 220,
            },
          ],
          bag: [
            { slot: 0, item: '土地卷轴', quantity: 2 },
            { slot: 1, item: '灵泉露', quantity: 1 },
            { slot: 2, item: '兽魂石', quantity: 1 },
            { slot: 3, item: '益元丹', quantity: 50 },
          ],
          skills: [{ skill: '道家/剑术/001', level: 9 }],
          quick_skills: [{ slot: 0, skill: '道家/剑术/001' }],
        },
        {
          id: 'daily-tower-player',
          name: '通天试炼乙',
          archetype: 'fresh-character',
          profession: 'taoist',
          gender: 'female',
          level: 80,
          ascension: 3,
          attributes: {
            strength: 500000,
            celerity: 200,
            body: 100000,
            soul: 500000,
            fight_points: 200,
          },
          currencies: { gold: 50000 },
          location: { map: '杭州城', x: 10139, y: 10250 }, // beside 活动大使 & 通天塔!
          equipment: [
            { slot: 'weapon', item: '青霜剑' },
            { slot: 'mount', item: '苍松' },
            {
              slot: 'pet',
              item: '雪刃虎',
              bound: true,
              pet_level: 80,
              pet_faith: 220,
            },
          ],
          bag: [
            { slot: 0, item: '灵泉露', quantity: 1 },
            { slot: 1, item: '兽魂石', quantity: 1 },
          ],
          skills: [{ skill: '道家/剑术/001', level: 9 }],
          quick_skills: [{ slot: 0, skill: '道家/剑术/001' }],
        },
        {
          id: 'daily-beast-player',
          name: '灵兽试炼丙',
          archetype: 'fresh-character',
          profession: 'taoist',
          gender: 'female',
          level: 80,
          ascension: 3,
          attributes: {
            strength: 500000,
            celerity: 200,
            body: 100000,
            soul: 500000,
            fight_points: 200,
          },
          currencies: { gold: 50000 },
          location: { map: '杭州城', x: 10139, y: 10250 },
          equipment: [
            { slot: 'weapon', item: '青霜剑' },
            { slot: 'mount', item: '苍松' },
            {
              slot: 'pet',
              item: '雪刃虎',
              bound: true,
              pet_level: 80,
              pet_faith: 220,
            },
          ],
          skills: [{ skill: '道家/剑术/001', level: 9 }],
          quick_skills: [{ slot: 0, skill: '道家/剑术/001' }],
        },
      ],
    },
  ],
  guilds: [],
};

describe('14 · Full 6-Tab Activity Hub, Daily Commissions, 钟步庭 Daily Loop, Spirit Exchange, Beast Valley & Tower', () => {
  const harness = new MobileDeviceHarness();

  beforeAll(async () => {
    await harness.start({
      worldJson: SUITE_14_WORLD,
      recordSlug: 'e2e_14_daily_commissions_loops_dungeons',
    });
  });

  afterAll(async () => {
    await harness.stop();
  });

  it('TC-14.1..14.7: exercises all 6 Activity Hub tabs, accepts & advances 每日任务, completes 钟步庭 清除赤血蝶 loop, exchanges 灵泉露/兽魂石, and enters 灵兽谷 & 通天塔', async () => {
    await harness.launchApp({ clearData: true });
    await harness.fillInput('login.account', 'daily-full-account');
    await harness.fillInput('login.password', 'pass1234');
    await harness.tapHud('login.submit');
    await harness.waitForHud('select.panel', 12_000);

    const selectAndEnter = async (charName: string) => {
      const chars = (await harness.snap()).session.characters as Array<{ name: string }>;
      const idx = chars.findIndex((c) => c.name === charName);
      expect(idx).toBeGreaterThanOrEqual(0);
      await harness.tapHud(`select.slot.${idx}`);
      await sleep(100);
      await harness.tapHud('select.enter');
      await harness.waitUntil(
        async () => {
          const [s, r] = await Promise.all([harness.snap(), harness.renderReport()]);
          return s?.hero?.name === charName && r?.inGame && (r?.entities?.length ?? 0) > 0
            ? true
            : null;
        },
        25_000,
        `entered game as ${charName}`,
      );
    };

    await selectAndEnter('仙途日常甲');
    expect(await harness.eguiNodeCount()).toBe(0);

    // ── TC-14.4: 钟步庭 Daily Loop Task (清除赤血蝶 0/30 -> 30/30 -> turn-in -> cycleDone = 1) ──
    const zhong = ((await harness.renderReport()).entities ?? []).find(
      (e: any) => e.kind === 'npc' && e.name === '钟步庭',
    );
    expect(zhong).toBeTruthy();
    await harness.act('interact', zhong.id);
    await harness.waitUntil(
      async () => ((await harness.snap())?.convo?.speaker === '钟步庭' ? true : null),
      8_000,
      'opened 钟步庭 dialogue',
    );

    const convoSig = (c: any) =>
      c ? `${c.speaker}|${c.page}|${c.text}|${(c.choices ?? []).map((x: any) => x.label).join(',')}` : '';

    const chooseDialogMatching = async (substr: string, desc: string) => {
      for (let step = 0; step < 8; step += 1) {
        const convo = (await harness.snap())?.convo;
        if (!convo) throw new Error(`Dialogue closed before ${desc}`);
        const prev = convoSig(convo);
        const choices = (convo.choices ?? []) as Array<{ idx: number; label: string }>;
        if (choices.length === 0) {
          await harness.tapHud('dialogue.continue');
          await harness.waitUntil(
            async () => (convoSig((await harness.snap())?.convo) !== prev ? true : null),
            6_000,
            `${desc}: advance line`,
          );
          continue;
        }
        const opt = choices.find((c) => c.label.includes(substr));
        expect(opt, `${desc}: missing ${substr} in ${JSON.stringify(choices)}`).toBeTruthy();
        await harness.tapHud(`dialogue.choice.${opt!.idx}`);
        await harness.waitUntil(
          async () => (convoSig((await harness.snap())?.convo) !== prev ? true : null),
          6_000,
          `${desc}: transition after choice`,
        );
        return;
      }
      throw new Error(`Exceeded dialogue steps waiting for ${desc}`);
    };

    await chooseDialogMatching('开始下一步', '钟步庭 -> 开始下一步');
    await chooseDialogMatching('需要', '钟步庭 -> 需要.');
    await chooseDialogMatching('清除赤血蝶', '钟步庭 -> 清除赤血蝶');
    await chooseDialogMatching('愿意', '钟步庭 -> 愿意.');
    for (let step = 0; step < 6 && (await harness.snap()).convo; step += 1) {
      await harness.act('dialogue_continue');
      await sleep(150);
    }
    if ((await harness.snap()).convo) await harness.act('dialogue_close');

    await harness.waitUntil(
      async () =>
        ((await harness.snap())?.tasks?.quests ?? []).some((q: any) =>
          String(q.title).includes('清除赤血蝶'),
        )
          ? true
          : null,
      8_000,
      'accepted 钟步庭 daily loop 清除赤血蝶',
    );

    // Configure Assistant so 仙途日常甲 fights on foot without sitting/gathering
    if ((await harness.snap()).hero.mount) {
      await harness.tapHud('hud.mount');
      await sleep(250);
    }
    await harness.tapHud('menu.more');
    await harness.tapHud('more.assistant');
    await harness.waitForHud('sheet.assistant', 5_000);
    await harness.waitUntil(
      async () => ((await harness.snap())?.assistant?.synchronized === true ? true : null),
      8_000,
      'assistant synchronized for 仙途日常甲',
    );
    for (const [optKey, field] of [
      ['sit', 'autoSit'],
      ['gather', 'autoGather'],
      ['dig', 'autoDig'],
      ['peel', 'autoPeel'],
      ['escape', 'autoEscape'],
    ] as const) {
      if ((await harness.snap())?.assistant?.[field]) {
        await harness.tapHud(`assistant.opt.${optKey}`);
        await sleep(60);
      }
    }
    if ((await harness.snap())?.assistant?.autoMount) {
      await harness.tapHud('assistant.prot_mount');
      await sleep(80);
    }
    await harness.waitUntil(
      async () => {
        const a = (await harness.snap())?.assistant;
        return a?.dirty === false && !a?.saving ? true : null;
      },
      6_000,
      'saved assistant config for 仙途日常甲',
    );
    await harness.tapHud('sheet.assistant.close');
    await harness.waitUntil(
      () => harness.eval<boolean>(`!document.querySelector('[data-hud-id="sheet.assistant"]')`),
      4_000,
      'closed sheet.assistant before starting daily loop autoplay',
    );

    // Slay 30 赤血蝶 in 杭州城 using Assistant auto-combat!
    const loopPos = (await harness.snap()).hero;
    await harness.debugSimPost(
      `/debug/simulation/combat/showcase?map=${encodeURIComponent('杭州城')}&name=${encodeURIComponent('赤血蝶')}&x=${loopPos.x + 392 + 64}&y=${loopPos.y}&count=32&reset=true`,
    );
    await harness.tapHud('hud.autoplay');
    await harness.waitUntil(
      async () => ((await harness.snap())?.assistant?.running === true ? true : null),
      5_000,
      'assistant running for 30/30 赤血蝶 loop',
    );
    let lastRelocatedIdx = -1;
    let lastRelocMs = 0;
    let relocCursor = 0;
    await harness.waitUntil(
      async () => {
        const s = await harness.snap();
        const q = (s?.tasks?.quests ?? []).find((t: any) =>
          String(t.title).includes('清除赤血蝶'),
        );
        const prog = q?.objectives?.[0]?.progress ?? 0;
        if (prog >= 30) return true;
        const now = Date.now();
        if ((prog > lastRelocatedIdx || now - lastRelocMs >= 2_200) && prog < 32 && s?.hero) {
          const stalled = prog === lastRelocatedIdx;
          lastRelocatedIdx = prog;
          lastRelocMs = now;
          const startIdx = stalled ? relocCursor : prog;
          for (let step = 0; step < 5; step += 1) {
            const k = (startIdx + step) % 32;
            await harness
              .debugSimPost(
                `/debug/simulation/combat/relocate?map=${encodeURIComponent('杭州城')}&name=${encodeURIComponent('赤血蝶')}&index=${k}&x=${s.hero.x + 64}&y=${s.hero.y}`,
              )
              .catch(() => {});
          }
          relocCursor = (startIdx + 5) % 32;
        }
        return null;
      },
      75_000,
      'completed 30/30 赤血蝶 kills for daily loop',
    );
    if ((await harness.snap()).assistant.running) {
      await harness.tapHud('hud.autoplay');
      await sleep(200);
    }

    // Walk back to 钟步庭 (16605, 6309) and turn in 清除赤血蝶!
    const goldBeforeTurnIn = (await harness.snap()).hero.gold as number;
    await harness.act('walk_to', '', 16605, 6309);
    await harness.waitUntil(
      async () => {
        const h = (await harness.snap())?.hero;
        return h && Math.hypot(h.x - 16605, h.y - 6309) <= 180 ? true : null;
      },
      15_000,
      'walked back to 钟步庭',
    );
    const zhong2 = ((await harness.renderReport()).entities ?? []).find(
      (e: any) => e.kind === 'npc' && e.name === '钟步庭',
    );
    await harness.act('interact', zhong2.id);
    await harness.waitUntil(
      async () => ((await harness.snap())?.convo?.speaker === '钟步庭' ? true : null),
      8_000,
      're-opened 钟步庭 for turn-in',
    );
    await chooseDialogMatching('开始下一步', '钟步庭 turn-in -> 开始下一步');
    await chooseDialogMatching('提交', '钟步庭 turn-in -> 提交.');
    for (let step = 0; step < 6 && (await harness.snap()).convo; step += 1) {
      await harness.act('dialogue_continue');
      await sleep(150);
    }
    if ((await harness.snap()).convo) await harness.act('dialogue_close');
    await harness.waitUntil(
      async () => (((await harness.snap())?.hero?.gold ?? 0) >= goldBeforeTurnIn + 40 ? true : null),
      8_000,
      'turned in 清除赤血蝶 (+40 gold & +5 daily activity)',
    );

    // ── TC-14.1 & TC-14.2: Open 仙途活动 (sheet.activity) & verify all 6 tabs + Offline toggle ──
    await harness.tapHud('menu.more');
    await harness.tapHud('more.activity');
    await harness.waitForHud('sheet.activity', 5_000);
    await harness.waitUntil(
      async () => (((await harness.snap())?.activity?.cycleDone ?? 0) >= 1 ? true : null),
      6_000,
      'Activity Hub reflects cycleDone >= 1 (+5 activity)',
    );

    // Toggle Offline AFK switch on Daily tab (TC-14.2)
    const offlineBefore = Boolean((await harness.snap()).activity.offlineEnabled);
    await harness.tapHud('activity.toggle_offline');
    await harness.waitUntil(
      async () => (Boolean((await harness.snap())?.activity?.offlineEnabled) !== offlineBefore ? true : null),
      5_000,
      'toggled offlineEnabled in Activity Hub',
    );

    // Welfare tab: Sign-in + 30-day calendar + milestones
    await harness.tapHud('sheet.activity.tab.welfare');
    await sleep(150);
    if (!(await harness.snap()).activity.welfare?.signedToday) {
      await harness.tapHud('activity.welfare.signin');
      await harness.waitUntil(
        async () => ((await harness.snap())?.activity?.welfare?.signedToday === true ? true : null),
        6_000,
        'signed in on Welfare tab',
      );
    }

    // Weekly tab: Weekly chests & Season battle-pass
    await harness.tapHud('sheet.activity.tab.weekly');
    await sleep(150);
    expect((await harness.snap()).activity.weekly?.seasonLevelMax).toBeGreaterThanOrEqual(50);

    // Calendar tab: Timed event schedule
    await harness.tapHud('sheet.activity.tab.calendar');
    await sleep(150);
    expect(((await harness.snap()).activity.calendar ?? []).length).toBeGreaterThan(0);

    // Guide tab: Select different guide entries and verify section body
    await harness.tapHud('sheet.activity.tab.guide');
    await sleep(150);
    await harness.tapHud('activity.guide.1'); // 日常活动
    await harness.waitUntil(
      async () => ((await harness.snap())?.activity?.guideEntry === 1 ? true : null),
      4_000,
      'selected guide entry 1 (日常活动)',
    );
    expect(((await harness.snap()).activity.guides?.[1]?.sections ?? []).length).toBeGreaterThan(0);

    // ── TC-14.3: Daily Commissions accept -> Task log sync -> Travel & Kill 1 target -> Abandon ──
    await harness.tapHud('sheet.activity.tab.daily');
    await sleep(150);
    await harness.tapHud('activity.more_offers'); // opens remote 活动大使 今日日常 menu and closes sheet!
    await harness.waitUntil(
      async () =>
        ((await harness.snap())?.convo?.choices ?? []).some((c: any) =>
          String(c.label).startsWith('接取：每日任务：'),
        )
          ? true
          : null,
      8_000,
      'opened 活动大使 今日日常 commission choices',
    );

    const commChoices = (await harness.snap()).convo.choices as Array<{ idx: number; label: string }>;
    const options = (await harness.snap()).activity.daily.tasks.options as Array<{ title: string; place: string }>;
    const mapOf = (target: string) =>
      options.find((option) => option.title.startsWith(`击败${target} `))?.place ?? '';
    const killChoice = commChoices.find((c) => {
      if (!c.label.startsWith('接取：每日任务：击败')) return false;
      const target = c.label.replace('接取：每日任务：击败', '');
      return SCROLL_MAPS.includes(mapOf(target));
    });
    expect(killChoice).toBeTruthy();
    const commTarget = killChoice!.label.replace('接取：每日任务：击败', '');
    const commTitle = `每日任务：击败${commTarget}`;
    const commMap = mapOf(commTarget);

    await harness.tapHud(`dialogue.choice.${killChoice!.idx}`);
    await harness.waitUntil(
      async () =>
        ((await harness.snap())?.tasks?.quests ?? []).some((q: any) => q.title === commTitle)
          ? true
          : null,
      6_000,
      `accepted ${commTitle}`,
    );
    await harness.act('dialogue_continue');
    await sleep(200);

    // Also accept a second commission so we can test AbandonActivity!
    const commChoices2 = ((await harness.snap()).convo?.choices ?? []) as Array<{
      idx: number;
      label: string;
    }>;
    const secondChoice = commChoices2.find(
      (c) => c.label.startsWith('接取：每日任务：') && c.label !== killChoice!.label,
    );
    if (secondChoice) {
      await harness.tapHud(`dialogue.choice.${secondChoice.idx}`);
      await sleep(250);
      await harness.act('dialogue_continue');
      await sleep(200);
    }
    await harness.waitUntil(
      async () => {
        if (!(await harness.snap())?.convo) return true;
        await harness.act('dialogue_close');
        return null;
      },
      6_000,
      '活动大使 dialogue closed',
    );

    // Open TasksSheet and verify accepted 每日任务 appears in normal task list too!
    await harness.tapHud('menu.task');
    await harness.waitForHud('sheet.tasks', 5_000);
    expect(
      ((await harness.snap()).tasks.quests ?? []).some((q: any) => q.title === commTitle),
    ).toBe(true);
    await harness.tapHud('sheet.tasks.close');

    // Open ActivitySheet and test abandoning the extra quest if accepted
    if (secondChoice) {
      await harness.tapHud('menu.more');
    await harness.tapHud('more.activity');
      await harness.waitForHud('sheet.activity', 5_000);
      const qList = (await harness.snap()).activity.quests as Array<{ id: string; title: string }>;
      const abandonIdx = qList.findIndex(
        (q) => q.title.startsWith('每日任务：') && q.title !== commTitle,
      );
      if (abandonIdx >= 0) {
        const countBefore = qList.length;
        await harness.tapHud(`activity.quest.abandon.${abandonIdx}`);
        await harness.waitUntil(
          async () =>
            (((await harness.snap())?.activity?.quests ?? []).length < countBefore ? true : null),
          6_000,
          'abandoned extra activity quest from ActivitySheet',
        );
      }
      await harness.tapHud('sheet.activity.close');
    }

    // Use 土地卷轴 to travel to commMap and kill 1 commTarget -> progress 1/30!
    if ((await harness.snap()).hero.mount) {
      await harness.tapHud('hud.mount');
      await sleep(300);
    }
    await harness.tapHud('menu.inventory');
    await harness.waitForHud('sheet.bag', 5_000);
    await harness.tapHud('bag.slot.0'); // 土地卷轴
    await sleep(120);
    await harness.tapHud('bag.use_btn');

    await harness.waitUntil(
      async () => ((await harness.snap())?.convo?.choices?.length ? true : null),
      6_000,
      'opened 土地卷轴 region menu',
    );
    const eastChina = ((await harness.snap()).convo.choices as Array<{ idx: number; label: string }>).find(
      (c) => c.label.includes('华东'),
    );
    await harness.tapHud(`dialogue.choice.${eastChina!.idx}`);
    await harness.waitUntil(
      async () =>
        ((await harness.snap())?.convo?.choices ?? []).some((c: any) =>
          String(c.label).includes(commMap),
        )
          ? true
          : null,
      6_000,
      `土地卷轴 map menu includes ${commMap}`,
    );
    const destChoice = (
      (await harness.snap()).convo.choices as Array<{ idx: number; label: string }>
    ).find((c) => c.label.includes(commMap));
    await harness.tapHud(`dialogue.choice.${destChoice!.idx}`);
    await harness.waitUntil(
      async () => ((await harness.snap())?.hero?.map === commMap && !(await harness.snap())?.convo ? true : null),
      20_000,
      `teleported to ${commMap} via 土地卷轴`,
    );
    if (await harness.eval<boolean>(`Boolean(document.querySelector('[data-hud-id="sheet.bag.close"]'))`)) {
      await harness.tapHud('sheet.bag.close');
      await harness.waitUntil(
        async () =>
          (await harness.eval<boolean>(`!document.querySelector('[data-hud-id="sheet.bag"]')`))
            ? true
            : null,
        4_000,
        'closed sheet.bag after 土地卷轴 teleport',
      );
    }

    await harness.eval(`window.xlqy_cmd("previewreward npc-template/npc-list/${commTarget}"); true`);
    await harness.tapHud('hud.autoplay');
    await harness.waitUntil(
      async () => {
        const q = ((await harness.snap())?.tasks?.quests ?? []).find(
          (t: any) => t.title === commTitle,
        );
        return (q?.objectives?.[0]?.progress ?? 0) >= 1 ? true : null;
      },
      15_000,
      `advanced ${commTitle} kill progress to >= 1/30`,
    );
    if ((await harness.snap())?.assistant?.running) {
      await harness.tapHud('hud.autoplay');
      await sleep(150);
    }

    // ── TC-14.5, TC-14.6, TC-14.7: Switch to 通天试炼乙 -> 灵兽使者兑换 + 灵兽谷 + 通天塔 ──
    await harness.tapHud('menu.more');
    await harness.tapHud('more.settings');
    await harness.waitForHud('sheet.settings', 5_000);
    await harness.tapHud('settings.logout');
    await harness.waitForHud('login.panel', 10_000);

    await harness.fillInput('login.account', 'daily-full-account');
    await harness.fillInput('login.password', 'pass1234');
    await harness.tapHud('login.submit');
    await harness.waitForHud('select.panel', 12_000);
    await selectAndEnter('通天试炼乙');
    if ((await harness.snap())?.hero?.mount) {
      await harness.tapHud('hud.mount');
      await sleep(250);
    }

    // TC-14.5: 秘境试炼 -> 灵兽使者兑换 (灵泉露 -> 灵泉+7天 & 兽魂石 -> 资质提升到1级)
    await harness.tapHud('menu.more');
    await harness.tapHud('more.activity');
    await harness.waitForHud('sheet.activity', 5_000);
    await harness.tapHud('sheet.activity.tab.dungeon');
    await sleep(150);
    await harness.tapHud('activity.spirit_exchange');
    await harness.waitUntil(
      async () => ((await harness.snap())?.convo?.choices?.length >= 5 ? true : null),
      8_000,
      'opened 灵兽使者兑换 menu',
    );
    // Choice 0 = spring:dew (灵泉露)
    await harness.tapHud('dialogue.choice.0');
    await harness.waitUntil(
      async () =>
        String((await harness.snap())?.convo?.text ?? '').includes('灵泉+7天') ? true : null,
      6_000,
      'exchanged 灵泉露 -> 灵泉+7天',
    );
    await harness.act('dialogue_continue');
    await harness.waitUntil(
      async () => (((await harness.snap())?.convo?.choices?.length ?? 0) >= 5 ? true : null),
      6_000,
      'returned to 灵兽使者兑换 menu',
    );
    // Choice 3 = aptitude (兽魂石)
    await harness.tapHud('dialogue.choice.3');
    await harness.waitUntil(
      async () =>
        String((await harness.snap())?.convo?.text ?? '').includes('资质提升到1级') ? true : null,
      6_000,
      'exchanged 兽魂石 -> 资质提升到1级',
    );
    await harness.act('dialogue_continue');
    await sleep(200);
    if ((await harness.snap()).convo) {
      await harness.act('dialogue_close');
      await harness.waitUntil(
        async () => (!(await harness.snap())?.convo ? true : null),
        5_000,
        'closed 灵兽使者兑换 dialogue',
      );
    }

    // TC-14.7: 秘境试炼 -> 通天塔 入塔 / 扫荡 -> 进入小比武场!
    await harness.tapHud('menu.more');
    await harness.tapHud('more.activity');
    await harness.waitForHud('sheet.activity', 5_000);
    await harness.tapHud('sheet.activity.tab.dungeon');
    await sleep(150);
    // Toggle the 灵兽谷 floor choices (today's floor <-> 3 lower)
    await harness.tapHud('activity.trial.0.diff.1');
    await harness.waitUntil(
      async () => ((await harness.snap())?.activity?.dungeon?.trialDifficulty?.[0] === 1 ? true : null),
      4_000,
      'switched 灵兽谷 to the second floor choice',
    );
    await harness.tapHud('activity.trial.0.diff.0');
    await sleep(100);

    await harness.tapHud('activity.tower_enter');
    await harness.waitUntil(
      async () => ((await harness.snap())?.convo?.choices?.length ? true : null),
      8_000,
      'opened 通天塔 menu',
    );
    const enterTowerOpt = (
      (await harness.snap()).convo.choices as Array<{ idx: number; label: string }>
    ).find((c) => c.label.includes('进入'));
    expect(enterTowerOpt).toBeTruthy();
    await harness.tapHud(`dialogue.choice.${enterTowerOpt!.idx}`);
    await harness.waitUntil(
      async () => ((await harness.snap())?.hero?.map !== '杭州城' ? true : null),
      20_000,
      'entered 通天塔 floor instance (小比武场)',
    );

    // Return to 杭州城 via return_location / leave NPC or re-enter Beast Valley!
    // Notice ActivityHub remote ambassador works anywhere or in Hangzhou — let's check TC-14.6 (进入挑战 灵兽谷) from Hangzhou!
    await harness.tapHud('menu.more');
    await harness.tapHud('more.settings');
    await harness.waitForHud('sheet.settings', 5_000);
    await harness.tapHud('settings.logout');
    await harness.waitForHud('login.panel', 10_000);

    // TC-14.6: Login as 灵兽试炼丙 in 杭州城 -> 秘境试炼 -> 进入挑战（第N层） enters 灵兽谷!
    await harness.fillInput('login.account', 'daily-full-account');
    await harness.fillInput('login.password', 'pass1234');
    await harness.tapHud('login.submit');
    await harness.waitForHud('select.panel', 12_000);
    await selectAndEnter('灵兽试炼丙');
    if ((await harness.snap())?.hero?.mount) {
      await harness.tapHud('hud.mount');
      await sleep(250);
    }

    await harness.tapHud('menu.more');
    await harness.tapHud('more.activity');
    await harness.waitForHud('sheet.activity', 5_000);
    await harness.tapHud('sheet.activity.tab.dungeon');
    await sleep(150);
    await harness.tapHud('activity.trial.0.enter');
    await harness.waitUntil(
      async () => ((await harness.snap())?.hero?.map !== '杭州城' ? true : null),
      20_000,
      'entered 灵兽谷 trial instance via activity.trial.0.enter',
    );

    expect(await harness.eguiNodeCount()).toBe(0);
    harness.assertNoJsExceptions();
  }, 360_000);
});
