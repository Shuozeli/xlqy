import { afterAll, beforeAll, describe, expect, it } from 'vitest';
import { MobileDeviceHarness, sleep } from './harness';

const SUITE_11_WORLD = {
  format: 'xlqy-test-world',
  id: 'mobile/pvp-duel-assistant-afk',
  random_seed: 261111,
  clock: { kind: 'system' },
  accounts: [
    {
      id: 'pvp-account-a',
      password: { kind: 'test-default' },
      characters: [
        {
          id: 'pvp-duelist-a',
          name: '切磋内丹甲',
          archetype: 'fresh-character',
          profession: 'taoist',
          gender: 'female',
          level: 50,
          ascension: 0,
          attributes: {
            strength: 260,
            celerity: 260,
            body: 320,
            soul: 260,
            fight_points: 10,
          },
          currencies: { gold: 100000 },
          location: { map: '杭州城', x: 8142, y: 7777 },
          equipment: [{ slot: 'weapon', item: '青霜剑' }],
          bag: [
            { slot: 0, item: '金创药', quantity: 10 },
            { slot: 1, item: '托管丹', quantity: 1 },
          ],
          skills: [{ skill: '道家/剑术/001', level: 5 }],
          quick_skills: [{ slot: 0, skill: '道家/剑术/001' }],
        },
      ],
    },
    {
      id: 'pvp-account-c',
      password: { kind: 'test-default' },
      characters: [
        {
          id: 'pvp-vendetta-a',
          name: '仇杀狂客丙',
          archetype: 'fresh-character',
          profession: 'taoist',
          gender: 'female',
          level: 60,
          ascension: 0,
          attributes: {
            strength: 6000,
            celerity: 6000,
            body: 400,
            soul: 200,
          },
          currencies: { gold: 50000 },
          location: { map: '仙霞岭', x: 22112, y: 4240 },
          equipment: [{ slot: 'weapon', item: '青霜剑' }],
          skills: [{ skill: '道家/剑术/001', level: 5 }],
          quick_skills: [{ slot: 0, skill: '道家/剑术/001' }],
        },
      ],
    },
    {
      id: 'pvp-account-b',
      password: { kind: 'test-default' },
      characters: [
        {
          id: 'pvp-duelist-b',
          name: '切磋对手乙',
          archetype: 'fresh-character',
          profession: 'buddhist',
          gender: 'female',
          level: 50,
          ascension: 0,
          attributes: {
            strength: 120,
            celerity: 120,
            body: 500,
            soul: 150,
          },
          currencies: { gold: 50000 },
          location: { map: '杭州城', x: 8190, y: 7777 },
        },
        {
          id: 'pvp-vendetta-b',
          name: '野外受敌丁',
          archetype: 'fresh-character',
          profession: 'scholar',
          gender: 'female',
          level: 35,
          ascension: 0,
          attributes: {
            strength: 20,
            celerity: 20,
            body: 20,
            soul: 20,
          },
          pools: { life: 5, thew: 20, mana: 20 },
          currencies: { gold: 10000 },
          location: { map: '仙霞岭', x: 22160, y: 4240 },
        },
      ],
    },
  ],
  guilds: [],
};

describe('11 · Two-Client PvP Peace/Duel/Vendetta, Full Assistant Tabs & Offline AFK Trust', () => {
  const harness = new MobileDeviceHarness();

  beforeAll(async () => {
    await harness.start({
      worldJson: SUITE_11_WORLD,
      recordSlug: 'e2e_11_pvp_duel_assistant_afk',
    });
  });

  afterAll(async () => {
    await harness.stop();
  });

  it('TC-11.1..11.10: protects in Peace mode, duels in 切磋, kills & revives in wild 仇杀, configures all Assistant tabs + live auto-kill stats, and enters OfflineTrust', async () => {
    await harness.launchApp({ clearData: true });
    await harness.fillInput('login.account', 'pvp-account-a');
    await harness.fillInput('login.password', 'pass1234');
    await harness.tapHud('login.submit');
    await harness.waitForHud('select.panel', 12_000);
    const charsA = (await harness.snap()).session.characters as Array<{ name: string }>;
    const duelIdxA = charsA.findIndex((c) => c.name === '切磋内丹甲');
    await harness.tapHud(`select.slot.${duelIdxA}`);
    await sleep(80);
    await harness.tapHud('select.enter');
    await harness.waitUntil(
      async () => ((await harness.snap())?.inGame ? true : null),
      15_000,
      'entered game as 切磋内丹甲',
    );

    const peer = await harness.spawnPeer();
    await peer.act('session_account', 'pvp-account-b');
    await peer.act('session_password', 'pass1234');
    await peer.act('session_login');
    await peer.waitUntil(
      async () => ((await peer.snap())?.session?.screen === 'select' ? true : null),
      12_000,
      'peer select screen',
    );
    const charsB = (await peer.snap()).session.characters as Array<{ name: string }>;
    const duelIdxB = charsB.findIndex((c) => c.name === '切磋对手乙');
    await peer.act('session_select_char', '', duelIdxB);
    await sleep(80);
    await peer.act('session_enter_char');
    await peer.waitUntil(
      async () => ((await peer.snap())?.inGame ? true : null),
      15_000,
      'peer entered game as 切磋对手乙',
    );

    // TC-11.1: Peace mode (pkMode = 0) does NOT harm nearby player
    expect((await harness.snap()).hero.pkMode).toBe(0);
    const peerHpPeace0 = (await peer.snap()).hero.hp[0] as number;
    await harness.tapHud('hud.attack');
    await sleep(500);
    expect((await peer.snap()).hero.hp[0]).toBe(peerHpPeace0);

    // TC-11.2: Both switch to 切磋 (pkMode = 1) -> real PvP damage inflicted!
    await harness.tapHud('menu.character');
    await harness.waitForHud('sheet.character', 5_000);
    await harness.tapHud('char.pk.1');
    await harness.waitUntil(
      async () => ((await harness.snap())?.hero?.pkMode === 1 ? true : null),
      5_000,
      'Android switched to 切磋 (pkMode = 1)',
    );
    await harness.tapHud('sheet.character.close');

    await peer.act('set_pk', '', 1);
    await peer.waitUntil(
      async () => ((await peer.snap())?.hero?.pkMode === 1 ? true : null),
      5_000,
      'Peer switched to 切磋 (pkMode = 1)',
    );

    await harness.tapHud('hud.cycle_target');
    await sleep(150);
    await harness.tapHud('hud.skill.0'); // F1 道家/剑术/001
    await harness.tapHud('hud.attack');
    await peer.waitUntil(
      async () => ((await peer.snap())?.hero?.hp?.[0] < peerHpPeace0 ? true : null),
      10_000,
      'duel PvP reduced 切磋对手乙 HP',
    );

    // TC-11.4 .. TC-11.9: Full 仙侣内丹助手 configuration, live monster auto-combat, and stats reset!
    await harness.tapHud('menu.more');
    await harness.tapHud('more.assistant');
    await harness.waitForHud('sheet.assistant', 5_000);

    // Basic tab toggles & F1 skill slot configuration (TC-11.5 & TC-11.6)
    const gatherBefore = Boolean((await harness.snap()).assistant.autoGather);
    await harness.tapHud('assistant.opt.gather');
    await harness.waitUntil(
      async () => (Boolean((await harness.snap())?.assistant?.autoGather) !== gatherBefore ? true : null),
      4_000,
      'toggled autoGather',
    );
    await harness.tapHud('assistant.opt.gather'); // restore false so combat runs immediately
    await sleep(100);
    await harness.tapHud('assistant.basic.repair');
    await sleep(100);
    await harness.tapHud('sheet.assistant.tab.skills');
    await sleep(120);
    if (!(await harness.snap()).assistant.attackSkills[0].enabled) {
      await harness.tapHud('assistant.skill.attack.0.toggle');
    }
    await sleep(120);

    // Medicine tab (TC-11.7): each rule switches off as well as on, and its
    // percentage steps without touching anything else.
    const rule = async (list: 'medicine' | 'meditation', key: string) =>
      (await harness.snap()).assistant[list].find((r: any) => r.key === key);
    await harness.tapHud('sheet.assistant.tab.med');
    await sleep(120);
    const lifeBefore = await rule('medicine', 'life');
    await harness.tapHud('assistant.med.life.toggle');
    await sleep(120);
    expect((await rule('medicine', 'life')).enabled).toBe(!lifeBefore.enabled);
    await harness.tapHud('assistant.med.life.toggle');
    await harness.tapHud('assistant.med.life.threshold.up');
    await sleep(120);
    const lifeAfter = await rule('medicine', 'life');
    expect(lifeAfter.enabled).toBe(lifeBefore.enabled);
    expect(lifeAfter.threshold).toBeGreaterThan(lifeBefore.threshold);

    // 自动打坐 switches off; nothing is sent until 应用设置.
    await harness.tapHud('sheet.assistant.tab.guard');
    await sleep(120);
    await harness.tapHud('assistant.prot_escape');
    if ((await harness.snap()).assistant.autoSit) {
      await harness.tapHud('assistant.sit.master');
    }
    await harness.tapHud('assistant.sit.mana.threshold.value');
    await harness.tapHud('assistant.sit.mana.threshold.choice.6');
    await harness.waitUntil(
      async () => {
        const a = (await harness.snap()).assistant;
        const picked = a.meditation.find((r: any) => r.key === 'mana').threshold === 70;
        return picked && !a.autoSit && a.dirty ? true : null;
      },
      6_000,
      'meditation settings changed, not applied yet',
    );

    // Leaving with changes asks; 先留着 keeps the draft for the next time.
    await harness.tapHud('sheet.assistant.close');
    await harness.waitForHud('assistant.leaving', 4_000);
    await harness.tapHud('assistant.leaving.keep');
    await harness.waitUntil(
      async () => ((await harness.hudMap())['sheet.assistant'] ? null : true),
      4_000,
      'assistant left with the draft kept',
    );
    await harness.tapHud('menu.more');
    await harness.tapHud('more.assistant');
    await harness.waitForHud('sheet.assistant', 5_000);
    const kept = (await harness.snap()).assistant;
    expect(kept.dirty).toBe(true);
    expect(kept.autoSit).toBe(false);
    await harness.applyAssistant();

    // Auto-chat lines (TC-11.8) + start/stop sync (TC-11.4)
    await harness.tapHud('sheet.assistant.tab.chat');
    await sleep(120);
    await harness.fillInput('assistant.chat_input', '内丹挂机巡逻中');
    await harness.tapHud('assistant.chat_add');
    await harness.waitUntil(
      async () =>
        String((await harness.snap()).assistant.chatLines).split('\n').includes('内丹挂机巡逻中')
          ? true
          : null,
      4_000,
      'chat line added',
    );

    await harness.applyAssistant();
    await harness.tapHud('assistant.toggle_run');
    await harness.waitUntil(
      async () => ((await harness.snap())?.assistant?.running === true ? true : null),
      5_000,
      'Assistant started running',
    );
    expect((await harness.snap()).hero.autoplay).toBe(true);
    await harness.waitUntil(
      async () => ((await harness.hudTexts())['assistant.toggle_run']?.includes('停止挂机') ? true : null),
      4_000,
      'the key offers to stop',
    );
    await harness.applyAssistant();
    await harness.tapHud('assistant.toggle_run'); // stop assistant before OfflineTrust
    await harness.waitUntil(
      async () => ((await harness.snap())?.assistant?.running === false ? true : null),
      5_000,
      'Assistant stopped cleanly',
    );
    await harness.applyAssistant();
    await harness.tapHud('sheet.assistant.close');
    await sleep(200);

    // TC-11.10: Use 托管丹 (+24h AFK trust time) then trigger Offline AFK Trust (🌙 离线托管挂机)!
    await harness.tapHud('menu.inventory');
    await harness.waitForHud('sheet.bag', 5_000);
    await harness.tapHud('bag.slot.1');
    await sleep(100);
    await harness.tapHud('bag.use_btn');
    await harness.waitUntil(
      async () =>
        !((await harness.snap())?.bag?.items ?? []).some((i: any) => i.name === '托管丹')
          ? true
          : null,
      6_000,
      '托管丹 consumed to grant 24h AFK trust time',
    );
    await harness.tapHud('sheet.bag.close');
    await sleep(150);

    await harness.tapHud('menu.more');
    await harness.tapHud('more.settings');
    await harness.waitForHud('sheet.settings', 5_000);
    await harness.tapHud('settings.trust');
    await harness.waitForHud('login.panel', 12_000);

    // Relaunch app with clean storage & fresh client PK timer while pvp-account-a stays in OfflineTrust!
    await harness.launchApp({ clearData: true });
    await harness.loginExisting({ account: 'pvp-account-c' });
    expect((await harness.snap()).hero.map).toBe('仙霞岭');

    await harness.tapHud('menu.more');
    await harness.tapHud('more.assistant');
    await harness.waitForHud('sheet.assistant', 5_000);
    for (const [optKey, snapField] of [
      ['gather', 'autoGather'],
      ['dig', 'autoDig'],
      ['peel', 'autoPeel'],
      ['pickup', 'autoPickup'],
    ] as const) {
      if ((await harness.snap())?.assistant?.[snapField]) {
        await harness.tapHud(`assistant.opt.${optKey}`);
        await sleep(80);
      }
    }
    await harness.tapHud('sheet.assistant.tab.skills');
    await sleep(120);
    if (!(await harness.snap()).assistant.attackSkills[0].enabled) {
      await harness.tapHud('assistant.skill.attack.0.toggle');
    }
    await sleep(150);
    await harness.tapHud('sheet.assistant.tab.stats');
    await sleep(120);

    const wPos = (await harness.snap()).hero;
    await harness.debugSimPost(
      `/debug/simulation/combat/showcase?map=${encodeURIComponent('仙霞岭')}&name=${encodeURIComponent('山鸡')}&x=${wPos.x + 392 + 48}&y=${wPos.y}&count=3&reset=true`,
    );
    await harness.waitUntil(
      async () =>
        ((await harness.renderReport()).entities ?? []).some(
          (e: any) => e.name === '山鸡' && e.hp > 0,
        )
          ? true
          : null,
      8_000,
      'spawned 山鸡 on 仙霞岭',
    );

    await harness.applyAssistant();
    await harness.tapHud('assistant.toggle_run');
    await harness.waitUntil(
      async () => {
        await harness.act('assistant_stats', 'refresh');
        await sleep(300);
        return ((await harness.snap())?.assistant?.statsKills ?? 0) >= 1 ? true : null;
      },
      20_000,
      'Assistant automatically hunted & killed 山鸡 (statsKills >= 1)',
    );
    await harness.tapHud('assistant.stats_refresh');
    await sleep(200);
    // The averages of the desktop's 统计 page.
    expect(String((await harness.snap()).assistant.statsHourly)).toMatch(/\d/);
    await harness.tapHud('assistant.stats_clear');
    await harness.waitUntil(
      async () => (((await harness.snap())?.assistant?.statsKills ?? -1) === 0 ? true : null),
      6_000,
      'Assistant statsKills reset to 0',
    );
    await harness.applyAssistant();
    await harness.tapHud('assistant.toggle_run'); // stop assistant before PvP
    await harness.waitUntil(
      async () => ((await harness.snap())?.assistant?.running === false ? true : null),
      5_000,
      'Assistant stopped on 仙霞岭',
    );
    await harness.applyAssistant();
    await harness.tapHud('sheet.assistant.close');
    await sleep(200);

    // TC-11.3: Peer switches to 野外受敌丁 on 仙霞岭 -> 仇杀 (pkMode = 2) kills opponent -> opponent revives!

    await peer.act('logout', 'login');
    await peer.waitUntil(
      async () => ((await peer.snap())?.session?.screen === 'login' ? true : null),
      10_000,
      'peer returned to login',
    );
    await peer.act('session_account', 'pvp-account-b');
    await peer.act('session_password', 'pass1234');
    await peer.act('session_login');
    await peer.waitUntil(
      async () => ((await peer.snap())?.session?.screen === 'select' ? true : null),
      12_000,
      'peer select screen #2',
    );
    const vendIdxB = ((await peer.snap()).session.characters as any[]).findIndex(
      (c) => c.name === '野外受敌丁',
    );
    await peer.act('session_select_char', '', vendIdxB);
    await sleep(80);
    await peer.act('session_enter_char');
    await peer.waitUntil(
      async () => ((await peer.snap())?.hero?.map === '仙霞岭' ? true : null),
      15_000,
      'peer entered 仙霞岭 as 野外受敌丁',
    );

    // Ensure 野外受敌丁 drops any starter 护身符 (so peaceful wild victim isn't charm-immune) & walks beside 仇杀狂客丙!
    const peerBag = ((await peer.snap())?.bag?.items ?? []) as Array<{ slot: number; name: string }>;
    for (const bagEntry of peerBag) {
      if (bagEntry.name.includes('护身符')) {
        await peer.act('destroy_bag', '', bagEntry.slot);
        await peer.waitUntil(
          async () => ((await peer.snap())?.prompt ? true : null),
          5_000,
          'peer is asked whether to destroy the 护身符',
        );
        await peer.act('modal_confirm');
        await peer.waitUntil(
          async () => ((await peer.snap())?.prompt ? null : true),
          5_000,
          'the question is answered',
        );
      }
    }
    const victimPos = (await peer.snap()).hero;
    await harness.act('walk_to', '', victimPos.x - 48, victimPos.y);
    await harness.waitUntil(
      async () => {
        const me = (await harness.snap())?.hero;
        const vHero = (await peer.snap())?.hero;
        return me && vHero && Math.hypot(vHero.x - me.x, vHero.y - me.y) <= 180 ? true : null;
      },
      12_000,
      '仇杀狂客丙 walked within melee/magic range of 野外受敌丁',
    );

    // Switch 仇杀狂客丙 to 仇杀 (pkMode = 2) & slay 野外受敌丁!
    await harness.tapHud('menu.character');
    await harness.waitForHud('sheet.character', 5_000);
    await harness.tapHud('char.pk.2');
    await harness.waitUntil(
      async () => ((await harness.snap())?.hero?.pkMode === 2 ? true : null),
      5_000,
      'switched to 仇杀 (pkMode = 2)',
    );
    await harness.tapHud('sheet.character.close');

    await harness.tapHud('hud.cycle_target');
    await sleep(150);
    await harness.tapHud('hud.skill.0');
    await harness.tapHud('hud.attack');
    await peer.waitUntil(
      async () => ((await peer.snap())?.hero?.dead === true ? true : null),
      12_000,
      '野外受敌丁 slain in 仇杀 PvP',
    );
    await peer.act('revive');
    await peer.waitUntil(
      async () => ((await peer.snap())?.hero?.dead === false ? true : null),
      10_000,
      '野外受敌丁 revived after PvP death',
    );

    peer.close();
    harness.assertNoJsExceptions();
  });
});
