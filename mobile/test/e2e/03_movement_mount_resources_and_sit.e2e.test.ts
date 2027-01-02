import { afterAll, beforeAll, describe, expect, it } from 'vitest';
import { MobileDeviceHarness, sleep } from './harness';

const SUITE_03_WORLD = {
  format: 'xlqy-test-world',
  id: 'mobile/movement-mount-resources-sit',
  random_seed: 260303,
  clock: { kind: 'system' },
  accounts: [
    {
      id: 'rider-account',
      password: { kind: 'test-default' },
      characters: [
        {
          id: 'rider-player',
          name: 'Art全能行者',
          archetype: 'fresh-character',
          profession: 'taoist',
          gender: 'female',
          level: 90,
          ascension: 3,
          attributes: {
            strength: 260,
            celerity: 260,
            body: 60_000, // the monsters of 试炼幻境 must not reach the hero's end
            soul: 420,
            fight_points: 20,
            life_skill_points: 20,
          },
          pools: { life: 60, thew: 60, mana: 60 },
          currencies: { gold: 50000 },
          location: { map: '杭州城', x: 544, y: 327 },
          equipment: [{ slot: 'mount', item: '苍松', quantity: 1 }],
          bag: [
            { slot: 0, item: '试炼卷轴', quantity: 1 },
            { slot: 1, item: '土宝箱钥匙', quantity: 2 },
          ],
          skills: [
            { skill: '生活/挖矿', level: 9 },
            { skill: '生活/采集', level: 9 },
            { skill: '生活/剥取', level: 9 },
          ],
        },
      ],
    },
    {
      id: 'observer-account',
      password: { kind: 'test-default' },
      characters: [
        {
          id: 'observer-player',
          name: '观骑同伴',
          archetype: 'fresh-character',
          profession: 'scholar',
          gender: 'female',
          level: 50,
          location: { map: '杭州城', x: 580, y: 340 },
        },
      ],
    },
  ],
  guilds: [],
};

describe('03 · Movement, 40-Frame Zero-Flicker, Mount Observer, Portal, Sit & Gathering', () => {
  const harness = new MobileDeviceHarness();

  beforeAll(async () => {
    await harness.start({
      worldJson: SUITE_03_WORLD,
      recordSlug: 'e2e_03_movement_mount_resources_sit',
    });
  });

  afterAll(async () => {
    await harness.stop();
  });

  it('TC-03.1..03.10: walks smoothly with 0 flicker, interrupts paths, syncs mount, meditates, crosses portals, picks up loot, gathers/digs/peels, and opens chests', async () => {
    await harness.launchApp({ clearData: true });
    await harness.loginExisting({ account: 'rider-account' });

    // TC-03.6: Sit meditation recovers HP / MP / Thew from injured baseline
    const beforeSit = await harness.snap();
    const hp0 = beforeSit.hero.hp[0] as number;
    const mp0 = beforeSit.hero.mp[0] as number;
    expect(hp0).toBeLessThan(beforeSit.hero.hp[1]);

    await harness.tapHud('menu.more');
    await harness.tapHud('more.settings');
    await harness.tapHud('settings.rest');
    await harness.waitUntil(
      async () => {
        const s = await harness.snap();
        return s.hero.hp[0] > hp0 && s.hero.mp[0] > mp0 ? true : null;
      },
      12_000,
      'sit meditation HP/MP recovery',
    );

    // TC-03.1: Virtual joystick drag with 40 consecutive frames of sprite_drawn === true (0 flicker!)
    // Login can finish while the first actor texture is still decoding.
    // Require it to appear before the swipe, then count every sample.
    await harness.waitUntil(
      async () => ((await harness.renderReport()).player?.sprite_drawn ? true : null),
      12_000,
      'hero sprite before joystick movement',
    );
    const startSnap = await harness.snap();
    const startX = startSnap.hero.x as number;
    const startY = startSnap.hero.y as number;
    const motionBefore = (await harness.renderReport()).player?.motion ?? {};

    const swipeTask = harness.swipeHud('hud.joystick', 48, 16, 2_200);
    let flickerCount = 0;
    let sampledFrames = 0;
    for (let i = 0; i < 40; i++) {
      await sleep(45);
      const r = await harness.renderReport();
      sampledFrames++;
      if (!r.player?.sprite_drawn) {
        flickerCount++;
      }
      expect((r.ui_render_tree?.nodes ?? []).length).toBe(0);
    }
    await swipeTask;
    const motionAfter = (await harness.renderReport()).player?.motion ?? {};
    await sleep(300);

    const movedSnap = await harness.snap();
    const movedDist = Math.hypot(movedSnap.hero.x - startX, movedSnap.hero.y - startY);
    expect(sampledFrames).toBe(40);
    expect(flickerCount).toBe(0);
    expect(movedDist).toBeGreaterThan(24);
    // The drawn hero moves on every display frame while walking, not only on
    // the 40 ms movement ticks (which would freeze about half the frames).
    const movingFrames = (motionAfter.moving_frames ?? 0) - (motionBefore.moving_frames ?? 0);
    const frozenFrames = (motionAfter.frozen_frames ?? 0) - (motionBefore.frozen_frames ?? 0);
    expect(movingFrames).toBeGreaterThan(30);
    expect(frozenFrames / movingFrames).toBeLessThan(0.2);

    // TC-03.2: Movement direction interrupt mid-walk (interrupt a long eastward walk and reverse west)
    const eastDestX = movedSnap.hero.x + 480;
    await harness.act('walk_to', '', eastDestX, movedSnap.hero.y);
    await harness.waitUntil(
      async () => ((await harness.snap())?.hero?.x > movedSnap.hero.x + 20 ? true : null),
      4_000,
      'started walking east',
    );
    await harness.swipeHud('hud.joystick', -52, 0, 1_100);
    await sleep(300);
    const revSnap = await harness.snap();
    expect(revSnap.hero.x).toBeLessThan(eastDestX - 120);

    // TC-03.2b: Touching open WorldStage map intentionally does NOT walk hero (8-way D-pad only!) + two-finger pinch-to-zoom (0.5x–2.0x)
    const preTapHero = (await harness.snap()).hero;
    const preTapReport = await harness.renderReport();
    expect(preTapReport.audio?.bgmPlaying).toBe(true);
    const hangzhouBgm = String(preTapReport.audio?.bgmUri || '');
    expect(hangzhouBgm).toContain('.mp3');

    // Bare ground: a tap on a monster or an herb goes there (suite 22).
    const px = Number(preTapReport.viewportWidth) / Number(preTapReport.canvasWidth);
    // Clearance is in canvas units, like the actor positions. Convert
    // only the chosen tap to device pixels, including on embedded displays.
    const bodies = ((preTapReport.entities ?? []) as any[]).map((e) => [e.view_x, e.view_y]);
    const spot = [0.4, 0.45, 0.55, 0.6, 0.65]
      .flatMap((fx) => [0.3, 0.4, 0.6, 0.68].map((fy) => [fx, fy]))
      .map(([fx, fy]) => [preTapReport.canvasWidth * fx, preTapReport.canvasHeight * fy])
      .map((at) => ({ at, room: Math.min(...bodies.map(([x, y]) => Math.hypot(x - at[0], y - 60 - at[1]))) }))
      .sort((m, n) => n.room - m.room)[0];
    expect(spot.room).toBeGreaterThan(120);
    harness.adb('shell', 'input', 'tap', ...spot.at.map((n) => String(Math.round(n * px))));
    await sleep(300);
    const postTapHero = (await harness.snap()).hero;
    expect(Math.hypot(postTapHero.x - preTapHero.x, postTapHero.y - preTapHero.y)).toBeLessThan(8);

    await harness.fillInput('world.sim_pinch', '120,240');
    await harness.waitUntil(
      async () => ((Number((await harness.renderReport()).camera?.world_zoom ?? 1) > 1.35) ? true : null),
      4_000,
      'two-finger pinch spread zooms in (> 1.35x)',
    );
    await harness.fillInput('world.sim_pinch', '240,96');
    await harness.waitUntil(
      async () => ((Number((await harness.renderReport()).camera?.world_zoom ?? 1) < 0.85) ? true : null),
      4_000,
      'two-finger pinch-in zooms out (< 0.85x)',
    );
    await harness.act('set_zoom', '', 100);
    await sleep(150);

    // TC-03.5: Mount ride/dismount synced to nearby observer client
    await harness.act('walk_to', '', 560, 340);
    await harness.waitUntil(
      async () => {
        const s = await harness.snap();
        return Math.hypot(s.hero.x - 560, s.hero.y - 340) < 64 ? true : null;
      },
      8_000,
      'arrived near observer',
    );

    const peer = await harness.spawnPeer();
    await peer.loginExisting({ account: 'observer-account' });

    await harness.tapHud('hud.mount');
    await harness.waitUntil(
      async () => ((await harness.snap())?.hero?.mount === true ? true : null),
      5_000,
      'hero mounted',
    );
    await harness.waitUntil(
      async () => ((await harness.hudTexts())['hud.mount'] === '下坐骑' ? true : null),
      3_000,
      'the key says 下坐骑',
    );
    await peer.waitUntil(
      async () => {
        const pr = await peer.renderReport();
        const ent = (pr.entities ?? []).find((e: any) => e.name === 'Art全能行者');
        const isMounted =
          Boolean(ent) &&
          (String(ent.action || '').startsWith('骑') ||
            String(ent.declared_frame_base || ent.frame_url || '').includes('mount'));
        return isMounted ? true : null;
      },
      10_000,
      'observer sees Art全能行者 mounted',
    );

    await harness.tapHud('hud.mount');
    await harness.waitUntil(
      async () => ((await harness.snap())?.hero?.mount === false ? true : null),
      5_000,
      'hero dismounted',
    );
    await harness.waitUntil(
      async () => ((await harness.hudTexts())['hud.mount'] === '上坐骑' ? true : null),
      3_000,
      'the key says 上坐骑',
    );
    peer.close();

    // TC-03.3 & TC-03.4: Open MapSearchSheet via minimap, inspect route line, and traverse portal 杭州城 -> 天目山
    await harness.tapHud('hud.minimap');
    await harness.waitForHud('sheet.map', 5_000);
    await harness.fillInput('map.filter', '天目');
    await sleep(150);

    // Tap map canvas slightly to trigger walk_to + minimap route destination first
    const mapRect = await harness.waitForHud('map.canvas', 4_000);
    const dpr = await harness.eval<number>('window.devicePixelRatio || 1');
    harness.adb(
      'shell',
      'input',
      'tap',
      String(Math.round((mapRect[0] + mapRect[2] * 0.04) * dpr)),
      String(Math.round((mapRect[1] + mapRect[3] * 0.04) * dpr)),
    );
    await harness.waitUntil(
      async () => ((await harness.snap())?.minimap?.dest !== null ? true : null),
      4_000,
      'minimap route destination line active',
    );

    // Walk directly into 杭州城 -> 天目山 portal at (385, 314)
    await harness.act('walk_to', '', 385, 314);
    await harness.waitUntil(
      async () => {
        const [s, r] = await Promise.all([harness.snap(), harness.renderReport()]);
        return s?.hero?.map === '天目山' &&
          r.map?.background?.ready &&
          r.player?.sprite_drawn &&
          r.audio?.bgmPlaying === true &&
          String(r.audio?.bgmUri || '') !== hangzhouBgm
          ? true
          : null;
      },
      25_000,
      'portal transition 杭州城 -> 天目山 with map, sprite & switched map BGM ready',
    );
    // A second map: every 天目山 object in view (trees, rocks, props) is drawn
    // from its exported image, and none failed to load.
    await harness.waitUntil(
      async () => {
        const objects = (await harness.renderReport()).map?.objects;
        return (objects?.visible ?? 0) > 0 && objects.drawn === objects.visible ? true : null;
      },
      10_000,
      '天目山 map objects drawn',
    );
    expect((await harness.renderReport()).map?.objects?.failed ?? -1).toBe(0);

    // TC-03.7: Ground loot drop & pickup via contextual hud.pickup pill
    const bagBeforePickup = ((await harness.snap()).bag.items as any[]).length;
    await harness.debugSimPost(
      `/debug/simulation/pickup/showcase?player=${encodeURIComponent('Art全能行者')}&batch=1&equipment=true`,
    );
    await harness.waitForHud('hud.pickup', 8_000);
    await harness.tapHud('hud.pickup');
    await harness.waitUntil(
      async () => {
        const items = ((await harness.snap())?.bag?.items ?? []) as any[];
        return items.length > bagBeforePickup ? true : null;
      },
      10_000,
      'ground loot picked up into bag',
    );

    // TC-03.8 (Gather Herb 采集), TC-03.9 (Dig Ore 挖掘), TC-03.10a (Peel Corpse 剥取)
    for (const [mode, expectedLabel] of [
      ['gather', '采集'],
      ['dig', '挖掘'],
      ['peel', '剥取'],
    ] as const) {
      const heroNow = (await harness.snap()).hero;
      await harness.debugSimPost(
        `/debug/simulation/resources/showcase?map=${encodeURIComponent(heroNow.map)}&x=${heroNow.x}&y=${heroNow.y}&mode=${mode}&index=0&full=false`,
      );
      await harness.waitUntil(
        async () => {
          const talks = ((await harness.snap())?.interact?.talk ?? []) as Array<{
            id: string;
            label: string;
          }>;
          return talks.find((t) => t.label === expectedLabel) ?? null;
        },
        8_000,
        `contextual ${expectedLabel} button ready`,
      );
      const seqBefore = Number((await harness.renderReport()).last_action_seq ?? 0);
      await harness.tapHud('hud.talk');
      let sawHudCast = false;
      await harness.waitUntil(
        async () => {
          const [r, s, hud] = await Promise.all([
            harness.renderReport(),
            harness.snap(),
            harness.hudMap(),
          ]);
          if (s?.cast && hud['hud.cast']) {
            sawHudCast = true;
          }
          return (
            Boolean(r.cast_preparation) ||
            (Number(r.last_action_seq ?? 0) > seqBefore && r.cast_preparation === null)
          );
        },
        6_000,
        `${expectedLabel} cast started`,
      );
      if (!sawHudCast && (await harness.snap())?.cast) {
        await harness.waitForHud('hud.cast', 2_000);
        sawHudCast = true;
      }
      await harness.waitUntil(
        async () => {
          const r = await harness.renderReport();
          return r.cast_preparation === null && Number(r.last_action_seq ?? 0) > seqBefore
            ? true
            : null;
        },
        10_000,
        `${expectedLabel} action completed`,
      );
      expect(sawHudCast || (await harness.hudMap())['hud.cast'] === undefined).toBe(true);
    }
    const heroAfterRes = (await harness.snap()).hero;
    await harness.debugSimPost(
      `/debug/simulation/resources/clear?map=${encodeURIComponent(heroAfterRes.map)}`,
    );

    // TC-03.10b: Use 试炼卷轴 to enter 试炼幻境, walk to 土宝箱, and tap 开启 to open treasure chest!
    await harness.tapHud('menu.inventory');
    await harness.waitForHud('sheet.bag', 5_000);
    const scrollItem = ((await harness.snap()).bag.items as any[]).find(
      (i) => i.name === '试炼卷轴',
    );
    expect(scrollItem).toBeDefined();
    await harness.tapHud(`bag.slot.${scrollItem.slot}`);
    await sleep(120);
    await harness.tapHud('bag.use_btn');

    await harness.waitUntil(
      async () => {
        const [s, r] = await Promise.all([harness.snap(), harness.renderReport()]);
        return s?.hero?.map === '试炼幻境' && r.map?.background?.ready && r.player?.sprite_drawn
          ? true
          : null;
      },
      20_000,
      'teleported to 试炼幻境 via 试炼卷轴',
    );
    if (await harness.eval<boolean>(`Boolean(document.querySelector('[data-hud-id="sheet.bag"]'))`)) {
      await harness.tapHud('sheet.bag.close');
    }

    const chestPos = await harness.waitUntil(
      async () => {
        const r = await harness.renderReport();
        const c = (r.entities ?? []).find(
          (e: any) => e.name === '土宝箱' && e.state !== 8,
        );
        return c ? { id: c.id as string, x: Number(c.authoritative_world_x), y: Number(c.authoritative_world_y) } : null;
      },
      10_000,
      'visible live 土宝箱 in 试炼幻境',
    );

    const keysBefore = (((await harness.snap()).bag.items as any[]).find(
      (i) => i.name === '土宝箱钥匙',
    )?.qty ?? 0) as number;
    expect(keysBefore).toBe(2);

    await harness.act('walk_to', '', chestPos.x, chestPos.y - 32);
    await harness.waitUntil(
      async () => {
        const s = await harness.snap();
        return Math.hypot(s.hero.x - chestPos.x, s.hero.y - (chestPos.y - 32)) < 64
          ? true
          : null;
      },
      15_000,
      'walked next to 土宝箱',
    );

    // Cycle or tap hud.talk if 土宝箱 is active, or trigger interact on chestPos.id
    const talkMatch = ((await harness.snap())?.interact?.talk ?? []).find(
      (t: any) => t.id === chestPos.id || t.label === '开启',
    );
    if (talkMatch && ((await harness.snap()).interact.talk[0]?.id === talkMatch.id)) {
      await harness.tapHud('hud.talk');
    } else {
      await harness.act('interact', chestPos.id);
    }

    await harness.waitUntil(
      async () => {
        const keysAfter = (((await harness.snap())?.bag?.items ?? []) as any[]).find(
          (i) => i.name === '土宝箱钥匙',
        )?.qty ?? 0;
        return keysAfter === keysBefore - 1 ? true : null;
      },
      12_000,
      '土宝箱 opened and consumed 1 土宝箱钥匙',
    );

    harness.assertNoJsExceptions();
  });
});
