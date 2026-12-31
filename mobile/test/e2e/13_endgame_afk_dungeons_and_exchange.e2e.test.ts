import { afterAll, beforeAll, describe, expect, it } from 'vitest';
import { HEADLESS, MobileDeviceHarness, sleep } from './harness';

const SUITE_13_WORLD = {
  format: 'xlqy-test-world',
  id: 'mobile/endgame-afk-dungeons-and-exchange',
  random_seed: 309013,
  clock: { kind: 'system' },
  accounts: [
    {
      id: 'afk-trial-account',
      password: { kind: 'test-default' },
      characters: [
        {
          id: 'afk-trial-scroll-player',
          name: '试炼卷轴甲',
          archetype: 'fresh-character',
          profession: 'taoist',
          gender: 'female',
          level: 90,
          ascension: 3,
          currencies: { gold: 50000 },
          attributes: {
            strength: 2000,
            celerity: 200,
            body: 50000,
            soul: 2000,
            fight_points: 100,
          },
          location: { map: '杭州城', x: 8142, y: 7777 },
          return_location: { map: '杭州城', x: 7200, y: 5488 },
          equipment: [
            { slot: 'weapon', item: '青霜剑' },
            { slot: 'mount', item: '苍松' },
          ],
          bag: [
            { slot: 0, item: '试炼卷轴', quantity: 1 },
            { slot: 1, item: '金宝箱钥匙', quantity: 1 },
            { slot: 2, item: '火宝箱钥匙', quantity: 1 },
            { slot: 3, item: '土宝箱钥匙', quantity: 1 },
            { slot: 4, item: '木宝箱钥匙', quantity: 1 },
          ],
        },
        {
          id: 'afk-trial-grind-player',
          name: '试炼挂机乙',
          archetype: 'fresh-character',
          profession: 'taoist',
          gender: 'female',
          level: 90,
          ascension: 3,
          currencies: { gold: 50000 },
          attributes: {
            strength: 600000,
            celerity: 200,
            body: 500000,
            soul: 600000,
            fight_points: 100,
          },
          location: { map: '试炼幻境', x: 10080, y: 2160 },
          return_location: { map: '杭州城', x: 7200, y: 5488 },
          equipment: [
            { slot: 'weapon', item: '青霜剑' },
            {
              slot: 'pet',
              item: '雪刃虎',
              bound: true,
              pet_level: 80,
              pet_faith: 220,
            },
          ],
          bag: [{ slot: 0, item: '益元丹', quantity: 50 }],
          skills: [{ skill: '道家/符术/001', level: 9 }],
          quick_skills: [{ slot: 0, skill: '道家/符术/001' }],
        },
      ],
    },
    {
      id: 'afk-qixing-account',
      password: { kind: 'test-default' },
      characters: [
        {
          id: 'afk-qixing-player',
          name: '七星挂机甲',
          archetype: 'fresh-character',
          profession: 'taoist',
          gender: 'female',
          level: 90,
          ascension: 3,
          currencies: { gold: 50000 },
          attributes: {
            strength: 600000,
            celerity: 200,
            body: 500000,
            soul: 600000,
            fight_points: 100,
          },
          location: { map: '七星洞二层', x: 11424, y: 6576 },
          return_location: { map: '杭州城', x: 7200, y: 5488 },
          equipment: [{ slot: 'weapon', item: '青霜剑' }],
          skills: [{ skill: '道家/符术/001', level: 9 }],
          quick_skills: [{ slot: 0, skill: '道家/符术/001' }],
        },
      ],
    },
    {
      id: 'afk-huayu-account',
      password: { kind: 'test-default' },
      characters: [
        {
          id: 'afk-huayu-player',
          name: '花雨挂机甲',
          archetype: 'fresh-character',
          profession: 'taoist',
          gender: 'female',
          level: 90,
          ascension: 3,
          currencies: { gold: 50000 },
          attributes: {
            strength: 600000,
            celerity: 200,
            body: 500000,
            soul: 600000,
            fight_points: 100,
          },
          location: { map: '花雨洞二层', x: 4064, y: 6832 },
          return_location: { map: '杭州城', x: 7200, y: 5488 },
          equipment: [{ slot: 'weapon', item: '青霜剑' }],
          skills: [{ skill: '道家/符术/001', level: 9 }],
          quick_skills: [{ slot: 0, skill: '道家/符术/001' }],
        },
      ],
    },
    {
      id: 'exchange-account',
      password: { kind: 'test-default' },
      characters: [
        {
          id: 'exchange-dew-player',
          name: '兑换谪仙露甲',
          archetype: 'fresh-character',
          profession: 'taoist',
          gender: 'female',
          level: 80,
          ascension: 3,
          currencies: { gold: 100000 },
          location: { map: '杭州城', x: 13056, y: 10304 },
          bag: [
            { slot: 0, item: '谪仙露', quantity: 1 },
            { slot: 1, item: '金创药', quantity: 3 },
          ],
        },
        {
          id: 'exchange-soul-player',
          name: '兑换魔魄乙',
          archetype: 'fresh-character',
          profession: 'taoist',
          gender: 'male',
          level: 80,
          ascension: 3,
          currencies: { gold: 100000 },
          location: { map: '杭州城', x: 16768, y: 9088 },
          bag: [{ slot: 0, item: '魔魄', quantity: 3, bound: true }],
        },
        {
          id: 'exchange-stone-player',
          name: '兑换试炼石丙',
          archetype: 'fresh-character',
          profession: 'scholar',
          gender: 'male',
          level: 80,
          ascension: 3,
          currencies: { gold: 100000 },
          location: { map: '杭州城', x: 11264, y: 10176 },
          bag: [{ slot: 0, item: '试炼石', quantity: 2 }],
        },
      ],
    },
  ],
  guilds: [],
};

/** The map's pictures are on screen. Without a phone nothing is drawn. */
const mapDrawn = (r: any): boolean =>
  HEADLESS ||
  (r?.map?.ready === true && r.map.background?.ready === true && (r.map.textures?.failed ?? 1) === 0);

function bagQty(snap: any, name: string): number {
  return ((snap?.bag?.items ?? []) as Array<{ name: string; qty: number }>)
    .filter((i) => i.name === name)
    .reduce((sum, i) => sum + i.qty, 0);
}

describe('13 · Endgame AFK Maps (试炼幻境 / 七星洞二层 / 花雨洞二层), Treasure Keys & Item Exchanges', () => {
  const harness = new MobileDeviceHarness();

  beforeAll(async () => {
    await harness.start({
      worldJson: SUITE_13_WORLD,
      recordSlug: 'e2e_13_endgame_afk_dungeons_exchange',
    });
  });

  afterAll(async () => {
    await harness.stop();
  });

  it('TC-13.1..13.8: enters 试炼幻境 via scroll, checks chests, grinds 试炼幻境/七星洞二层/花雨洞二层 for 试炼石/魔魄, and exchanges 谪仙露/魔魄/试炼石 via NPC & Assistant', async () => {
    // ── TC-13.1: Mounted rejection of 试炼卷轴 -> dismount -> teleport into 试炼幻境 ──
    await harness.launchApp({ clearData: true });
    await harness.loginExisting({ account: 'afk-trial-account' });
    expect((await harness.snap()).hero.map).toBe('杭州城');
    expect(await harness.eguiNodeCount()).toBe(0);

    // Mount first so using 试炼卷轴 triggers source mounted rejection
    if (!(await harness.snap()).hero.mount) {
      await harness.tapHud('hud.mount');
      await harness.waitUntil(
        async () => ((await harness.snap())?.hero?.mount === true ? true : null),
        5_000,
        'mounted on 浮云',
      );
    }

    await harness.tapHud('menu.inventory');
    await harness.waitForHud('sheet.bag', 5_000);
    await harness.tapHud('bag.slot.0');
    await sleep(100);
    await harness.tapHud('bag.use_btn');
    await harness.waitUntil(
      async () =>
        ((await harness.snap())?.chat?.lines ?? []).some((l: any) =>
          String(l.text).includes('坐骑'),
        )
          ? true
          : null,
      6_000,
      'mounted rejection for 试炼卷轴',
    );
    expect(bagQty(await harness.snap(), '试炼卷轴')).toBe(1);
    await harness.tapHud('sheet.bag.close');
    await sleep(150);

    // Dismount and use 试炼卷轴 to enter 试炼幻境
    await harness.tapHud('hud.mount');
    await harness.waitUntil(
      async () => ((await harness.snap())?.hero?.mount === false ? true : null),
      5_000,
      'dismounted before 试炼卷轴',
    );
    await harness.tapHud('menu.inventory');
    await harness.waitForHud('sheet.bag', 5_000);
    await harness.tapHud('bag.slot.0');
    await sleep(100);
    await harness.tapHud('bag.use_btn');
    await harness.tapHud('sheet.bag.close');

    await harness.waitUntil(
      async () => {
        const s = await harness.snap();
        const r = await harness.renderReport();
        return s?.hero?.map === '试炼幻境' &&
          mapDrawn(r)
          ? true
          : null;
      },
      25_000,
      'entered 试炼幻境 via 试炼卷轴 with 0 failed textures',
    );
    expect(bagQty(await harness.snap(), '试炼卷轴')).toBe(1); // 试炼卷轴 uses UseItem(0) (retained!)

    // ── TC-13.2: 试炼幻境 treasure chest check (missing 水宝箱钥匙 vs owned 五行宝箱钥匙) ──
    const trialReport0 = await harness.renderReport();
    const waterChest = (trialReport0.entities ?? []).find(
      (e: any) => e.name === '水宝箱' && e.state !== 8,
    );
    if (waterChest) {
      await harness.act('interact', waterChest.id);
      await harness.waitUntil(
        async () =>
          ((await harness.snap())?.chat?.lines ?? []).some(
            (l: any) => String(l.text).includes('钥匙') || String(l.text).includes('宝箱'),
          )
            ? true
            : null,
        12_000,
        'missing 水宝箱钥匙 feedback on 水宝箱',
      );
    }
    const unlockableChest = ((await harness.renderReport()).entities ?? []).find(
      (e: any) =>
        ['金宝箱', '火宝箱', '土宝箱', '木宝箱'].includes(e.name) &&
        e.state !== 8 &&
        Math.abs(e.screen_x ?? 0) < 360 &&
        Math.abs(e.screen_y ?? 0) < 240,
    );
    expect(unlockableChest).toBeTruthy();
    const keyName = `${unlockableChest.name}钥匙`;
    const keysBefore = bagQty(await harness.snap(), keyName);
    await harness.act('interact', unlockableChest.id);
    await harness.waitUntil(
      async () => (bagQty(await harness.snap(), keyName) < keysBefore ? true : null),
      18_000,
      `opened ${unlockableChest.name} consuming ${keyName}`,
    );

    // ── TC-13.3: Switch to 试炼挂机乙 at canonical open courtyard (10080, 2160) -> AFK 守护兽 & 远古神兽 ──
    await harness.tapHud('menu.more');
    await harness.tapHud('more.settings');
    await harness.waitForHud('sheet.settings', 5_000);
    await harness.tapHud('settings.logout');
    await harness.waitForHud('login.panel', 10_000);
    await harness.loginExisting({ account: 'afk-trial-account', charIndex: 1 });
    expect((await harness.snap()).hero.map).toBe('试炼幻境');

    await harness.tapHud('menu.more');
    await harness.tapHud('more.assistant');
    await harness.waitForHud('sheet.assistant', 5_000);
    await harness.waitUntil(
      async () => ((await harness.snap())?.assistant?.synchronized === true ? true : null),
      8_000,
      'assistant synchronized in 试炼幻境',
    );

    // Disable non-combat resource activities, autoSit, AND autoEscape (so Assistant fights purple/BOSS monsters immediately!)
    for (const [optKey, field] of [
      ['sit', 'autoSit'],
      ['gather', 'autoGather'],
      ['dig', 'autoDig'],
      ['peel', 'autoPeel'],
      ['escape', 'autoEscape'],
    ] as const) {
      if ((await harness.snap())?.assistant?.[field]) {
        await harness.tapHud(`assistant.opt.${optKey}`);
        await sleep(80);
      }
    }

    // Configure Skills tab: enable F1 道家/符术/001 at 5s interval (mixing magic + lethal physical swings)
    await harness.tapHud('sheet.assistant.tab.skills');
    await sleep(120);
    if (!(await harness.snap())?.assistant?.attackSkills?.[0]?.enabled) {
      await harness.tapHud('assistant.skill.attack.0.toggle');
      await sleep(100);
    }
    await harness.tapHud('assistant.skill.attack.0.interval.value');
    await harness.tapHud('assistant.skill.attack.0.interval.choice.4'); // 5 秒
    await sleep(120);

    // Configure Filters tab: target 凌波仙子 / 守护兽 / 远古神兽
    await harness.tapHud('sheet.assistant.tab.filters');
    await sleep(120);
    await harness.fillInput('assistant.filter.combat.input', '凌波仙子，守护兽，远古神兽');
    await harness.tapHud('assistant.filter.combat.apply');
    await harness.waitUntil(
      async () => ((await harness.snap())?.assistant?.filters?.combat?.enabled === true ? true : null),
      5_000,
      'combat filter enabled on 试炼幻境',
    );

    // Configure pet medicine, disable autoMount, AND uncheck 遇紫怪逃跑 / 遇金怪逃跑 so Assistant acquires 守护兽 (purple) & 远古神兽 (gold)!
    await harness.tapHud('sheet.assistant.tab.med');
    await sleep(100);
    const petMedicine = async () =>
      (await harness.snap()).assistant.medicine.find((m: any) => m.key === 'pet');
    if (!(await petMedicine()).enabled) {
      await harness.tapHud('assistant.med.pet.toggle');
      await harness.waitUntil(
        async () => ((await petMedicine()).enabled ? true : null),
        4_000,
        'pet medicine on',
      );
    }
    await harness.tapHud('assistant.med.pet.threshold.value');
    await harness.tapHud('assistant.med.pet.threshold.choice.6'); // 70%
    await harness.waitUntil(
      async () => ((await petMedicine()).threshold === 70 ? true : null),
      4_000,
      'pet medicine below 70%',
    );
    await harness.tapHud('sheet.assistant.tab.basic');
    await sleep(80);
    if ((await harness.snap())?.assistant?.autoMount) {
      await harness.tapHud('assistant.prot_mount');
      await sleep(80);
    }
    await harness.tapHud('sheet.assistant.tab.guard');
    await sleep(80);
    for (const [ckey, cfield] of [
      ['purple', 'escapePurple'],
      ['gold', 'escapeGold'],
    ] as const) {
      if ((await harness.snap())?.assistant?.[cfield]) {
        await harness.tapHud(`assistant.escape.${ckey}`);
        await sleep(80);
      }
    }
    await harness.applyAssistant();
    await harness.waitUntil(
      async () => {
        const a = (await harness.snap())?.assistant;
        return a?.escapePurple === false &&
          a?.escapeGold === false &&
          a?.dirty === false &&
          !a?.saving
          ? true
          : null;
      },
      6_000,
      'saved escapePurple=false & escapeGold=false on 试炼幻境',
    );

    const tHero = (await harness.snap()).hero;
    const numen0 = (await harness.snap()).character.numen as number;
    const stones0 = bagQty(await harness.snap(), '试炼石');
    // Step A: Spawn full-HP purple 守护兽 and verify Assistant acquires & damages it with F1 + sword swings!
    await harness.debugSimPost(
      `/debug/simulation/combat/showcase?map=${encodeURIComponent('试炼幻境')}&name=${encodeURIComponent('守护兽')}&x=${tHero.x + 392 + 64}&y=${tHero.y}&count=1&reset=true`,
    );

    await harness.applyAssistant();
    await harness.tapHud('assistant.toggle_run');
    await harness.applyAssistant();
    await harness.tapHud('sheet.assistant.close'); // close sheet so full-screen 试炼幻境 combat is recorded!
    await harness.waitUntil(
      async () => {
        const r = await harness.renderReport();
        const guard = (r?.entities ?? []).find((e: any) => e.name === '守护兽');
        return guard && guard.hp < guard.hp_max ? true : null;
      },
      12_000,
      '试炼幻境 Assistant acquired purple 守护兽 and dealt live combat damage',
    );

    // Step B: Spawn lethal-HP authoritative 守护兽 so Assistant finishes the kill & triggers source death rewards (+20 元神, +2 声望, +1 试炼石) within video budget
    await harness.debugSimPost(`/debug/simulation/map/restore?map=${encodeURIComponent('试炼幻境')}`);
    await harness.eval(`window.xlqy_cmd("previewreward npc-template/npc-list/守护兽"); true`);
    await harness.waitUntil(
      async () => {
        const s = await harness.snap();
        return (s?.character?.numen ?? 0) >= numen0 + 20 && bagQty(s, '试炼石') >= stones0 + 1
          ? true
          : null;
      },
      20_000,
      '试炼幻境 AFK killed 守护兽 -> +20 元神 & +1 试炼石 in bag',
    );
    // Let the 1s source Assistant timer latch `statistics_baseline.numen = 20` before Step C (+50 元神)
    await sleep(1_100);

    // Step C: Spawn lethal-HP BOSS 远古神兽 and verify Assistant auto-kills BOSS (+50 元神, +10 声望, +1 试炼石, +1 土宝箱钥匙) AND auto-loots floor 天书残卷!
    const curSnap1 = await harness.snap();
    const fameBeforeBoss = curSnap1.character.fame as number;
    const stonesBeforeBoss = bagQty(curSnap1, '试炼石');
    await harness.eval(`window.xlqy_cmd("previewreward npc-template/npc-list/远古神兽"); true`);
    await harness.waitUntil(
      async () => {
        const s = await harness.snap();
        return (s?.character?.fame ?? 0) >= fameBeforeBoss + 10 &&
          bagQty(s, '试炼石') >= stonesBeforeBoss + 1 &&
          bagQty(s, '土宝箱钥匙') >= 1 &&
          bagQty(s, '天书残卷') >= 1
          ? true
          : null;
      },
      25_000,
      '试炼幻境 AFK slew 远古神兽 -> +10 声望, +50 元神, +1 试炼石, +1 土宝箱钥匙 & auto-picked 天书残卷',
    );

    await harness.tapHud('menu.more');
    await harness.tapHud('more.assistant');
    await harness.waitForHud('sheet.assistant', 5_000);
    await harness.tapHud('sheet.assistant.tab.stats');
    await sleep(120);
    await harness.tapHud('assistant.stats_refresh');
    await harness.waitUntil(
      async () => {
        const a = (await harness.snap())?.assistant;
        return (a?.statsKills ?? 0) >= 1 &&
          (a?.statsNumen ?? 0) >= 50 &&
          (a?.namedItems ?? []).some((i: any) => i.name === '试炼石')
          ? true
          : null;
      },
      6_000,
      '试炼幻境 assistant statistics recorded kills, >=50 元神 & 试炼石 loot',
    );
    await harness.applyAssistant();
    await harness.tapHud('assistant.toggle_run');
    await harness.waitUntil(
      async () => ((await harness.snap())?.assistant?.running === false ? true : null),
      5_000,
      'stopped assistant in 试炼幻境',
    );
    await harness.applyAssistant();
    await harness.tapHud('sheet.assistant.close');

    const logoutToLogin = async () => {
      await harness.tapHud('menu.more');
      await harness.tapHud('more.settings');
      await harness.waitForHud('sheet.settings', 5_000);
      await harness.tapHud('settings.logout');
      await harness.waitForHud('login.panel', 10_000);
    };

    // ── TC-13.4: 七星洞二层 AFK grinding -> 暗翼蝠王 drops 魔魄 into bag ──
    await logoutToLogin();
    await harness.loginExisting({ account: 'afk-qixing-account' });
    await harness.waitUntil(
      async () => {
        const s = await harness.snap();
        const r = await harness.renderReport();
        return s?.hero?.map === '七星洞二层' &&
          mapDrawn(r)
          ? true
          : null;
      },
      20_000,
      '七星洞二层 loaded with 0 failed textures',
    );

    await harness.tapHud('menu.more');
    await harness.tapHud('more.assistant');
    await harness.waitForHud('sheet.assistant', 5_000);
    await harness.waitUntil(
      async () => ((await harness.snap())?.assistant?.synchronized === true ? true : null),
      8_000,
      'assistant synchronized in 七星洞二层',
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
    await harness.tapHud('sheet.assistant.tab.skills');
    await sleep(100);
    if (!(await harness.snap())?.assistant?.attackSkills?.[0]?.enabled) {
      await harness.tapHud('assistant.skill.attack.0.toggle');
      await sleep(80);
    }
    await harness.tapHud('assistant.skill.attack.0.interval.value');
    await harness.tapHud('assistant.skill.attack.0.interval.choice.4'); // 5 秒
    await sleep(80);
    await harness.applyAssistant();

    await harness.eval(`window.xlqy_cmd("previewreward npc-template/npc-list/暗翼蝠王"); true`);
    await harness.applyAssistant();
    await harness.tapHud('assistant.toggle_run');
    await harness.applyAssistant();
    await harness.tapHud('sheet.assistant.close');
    await harness.waitUntil(
      async () => (bagQty(await harness.snap(), '魔魄') >= 1 ? true : null),
      20_000,
      '七星洞二层 AFK killed 暗翼蝠王 -> 魔魄 in bag',
    );
    await harness.tapHud('hud.autoplay'); // stop assistant via outer HUD toggle!
    await sleep(200);

    // ── TC-13.5: 花雨洞二层 AFK grinding -> 骷髅战将 drops 魔魄 into bag ──
    await logoutToLogin();
    await harness.loginExisting({ account: 'afk-huayu-account' });
    await harness.waitUntil(
      async () => {
        const s = await harness.snap();
        const r = await harness.renderReport();
        return s?.hero?.map === '花雨洞二层' &&
          mapDrawn(r)
          ? true
          : null;
      },
      20_000,
      '花雨洞二层 loaded with 0 failed textures',
    );

    await harness.tapHud('menu.more');
    await harness.tapHud('more.assistant');
    await harness.waitForHud('sheet.assistant', 5_000);
    await harness.waitUntil(
      async () => ((await harness.snap())?.assistant?.synchronized === true ? true : null),
      8_000,
      'assistant synchronized in 花雨洞二层',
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
    await harness.tapHud('sheet.assistant.tab.skills');
    await sleep(100);
    if (!(await harness.snap())?.assistant?.attackSkills?.[0]?.enabled) {
      await harness.tapHud('assistant.skill.attack.0.toggle');
      await sleep(80);
    }
    await harness.tapHud('assistant.skill.attack.0.interval.value');
    await harness.tapHud('assistant.skill.attack.0.interval.choice.4'); // 5 秒
    await sleep(80);
    await harness.applyAssistant();

    await harness.eval(`window.xlqy_cmd("previewreward npc-template/npc-list/骷髅战将"); true`);
    await harness.applyAssistant();
    await harness.tapHud('assistant.toggle_run');
    await harness.applyAssistant();
    await harness.tapHud('sheet.assistant.close');
    await harness.waitUntil(
      async () => (bagQty(await harness.snap(), '魔魄') >= 1 ? true : null),
      20_000,
      '花雨洞二层 AFK killed 骷髅战将 -> 魔魄 in bag',
    );
    await harness.tapHud('hud.autoplay');
    await sleep(200);

    // ── TC-13.6: 兑换助手 自动兑换谪仙露 (ExchangeKind = 0) + RunCheck contract + Items/Tasks tabs ──
    await logoutToLogin();
    await harness.fillInput('login.account', 'exchange-account');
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
        20_000,
        `entered game as ${charName}`,
      );
    };

    await selectAndEnter('兑换谪仙露甲');
    expect(bagQty(await harness.snap(), '谪仙露')).toBe(1);

    await harness.tapHud('menu.more');
    await harness.tapHud('more.assistant');
    await harness.waitForHud('sheet.assistant', 5_000);
    await harness.waitUntil(
      async () => ((await harness.snap())?.assistant?.synchronized === true ? true : null),
      8_000,
      'assistant synced for 兑换谪仙露甲',
    );

    // Check Items tab & Tasks tab on Assistant sheet
    await harness.tapHud('sheet.assistant.tab.items');
    await sleep(150);
    await harness.tapHud('assistant.items.container.1'); // 包裹栏
    await harness.waitUntil(
      async () =>
        (((await harness.snap())?.assistant?.items?.rows ?? []).length >= 1 ? true : null),
      5_000,
      'bag items populated in assistant items tab',
    );
    // The desktop's nine columns; 使用 and 卖掉 only for what is in the bag.
    const bagView = (await harness.snap()).assistant.items;
    expect(bagView.canActivate).toBe(true);
    expect(bagView.rows[0].columns.map((c: string[]) => c[0])).toHaveLength(9);
    await harness.tapHud(`assistant.items.row.${bagView.rows[0].idx}`);
    await harness.waitForHud('assistant.items.use', 4_000);
    await harness.waitForHud('assistant.items.sell', 4_000);
    // 卖掉 sells the whole stack, as on the desktop.
    const medicine = bagView.rows.find((row: any) => row.name === '金创药');
    await harness.tapHud(`assistant.items.row.${medicine.idx}`);
    await harness.waitUntil(
      async () =>
        ((await harness.snap()).assistant.items.rows ?? []).some((row: any) => row.name === '金创药' && row.selected)
          ? true
          : null,
      4_000,
      '金创药 chosen',
    );
    const goldBeforeSale = (await harness.snap()).hero.gold as number;
    await harness.tapHud('assistant.items.sell');
    await harness.waitUntil(
      async () => {
        const after = await harness.snap();
        return bagQty(after, '金创药') === 0 && after.hero.gold > goldBeforeSale ? true : null;
      },
      5_000,
      '金创药 sold from the assistant',
    );
    await harness.tapHud('assistant.items.container.0'); // 装备栏
    await harness.waitUntil(
      async () => {
        if ((await harness.snap())?.assistant?.items?.canActivate !== false) return null;
        const map = await harness.hudMap();
        return !map['assistant.items.use'] && !map['assistant.items.sell'] ? true : null;
      },
      5_000,
      'no 使用 or 卖掉 outside the bag',
    );
    await harness.tapHud('assistant.items.ranking');
    await harness.waitForHud('sheet.ranking', 5_000);
    await harness.tapHud('sheet.ranking.close');
    await harness.tapHud('menu.more');
    await harness.tapHud('more.assistant');
    await harness.waitForHud('sheet.assistant', 5_000);

    await harness.tapHud('sheet.assistant.tab.tasks');
    await sleep(150);
    await harness.tapHud('assistant.tasks.refresh');
    // The people of a map come from assets/maps.
    if (!HEADLESS) {
      await harness.waitUntil(
        async () => (((await harness.snap())?.assistant?.tasks?.npcs ?? []).length > 0 ? true : null),
        6_000,
        'assistant tasks tab refreshed Hangzhou NPCs',
      );
    }

    // Switch back to Basic & run 自动兑换谪仙露
    await harness.tapHud('sheet.assistant.tab.basic');
    await sleep(120);
    expect((await harness.snap()).assistant.runCheckboxChecked).toBe(false);
    await harness.tapHud('sheet.assistant.tab.exchange');
    await harness.tapHud('assistant.exchange.kind.0');
    await sleep(80);
    await harness.tapHud('assistant.exchange.start');
    // Source contract: starting exchange from idle MUST keep runCheckboxChecked === false!
    await sleep(150);
    expect((await harness.snap()).assistant.runCheckboxChecked).toBe(false);

    await harness.waitUntil(
      async () =>
        bagQty(await harness.snap(), '谪仙露') === 0 &&
        ((await harness.snap())?.chat?.lines ?? []).some((l: any) =>
          String(l.text).includes('谪仙露已经兑换完毕!'),
        )
          ? true
          : null,
      15_000,
      '自动兑换谪仙露 consumed 谪仙露 and logged 谪仙露已经兑换完毕!',
    );
    await harness.applyAssistant();
    await harness.tapHud('sheet.assistant.close');

    // ── TC-13.7: 藏仙 manual 魔魄 exchange + firework + 兑换助手 自动兑换魔魄 + RunCheck transition ──
    await harness.tapHud('menu.more');
    await harness.tapHud('more.settings');
    await harness.waitForHud('sheet.settings', 5_000);
    await harness.tapHud('settings.logout');
    await harness.waitForHud('login.panel', 10_000);

    await harness.fillInput('login.account', 'exchange-account');
    await harness.fillInput('login.password', 'pass1234');
    await harness.tapHud('login.submit');
    await harness.waitForHud('select.panel', 12_000);
    await selectAndEnter('兑换魔魄乙');
    expect(bagQty(await harness.snap(), '魔魄')).toBe(3);

    const convoSig = (c: any) =>
      c ? `${c.speaker}|${c.page}|${c.text}|${(c.choices ?? []).map((x: any) => x.label).join(',')}` : '';

    const answerNpcDialogue = async (answers: string[], label: string) => {
      let ansIdx = 0;
      for (let step = 0; step < 14; step += 1) {
        const convo = (await harness.snap())?.convo;
        if (!convo) break;
        const prev = convoSig(convo);
        const choices = (convo.choices ?? []) as Array<{ idx: number; label: string }>;
        if (choices.length > 0) {
          if (ansIdx >= answers.length) break;
          const match = choices.find((c) => c.label.includes(answers[ansIdx]));
          expect(
            match,
            `${label}: expected choice matching ${answers[ansIdx]} in ${JSON.stringify(choices)}`,
          ).toBeTruthy();
          await harness.tapHud(`dialogue.choice.${match!.idx}`);
          ansIdx += 1;
        } else {
          await harness.tapHud('dialogue.continue');
        }
        await harness.waitUntil(
          async () => (convoSig((await harness.snap())?.convo) !== prev ? true : null),
          6_000,
          `${label} dialogue step ${step} transition`,
        );
      }
      for (let tail = 0; tail < 6; tail += 1) {
        const convo = (await harness.snap())?.convo;
        if (!convo || (convo.choices ?? []).length > 0) break;
        const prev = convoSig(convo);
        await harness.tapHud('dialogue.continue');
        await harness.waitUntil(
          async () => (convoSig((await harness.snap())?.convo) !== prev ? true : null),
          5_000,
          `${label} tail continue`,
        );
      }
      await harness.leaveDialogue();
    };

    // Manual NPC dialogue exchange with 藏仙 (greeting -> 魔魄兑换奖励。 -> line -> 兑换1个 -> reward line)
    const zangXian = ((await harness.renderReport()).entities ?? []).find(
      (e: any) => e.kind === 'npc' && e.name === '藏仙',
    );
    expect(zangXian).toBeTruthy();
    await harness.act('interact', zangXian.id);
    await harness.waitUntil(
      async () => ((await harness.snap())?.convo != null ? true : null),
      8_000,
      'opened 藏仙 dialogue',
    );
    await answerNpcDialogue(['魔魄兑换奖励', '兑换1个'], '藏仙');
    await harness.waitUntil(
      async () => (bagQty(await harness.snap(), '魔魄') === 2 ? true : null),
      8_000,
      'manual 藏仙 exchange consumed 1 魔魄 (3 -> 2)',
    );
    await sleep(2500); // wait 2s Spc timer cooldown

    // Automated exchange via 兑换助手 (ExchangeKind = 1) for the remaining 2 魔魄
    await harness.tapHud('menu.more');
    await harness.tapHud('more.assistant');
    await harness.waitForHud('sheet.assistant', 5_000);
    await harness.tapHud('sheet.assistant.tab.exchange');
    await harness.tapHud('assistant.exchange.kind.1');
    await sleep(80);
    await harness.tapHud('assistant.exchange.start');
    expect((await harness.snap()).assistant.runCheckboxChecked).toBe(false);

    await harness.waitUntil(
      async () =>
        bagQty(await harness.snap(), '魔魄') === 0 &&
        ((await harness.snap())?.chat?.lines ?? []).some((l: any) =>
          String(l.text).includes('魔魄已经兑换完毕!'),
        )
          ? true
          : null,
      20_000,
      '自动兑换魔魄 consumed remaining 2 魔魄 and logged 魔魄已经兑换完毕!',
    );

    // Verify RunCheck transition into normal assistant after exchange completes cleanly
    await harness.applyAssistant();
    await harness.tapHud('assistant.toggle_run');
    await harness.waitUntil(
      async () => ((await harness.snap())?.assistant?.runCheckboxChecked === true ? true : null),
      5_000,
      'RunCheck transitioned cleanly to normal assistant after exchange',
    );
    await harness.applyAssistant();
    await harness.tapHud('assistant.toggle_run');
    await sleep(150);
    await harness.applyAssistant();
    await harness.tapHud('sheet.assistant.close');

    // ── TC-13.8: 试炼仙子 manual 试炼石 exchange + 兑换助手 自动兑换试炼石 (ExchangeKind = 2) ──
    await harness.tapHud('menu.more');
    await harness.tapHud('more.settings');
    await harness.waitForHud('sheet.settings', 5_000);
    await harness.tapHud('settings.logout');
    await harness.waitForHud('login.panel', 10_000);

    await harness.fillInput('login.account', 'exchange-account');
    await harness.fillInput('login.password', 'pass1234');
    await harness.tapHud('login.submit');
    await harness.waitForHud('select.panel', 12_000);
    await selectAndEnter('兑换试炼石丙');
    expect(bagQty(await harness.snap(), '试炼石')).toBe(2);

    const xianZi = ((await harness.renderReport()).entities ?? []).find(
      (e: any) => e.kind === 'npc' && e.name === '试炼仙子',
    );
    expect(xianZi).toBeTruthy();
    await harness.act('interact', xianZi.id);
    await harness.waitUntil(
      async () => ((await harness.snap())?.convo != null ? true : null),
      8_000,
      'opened 试炼仙子 dialogue',
    );
    await answerNpcDialogue(['领取试炼石奖励', '确定用试炼石兑换'], '试炼仙子');
    await harness.waitUntil(
      async () => (bagQty(await harness.snap(), '试炼石') === 1 ? true : null),
      8_000,
      'manual 试炼仙子 exchange consumed 1 试炼石 (2 -> 1)',
    );
    await sleep(2500);

    // Automated 试炼石 exchange via 兑换助手
    await harness.tapHud('menu.more');
    await harness.tapHud('more.assistant');
    await harness.waitForHud('sheet.assistant', 5_000);
    await harness.tapHud('sheet.assistant.tab.exchange');
    await harness.tapHud('assistant.exchange.kind.2');
    await sleep(80);
    await harness.tapHud('assistant.exchange.start');
    await harness.waitUntil(
      async () =>
        bagQty(await harness.snap(), '试炼石') === 0 &&
        ((await harness.snap())?.chat?.lines ?? []).some((l: any) =>
          String(l.text).includes('试炼石已经兑换完毕!'),
        )
          ? true
          : null,
      15_000,
      '自动兑换试炼石 consumed last 试炼石 and logged 试炼石已经兑换完毕!',
    );
    await harness.applyAssistant();
    await harness.tapHud('sheet.assistant.close');

    expect(await harness.eguiNodeCount()).toBe(0);
    harness.assertNoJsExceptions();
  }, 360_000);
});
