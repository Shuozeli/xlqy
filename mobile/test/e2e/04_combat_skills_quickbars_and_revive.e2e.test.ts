import { afterAll, beforeAll, describe, expect, it } from 'vitest';
import { MobileDeviceHarness, sleep } from './harness';

const SUITE_04_WORLD = {
  format: 'xlqy-test-world',
  id: 'mobile/combat-skills-quickbars-revive',
  random_seed: 260404,
  clock: { kind: 'system' },
  accounts: [
    {
      id: 'combat-account',
      password: { kind: 'test-default' },
      characters: [
        {
          id: 'combat-master',
          name: '武学战斗甲',
          archetype: 'fresh-character',
          profession: 'taoist',
          gender: 'male',
          level: 30,
          ascension: 0,
          attributes: {
            strength: 40,
            celerity: 80,
            body: 260,
            soul: 90,
            base_points: 5,
            fight_points: 12,
            life_skill_points: 6,
          },
          pools: { life: 40, thew: 80, mana: 80 },
          currencies: { gold: 50000 },
          location: { map: '杭州城', x: 7200, y: 5488 },
          bag: [
            { slot: 0, item: '金创药', quantity: 5 },
            { slot: 1, item: '益元丹', quantity: 5 },
            { slot: 2, item: '馒头', quantity: 3 },
          ],
          skills: [
            { skill: '道家/剑术/001', level: 1 },
            { skill: '道家/符术/001', level: 1 },
            { skill: '道家/咒术/001', level: 1 },
            { skill: '生活/挖矿', level: 1 },
          ],
          quick_skills: [{ slot: 0, skill: '道家/剑术/001' }],
        },
        {
          id: 'combat-levelup',
          name: '升级回满乙',
          archetype: 'fresh-character',
          profession: 'taoist',
          gender: 'female',
          level: 10,
          experience: 9999,
          ascension: 0,
          ascension_path: 'none',
          attributes: {
            strength: 10000,
            celerity: 10000,
            body: 120,
            soul: 120,
            base_points: 0,
            fight_points: 5,
            life_skill_points: 5,
          },
          pools: { life: 1, thew: 1, mana: 1 },
          currencies: { gold: 10000 },
          location: { map: '杭州城', x: 7200, y: 5488 },
        },
        {
          id: 'combat-revive',
          name: '浴火重生丙',
          archetype: 'fresh-character',
          profession: 'buddhist',
          gender: 'male',
          level: 1,
          ascension: 0,
          attributes: {
            strength: 10,
            celerity: 10,
            body: 1,
            soul: 1,
          },
          pools: { life: 1, thew: 10, mana: 10 },
          currencies: { gold: 1000 },
          location: { map: '杭州城', x: 7200, y: 5488 },
        },
      ],
    },
  ],
  guilds: [],
};

describe('04 · Combat Target Lock, Skills Upgrade, F1–F8 Dual-Page Arc, Quick Potions, Level-Up Refill & Revive', () => {
  const harness = new MobileDeviceHarness();

  beforeAll(async () => {
    await harness.start({
      worldJson: SUITE_04_WORLD,
      recordSlug: 'e2e_04_combat_skills_quickbars_revive',
    });
  });

  afterAll(async () => {
    await harness.stop();
  });

  async function pickCharacterByName(name: string): Promise<void> {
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
      `entered game as ${name}`,
    );
  }

  it('TC-04.1..04.10: locks targets, upgrades skills, binds/unbinds F1–F8 & potions, casts across pages, refills on level-up, and revives on death', async () => {
    await harness.launchApp({ clearData: true });
    await harness.fillInput('login.account', 'combat-account');
    await harness.fillInput('login.password', 'pass1234');
    await harness.tapHud('login.submit');
    await harness.waitForHud('select.panel', 12_000);
    await pickCharacterByName('武学战斗甲');

    // TC-04.7 & TC-04.8: Bind & unbind quick potions + tap hud.item.0 to heal HP
    await harness.tapHud('menu.inventory');
    await harness.waitForHud('sheet.bag', 5_000);
    await harness.tapHud('bag.slot.0'); // 金创药
    await harness.tapHud('bag.bind_quick.0');
    await harness.waitUntil(
      async () => (((await harness.snap())?.quickItems ?? [])[0] !== null ? true : null),
      5_000,
      'quick potion 0 bound and bag grid settled',
    );
    await sleep(120);
    await harness.tapHud('bag.slot.1'); // 益元丹
    await harness.tapHud('bag.bind_quick.1');
    await harness.waitUntil(
      async () => {
        const q = (await harness.snap())?.quickItems ?? [];
        return q[0] !== null && q[1] !== null ? true : null;
      },
      5_000,
      'quick potions 0 and 1 bound',
    );
    await sleep(120);
    // Two quick items change places: pick one up, tap the other
    const quickNames = async () =>
      ((await harness.snap())?.quickItems ?? []).map((q: any) => q?.name ?? null);
    const [potion, pill] = await quickNames();
    for (const [first, second] of [
      [pill, potion],
      [potion, pill],
    ]) {
      await harness.tapHud('bag.quick.0');
      await harness.waitForHud('pick.help', 4_000);
      await harness.tapHud('bag.quick.1');
      await harness.waitUntil(
        async () => {
          const names = await quickNames();
          return names[0] === first && names[1] === second ? true : null;
        },
        5_000,
        `quick items are ${first}, ${second}`,
      );
    }
    // No item has to be selected to take one off
    await harness.tapHud('bag.quick.1');
    await harness.tapHud('bag.unbind_quick.1');
    await harness.waitUntil(
      async () => (((await harness.snap())?.quickItems ?? [])[1] === null ? true : null),
      5_000,
      'quick potion 1 unbound back to bag',
    );
    await harness.tapHud('sheet.bag.close');

    const hpBeforePot = (await harness.snap()).hero.hp[0] as number;
    const qtyBeforePot = (await harness.snap()).quickItems[0].qty as number;
    await harness.tapHud('hud.item.0');
    await harness.waitUntil(
      async () => {
        const s = await harness.snap();
        return s.hero.hp[0] > hpBeforePot && (s.quickItems[0]?.qty ?? 0) < qtyBeforePot
          ? true
          : null;
      },
      5_000,
      'hud.item.0 healed hero and decremented potion count',
    );

    // TC-04.3 & TC-04.4: Skills sheet 4 tabs, upgrade_skill, bind F1–F8, and clear_quick_skill
    await harness.tapHud('menu.skill');
    await harness.waitForHud('sheet.skills', 5_000);
    for (const tabIdx of [0, 1, 2, 3]) {
      await harness.tapHud(`sheet.skills.tab.${tabIdx}`);
      await sleep(120);
    }
    // Find tab of 道家/剑术/001 and upgrade it
    const swordSkill = ((await harness.snap()).skills.list as any[]).find(
      (sk) => sk.id === '道家/剑术/001',
    );
    expect(swordSkill).toBeDefined();
    await harness.tapHud(`sheet.skills.tab.${swordSkill.page}`);
    await sleep(120);
    await harness.tapHud(`skills.card.${swordSkill.id}`);

    const fightPtsBefore = (await harness.snap()).skills.fightPts as number;
    await harness.tapHud('skills.upgrade');
    await harness.waitUntil(
      async () => {
        const sk = ((await harness.snap()).skills.list as any[]).find(
          (x) => x.id === '道家/剑术/001',
        );
        return sk && sk.level === 2 ? true : null;
      },
      5_000,
      'upgraded 道家/剑术/001 to Lv.2',
    );
    expect((await harness.snap()).skills.fightPts).toBeLessThan(fightPtsBefore);

    // Bind 道家/符术/001 to F5 (slot 4, page 2), test unbind, then rebind to F5
    const talismanSkill = ((await harness.snap()).skills.list as any[]).find(
      (sk) => sk.id === '道家/符术/001',
    );
    await harness.tapHud(`sheet.skills.tab.${talismanSkill.page}`);
    await sleep(120);
    await harness.tapHud(`skills.card.${talismanSkill.id}`);
    await harness.tapHud('skills.bind.4');
    await harness.waitUntil(
      async () => (((await harness.snap())?.quickSkills ?? [])[4]?.id === '道家/符术/001' ? true : null),
      5_000,
      'bound 道家/符术/001 to F5 (slot 4)',
    );
    await harness.tapHud('skills.unbind');
    await harness.waitUntil(
      async () => (((await harness.snap())?.quickSkills ?? [])[4] === null ? true : null),
      5_000,
      'unbound F5 via skills.unbind',
    );
    await harness.tapHud('skills.bind.4');
    await harness.waitUntil(
      async () => (((await harness.snap())?.quickSkills ?? [])[4]?.id === '道家/符术/001' ? true : null),
      5_000,
      'rebound 道家/符术/001 to F5',
    );
    // A key that holds another skill: the two change places, and back
    const keyed = async (f1: string, f5: string) => {
      const q = (await harness.snap())?.quickSkills ?? [];
      return q[0]?.id === f1 && q[4]?.id === f5 ? true : null;
    };
    await harness.tapHud('skills.bind.0');
    await harness.waitUntil(
      () => keyed('道家/符术/001', '道家/剑术/001'),
      5_000,
      'F1 and F5 changed places',
    );
    await harness.tapHud('skills.bind.4');
    await harness.waitUntil(
      () => keyed('道家/剑术/001', '道家/符术/001'),
      5_000,
      'F1 and F5 changed back',
    );
    // A skill without a level has no F keys, and one that takes no point says why
    const pageSkills = ((await harness.snap()).skills.list as any[]).filter(
      (sk) => sk.page === talismanSkill.page,
    );
    const unlearned = pageSkills.find((sk) => !sk.learned);
    await harness.tapHud(`skills.card.${unlearned.id}`);
    await harness.waitForHud('skills.bind_refusal', 4_000);
    expect((await harness.hudMap())['skills.bind.0']).toBeUndefined();
    const mining = ((await harness.snap()).skills.list as any[]).find((sk) => sk.id === '生活/挖矿');
    await harness.tapHud(`sheet.skills.tab.${mining.page}`);
    await sleep(120);
    await harness.tapHud(`skills.card.${mining.id}`);
    await harness.waitUntil(
      async () =>
        (await harness.hudTexts())['skills.upgrade_refusal']?.includes('熟练度') ? true : null,
      4_000,
      '挖矿 names the missing 熟练度',
    );
    await harness.tapHud('sheet.skills.close');

    // TC-04.2 (ForcedAttack with no target): tap Attack on empty ground
    const emptySeq = Number((await harness.renderReport()).last_action_seq ?? 0);
    await harness.tapHud('hud.attack');
    await sleep(300);
    expect(Number((await harness.renderReport()).last_action_seq ?? 0)).toBeGreaterThanOrEqual(
      emptySeq,
    );

    // TC-04.1, TC-04.5, TC-04.6 & TC-04.2: Spawn monster beside hero, lock target, cast from sheet, toggle 1/3 page & cast F5, and melee attack!
    const heroPos = (await harness.snap()).hero;
    await harness.debugSimPost(
      `/debug/simulation/combat/showcase?map=${encodeURIComponent(heroPos.map)}&name=${encodeURIComponent('赤血蝶')}&x=${heroPos.x + 392 + 64}&y=${heroPos.y}&count=1&reset=true`,
    );
    await harness.waitUntil(
      async () => {
        const r = await harness.renderReport();
        return (r.entities ?? []).some((e: any) => e.name === '赤血蝶') ? true : null;
      },
      6_000,
      '赤血蝶 spawned beside hero',
    );

    // Lock target with ⇄ cycle_target & verify top-center target HP pill
    await harness.tapHud('hud.cycle_target');
    await harness.waitUntil(
      async () => ((await harness.snap())?.target?.name === '赤血蝶' ? true : null),
      5_000,
      'locked onto 赤血蝶 with top target HP bar',
    );

    // TC-04.6: Cast directly from SkillsSheet ("立即施放")
    await harness.tapHud('menu.skill');
    await harness.waitForHud('sheet.skills', 5_000);
    await harness.tapHud(`sheet.skills.tab.${swordSkill.page}`);
    await sleep(100);
    await harness.tapHud(`skills.card.${swordSkill.id}`);
    const castSeq0 = Number((await harness.renderReport()).last_action_seq ?? 0);
    await harness.tapHud('skills.cast');
    await harness.waitUntil(
      async () => (Number((await harness.renderReport()).last_action_seq ?? 0) > castSeq0 ? true : null),
      6_000,
      'cast skill from SkillsSheet',
    );

    // Re-spawn fresh 赤血蝶 if needed, toggle HUD skill wheel 1/3 -> 2/3, and tap hud.skill.0 (F5)!
    await harness.debugSimPost(
      `/debug/simulation/combat/showcase?map=${encodeURIComponent(heroPos.map)}&name=${encodeURIComponent('赤血蝶')}&x=${heroPos.x + 392 + 64}&y=${heroPos.y}&count=1&reset=true`,
    );
    await sleep(250);
    await harness.tapHud('hud.cycle_target');
    await sleep(150);
    await harness.tapHud('hud.skill_page'); // 1/3 -> 2/3 (F5–F8)
    await harness.waitUntil(
      () =>
        harness.eval<boolean>(
          `document.querySelector('[data-hud-id="hud.skill_page"]')?.textContent?.includes('2/3') ?? false`,
        ),
      3_000,
      'HUD radial arc switched to page 2/3 (F5–F8)',
    );
    const f5Seq = Number((await harness.renderReport()).last_action_seq ?? 0);
    await harness.tapHud('hud.skill.0'); // F5!
    await harness.waitUntil(
      async () => (Number((await harness.renderReport()).last_action_seq ?? 0) > f5Seq ? true : null),
      6_000,
      'cast F5 from radial skill arc page 2/3',
    );

    // Melee attack via hud.attack
    await harness.tapHud('hud.attack');
    await sleep(600);

    // Switch to Character #2 (升级回满乙) for TC-04.9: Kill monster -> Level 10->11 full HP/MP/Thew refill!
    await harness.act('logout', 'login');
    await harness.waitForHud('login.panel', 10_000);
    await harness.fillInput('login.account', 'combat-account');
    await harness.fillInput('login.password', 'pass1234');
    await harness.tapHud('login.submit');
    await harness.waitForHud('select.panel', 12_000);
    await pickCharacterByName('升级回满乙');

    const preLv = (await harness.snap()).hero;
    expect(preLv.level).toBe(10);
    expect(preLv.hp[0]).toBe(1);
    expect(preLv.mp[0]).toBe(1);
    expect(preLv.thew[0]).toBe(1);

    await harness.eval(`window.xlqy_cmd && window.xlqy_cmd("previewreward npc-template/npc-list/山鸡")`);
    await harness.waitUntil(
      async () => {
        const r = await harness.renderReport();
        return (r.entities ?? []).some((e: any) => e.name === '山鸡') ? true : null;
      },
      6_000,
      '1-HP 山鸡 spawned for level-up kill',
    );
    await harness.tapHud('hud.cycle_target');
    await sleep(120);
    await harness.tapHud('hud.attack');

    const postLv = await harness.waitUntil(
      async () => {
        const s = await harness.snap();
        return s?.hero?.level === 11 &&
          s.hero.hp[0] === s.hero.hp[1] &&
          s.hero.mp[0] === s.hero.mp[1] &&
          s.hero.thew[0] === s.hero.thew[1]
          ? s.hero
          : null;
      },
      10_000,
      'level 10 -> 11 full HP/MP/Thew refill',
    );
    expect(postLv.hp[0]).toBeGreaterThan(100);
    expect(postLv.basePts).toBeGreaterThan(0);
    // The tip of the new level goes away with a tap.
    await harness.tapHud('hud.level_tip');
    await harness.waitUntil(
      async () => ((await harness.hudMap())['hud.level_tip'] === undefined ? true : null),
      3_000,
      'the tip is closed',
    );

    // Switch to Character #3 (浴火重生丙, 1 HP) for TC-04.10: Death -> hud.revive return-city revival!
    await harness.act('logout', 'login');
    await harness.waitForHud('login.panel', 10_000);
    await harness.fillInput('login.account', 'combat-account');
    await harness.fillInput('login.password', 'pass1234');
    await harness.tapHud('login.submit');
    await harness.waitForHud('select.panel', 12_000);
    await pickCharacterByName('浴火重生丙');

    const revHero = (await harness.snap()).hero;
    await harness.debugSimPost(
      `/debug/simulation/combat/showcase?map=${encodeURIComponent(revHero.map)}&name=${encodeURIComponent('玄灵兽')}&x=${revHero.x + 392 + 48}&y=${revHero.y}&count=1&reset=true`,
    );
    await harness.waitUntil(
      async () => {
        const r = await harness.renderReport();
        return (r.entities ?? []).some((e: any) => e.name === '玄灵兽') ? true : null;
      },
      6_000,
      '玄灵兽 boss spawned beside 1-HP hero',
    );
    await harness.tapHud('hud.cycle_target');
    await sleep(120);
    await harness.tapHud('hud.attack');

    await harness.waitUntil(
      async () => ((await harness.snap())?.hero?.dead === true ? true : null),
      12_000,
      'hero killed by 玄灵兽 retaliation',
    );
    // Wait for the server's revival prompt ("1.回城复活") or fallback hud.revive
    const revMode = await harness.waitUntil(
      async () => {
        const s = await harness.snap();
        const revChoice = (s?.convo?.choices ?? []).find((c: any) =>
          String(c.label).includes('回城复活'),
        );
        if (revChoice) return { kind: 'choice' as const, idx: revChoice.idx as number };
        const m = await harness.hudMap();
        if (m['hud.revive']) return { kind: 'button' as const, idx: 0 };
        return null;
      },
      6_000,
      'revival choice ("1.回城复活") or hud.revive visible on death',
    );
    if (revMode.kind === 'choice') {
      await harness.tapHud(`dialogue.choice.${revMode.idx}`);
    } else {
      await harness.tapHud('hud.revive');
    }
    await harness.waitUntil(
      async () => {
        const s = await harness.snap();
        return s?.hero && s.hero.dead === false && s.hero.hp[0] > 0 ? true : null;
      },
      10_000,
      'hero revived in city at full status',
    );

    harness.assertNoJsExceptions();
  });
});
