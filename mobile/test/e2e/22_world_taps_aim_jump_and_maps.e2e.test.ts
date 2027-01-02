import { afterAll, beforeAll, describe, expect, it } from 'vitest';
import { HEADLESS, MobileDeviceHarness, sleep, type GodotPeerClient } from './harness';

// What the desktop does with the mouse and Ctrl, Shift, Alt, by finger: a tap
// on the world fights, gathers, picks up and lets go; a held key points a
// strike, a skill, a jump or an order at a place. And the two minimap sizes,
// the world map and a walk to typed coordinates.
const HERO = 'Art指哪打哪'; // the debug pickup route serves only Art… names
const MATE = '指哪打哪乙';
const FIELD = { map: '杭州城', x: 8142, y: 7777 };
const MONSTER = '赤血蝶';

type Rect = [number, number, number, number];
type Point = [number, number];

const person = (id: string, name: string, extra: object) => ({
  id: `${id}-account`,
  password: { kind: 'test-default' },
  characters: [
    {
      id,
      name,
      archetype: 'fresh-character',
      profession: 'taoist',
      gender: 'male',
      level: 50,
      ascension: 0,
      attributes: { strength: 60, celerity: 120, body: 500, soul: 200 },
      ...extra,
    },
  ],
});

const WORLD = {
  format: 'xlqy-test-world',
  id: 'mobile/world-taps-aim-jump-maps',
  random_seed: 261222,
  clock: { kind: 'system' },
  accounts: [
    person('hero', HERO, {
      location: FIELD,
      pools: { pet_life: 1000 },
      equipment: [{ slot: 'pet', item: '雪刃虎', pet_level: 50, pet_faith: 220 }],
      bag: [{ slot: 0, item: '金创药', quantity: 5 }],
      skills: [
        { skill: '道家/剑术/001', level: 1 },
        { skill: '道家/剑术/003', level: 1 },
        { skill: '生活/采集', level: 9 },
        { skill: '生活/挖矿', level: 9 },
      ],
      quick_skills: [
        { slot: 0, skill: '道家/剑术/001' },
        { slot: 1, skill: '道家/剑术/003' },
      ],
    }),
    person('mate', MATE, { location: { ...FIELD, x: FIELD.x + 250 } }),
    person('talk', '问路道人戊', { location: { ...FIELD, x: 6867, y: 8458 } }),
    person('chest', '开箱寻宝丁', {
      level: 90, // the monsters of this map must not reach the hero's end
      attributes: { strength: 60, celerity: 120, body: 60_000, soul: 200 },
      location: { map: '试炼幻境', x: 10080, y: 2160 },
      bag: [{ slot: 0, item: '土宝箱钥匙', quantity: 2 }],
    }),
    person('feud', '仇杀出门丙', { level: 80, ascension: 3, location: { map: '仙霞岭', x: 22112, y: 4240 } }),
  ],
  guilds: [],
};

describe('22 · The world under the finger: taps, aimed keys, jump, orders and the maps', () => {
  const harness = new MobileDeviceHarness();
  let mate: GodotPeerClient;

  beforeAll(async () => {
    await harness.start({ worldJson: WORLD, recordSlug: 'e2e_22_world_taps_aim_jump_maps' });
    await harness.launchApp({ clearData: true });
    await harness.loginExisting({ account: 'hero-account' });
  });

  afterAll(async () => {
    await harness.stop();
  });

  const entities = async (): Promise<any[]> => (await harness.renderReport()).entities ?? [];
  const hero = async () => (await harness.snap()).hero;
  const away = (a: any, b: any) => Math.hypot(a.x - b.x, a.y - b.y);
  const swipe = (from: Point, to: Point, ms: number) =>
    harness.adb('shell', 'input', 'swipe', ...[...from, ...to, ms].map((n) => String(Math.round(n))));
  const tapAt = async (at: Point) => {
    swipe(at, at, 35);
    await sleep(60);
  };

  /** The device pixel where the world point `dx, dy` from the hero is drawn. */
  const beside = async (dx: number, dy: number): Promise<Point> => {
    const r = await harness.renderReport();
    const px = Number(r.viewportWidth) / Number(r.canvasWidth);
    const me = await hero();
    const { min_x, min_y } = r.camera.world_viewport;
    return [(me.x + dx - min_x) * r.camera.scale * px, (me.y + dy - min_y) * r.camera.scale * px];
  };

  const bodyOf = async (id: string): Promise<Point> => {
    const r = await harness.renderReport();
    const px = Number(r.viewportWidth) / Number(r.canvasWidth);
    const body = r.entities.find((e: any) => e.id === id);
    return [body.view_x * px, (body.view_y - 30 * r.camera.scale) * px];
  };

  const centre = async (key: string): Promise<Point> => {
    const [x, y, w, h] = await harness.waitForHud(key);
    return [x + w / 2, y + h / 2];
  };

  /** Hold `key` until it waits for a place. */
  const hold = async (key: string) => {
    const at = await centre(key);
    swipe(at, at, 600);
    await harness.waitForHud('hud.aim', 3_000);
  };

  /** The places of the keys come up to 0.2 s late. */
  const aimGone = () =>
    harness.waitUntil(
      async () => ((await harness.hudMap())['hud.aim'] ? null : true),
      1_500,
      'no key waits for a place',
    );

  /** Wait until the view stands still: a place read while the hero walks is gone when the tap comes. */
  const standing = async () => {
    let last = '';
    await harness.waitUntil(
      async () => {
        const { x, y } = (await harness.renderReport()).camera;
        const same = last === `${x},${y}`;
        last = `${x},${y}`;
        return same;
      },
      8_000,
      'the hero stands still',
      300,
    );
  };

  const monster = async (dx: number) => {
    // A hero still fighting the last one would strike the next, of the same id, at once.
    await harness.waitUntil(
      async () => {
        if (!(await harness.snap())?.target?.id) return true;
        await tapAt(await beside(-60, 170));
        return null;
      },
      6_000,
      'the last target let go',
      400,
    );
    await standing();
    const me = await hero();
    await harness.debugSimPost(
      `/debug/simulation/combat/showcase?map=${encodeURIComponent(FIELD.map)}&name=${encodeURIComponent(MONSTER)}&x=${me.x + 392 + dx}&y=${me.y}&count=1&reset=true`,
    );
    const id = await harness.waitUntil(
      // The last one had the same id: wait for the fresh one.
      async () =>
        (await entities()).find(
          (e) => e.name === MONSTER && !e.dead && e.hp === e.hp_max && Math.abs(e.x - me.x - dx) < 70,
        )?.id ?? null,
      6_000,
      `a ${MONSTER} beside the hero`,
    );
    await harness.drawnInPlace(id);
    return id;
  };

  const lifeOf = async (id: string) => (await entities()).find((e) => e.id === id);
  const hurt = (id: string) =>
    harness.waitUntil(
      async () => {
        const body = await lifeOf(id);
        return !body || body.dead || body.hp < body.hp_max ? true : null;
      },
      10_000,
      `${id} is hurt`,
    );

  // The people of the towns come with the art, which a headless run may not have.
  // First: the resource fixture below takes the people off the map.
  it.skipIf(HEADLESS && !process.env.XLQY_E2E_ASSETS)('TC-22.13: one tap on an NPC goes there and talks', async () => {
    // Arrange
    await harness.launchApp({ clearData: true });
    await harness.loginExisting({ account: 'talk-account' });
    const npc = await harness.waitUntil(
      async () => (await entities()).find((e) => e.name === '铁铺掌柜') ?? null,
      10_000,
      '铁铺掌柜 in view',
    );

    // Act
    await tapAt(await bodyOf(npc.id));

    // Assert
    await harness.waitUntil(
      async () => ((await harness.snap()).convo ? true : null),
      8_000,
      'the dialogue',
    );
    await harness.launchApp({ clearData: true });
    await harness.loginExisting({ account: 'hero-account' });
  });

  it('TC-22.1: one tap on a monster goes there and fights', async () => {
    // Arrange
    const id = await monster(220);

    // Act
    await tapAt(await bodyOf(id));

    // Assert
    await hurt(id);
  });

  it('TC-22.2: a tap on the ground lets go of the target', async () => {
    // Arrange
    const id = await monster(300);
    await tapAt(await bodyOf(id));
    await harness.waitUntil(
      async () => ((await harness.snap())?.target?.id === id ? true : null),
      4_000,
      'the monster is the target',
    );

    // Act
    await tapAt(await beside(-60, 170));

    // Assert
    await harness.waitUntil(
      async () => ((await harness.snap())?.target?.id ? null : true),
      4_000,
      'no target',
    );
  });

  it('TC-22.3: one tap fetches the item under the finger', async () => {
    // Arrange
    await harness.debugSimPost('/debug/simulation/combat/showcase?' + new URLSearchParams({
      map: FIELD.map, name: MONSTER, x: '600', y: '600', count: '1', reset: 'true',
    }));
    await harness.debugSimPost(
      `/debug/simulation/pickup/showcase?player=${encodeURIComponent(HERO)}&batch=1&equipment=true`,
    );
    const lying = async () => (await entities()).filter((e) => e.kind === 'item');
    await harness.waitUntil(
      async () => ((await lying()).length ? true : null),
      6_000,
      'items on the ground',
    );
    await standing();
    const me = await hero();
    const far = (await lying()).sort((a, b) => away(b, me) - away(a, me))[0];
    const r = await harness.renderReport();
    const px = Number(r.viewportWidth) / Number(r.canvasWidth);

    // Act
    await tapAt([far.view_x * px, far.view_y * px]);

    // Assert
    await harness.waitUntil(
      async () => ((await lifeOf(far.id)) ? null : true),
      8_000,
      `${far.name} picked up`,
    );
  });

  for (const mode of ['gather', 'dig']) {
    it(`TC-22.3: one tap on a resource works it (${mode})`, async () => {
      // Arrange
      const me = await hero();
      await harness.debugSimPost(
        '/debug/simulation/resources/showcase?' + new URLSearchParams({
          map: FIELD.map, x: String(me.x), y: String(me.y), mode, index: '0', full: 'false',
        }),
      );
      const label = mode === 'dig' ? '挖掘' : '采集';
      const target = await harness.waitUntil(
        async () => ((await harness.snap()).interact?.talk ?? []).find((row: any) => row.label === label) ?? null,
        8_000,
        label,
      );
      const before = Number((await harness.renderReport()).last_action_seq ?? 0);

      // Act
      await tapAt(await bodyOf(target.id));

      // Assert
      await harness.waitUntil(
        async () => (Number((await harness.renderReport()).last_action_seq ?? 0) > before ? true : null),
        12_000,
        `${label} done`,
      );
      await harness.debugSimPost(`/debug/simulation/resources/clear?map=${encodeURIComponent(FIELD.map)}`);
    });
  }

  it('TC-22.4: the held 攻击 key strikes the place, and the key gives up on a second tap', async () => {
    // Arrange
    await hold('hud.attack');
    await harness.tapHud('hud.attack');
    const gone = !(await harness.hudMap())['hud.aim'];
    const id = await monster(120);

    // Act
    await hold('hud.attack');
    await tapAt(await bodyOf(id));

    // Assert
    expect(gone).toBe(true);
    await aimGone();
    await hurt(id);
  });

  it('TC-22.5: a skill slides from its key onto a monster that was not the target', async () => {
    // Arrange
    const id = await monster(160);
    const key = await centre('hud.skill.0');

    // Act
    swipe(key, await bodyOf(id), 500);

    // Assert
    await hurt(id);
    await aimGone();
  });

  it('TC-22.6: 跳跃 jumps ahead at a tap, and to a place after a hold', async () => {
    // Arrange
    await tapAt(await beside(-60, 170));
    await sleep(1_500);
    const start = await hero();

    // Act, Assert: ahead
    await harness.tapHud('hud.jump');
    const landed = await harness.waitUntil(
      async () => {
        const now = await hero();
        return away(now, start) > 90 ? now : null;
      },
      4_000,
      'the hero jumped',
    );
    expect((await harness.snap()).hud.jumpCd).toBeGreaterThan(0);

    // Act, Assert: to a place
    await harness.waitUntil(
      async () => ((await harness.snap()).hud.jumpCd === 0 ? true : null),
      6_000,
      'the next jump is ready',
    );
    await hold('hud.jump');
    await tapAt(await beside(220, -90));
    await harness.waitUntil(
      async () => (away(await hero(), { x: landed.x + 220, y: landed.y - 90 }) < 80 ? true : null),
      4_000,
      'the hero jumped to the place',
    );
  });

  it('TC-22.7: 指挥 sends the pet to a place while its owner stays', async () => {
    // Arrange
    const pet = await harness.waitUntil(
      async () => (await entities()).find((e) => e.kind === 'pet') ?? null,
      6_000,
      'the pet',
    );
    await sleep(2_000); // the pet catches up after the jumps
    const me = await hero();

    // Act: the place where the last jump began
    await harness.tapHud('hud.companion');
    await harness.waitForHud('hud.aim', 3_000);
    await tapAt(await beside(-220, 90));

    // Assert
    await harness.waitUntil(
      async () => {
        const now = await lifeOf(pet.id);
        return now && Math.abs(now.x - (me.x - 220)) < 70 ? true : null;
      },
      8_000,
      'the pet went there',
    );
    expect(away(await hero(), me)).toBeLessThan(10);
  });

  it('TC-22.8: Back and 取消 leave a held key', async () => {
    for (const leave of [async () => harness.pressBack(), () => harness.tapHud('hud.aim.cancel')]) {
      // Arrange
      await hold('hud.skill.0');

      // Act
      await leave();

      // Assert
      await harness.waitUntil(
        async () => ((await harness.hudMap())['hud.aim'] ? null : true),
        3_000,
        'the hint is gone',
      );
      expect((await harness.hudMap())['exit.return']).toBeUndefined();
    }

    // Act, Assert: with no key waiting, Back opens the exit menu
    harness.pressBack();
    await harness.waitForHud('exit.return', 4_000);
    harness.pressBack();
    await harness.waitUntil(
      async () => ((await harness.hudMap())['exit.return'] ? null : true),
      4_000,
      'Back closes the exit menu',
    );
  });

  const interfaceAt = async (percent: number) => {
    await harness.tapHud('menu.more');
    await harness.tapHud('more.settings');
    await harness.tapHud(`settings.ui_scale.${percent}`);
    await harness.waitUntil(
      async () => ((await harness.snap()).settings.uiScale === percent ? true : null),
      4_000,
      `interface at ${percent}%`,
    );
    await sleep(400);
    await harness.tapHud('sheet.settings.close');
    await sleep(300);
  };

  for (const percent of [80, 90, 100]) {
    it(`TC-22.9: at ${percent}% the minimap grows, shows the whole map and shrinks again; nothing overlaps`, async () => {
      // Arrange
      await interfaceAt(percent);
      const overlap = (a: Rect, b: Rect) =>
        a[0] < b[0] + b[2] && b[0] < a[0] + a[2] && a[1] < b[1] + b[3] && b[1] < a[1] + a[3];
      const keys = [
        'hud.attack', 'hud.skill.0', 'hud.skill.1', 'hud.skill.2', 'hud.skill.3', 'hud.cycle_target',
        'hud.skill_page', 'menu.inventory', 'menu.more', 'hud.autoplay', 'hud.mount', 'hud.jump',
        'hud.companion', 'hud.minimap', 'hud.minimap_size', 'hud.map_pill', 'hud.top_fold',
        'more.activity', 'more.mail', 'more.ranking', 'hud.joystick', 'hud.chat_pill', 'hud.hero',
      ];
      const round = (id: string) => /attack|skill|cycle|mount|jump|companion|inventory|menu\.more|autoplay/.test(id);
      const widths: number[] = [];
      for (const state of [1, 2, 0]) {
        // Act
        await harness.tapHud('hud.minimap_size');
        await harness.waitUntil(
          async () => ((await harness.snap()).minimap.state === state ? true : null),
          3_000,
          `minimap size ${state}`,
        );
        await sleep(300);

        // Assert
        const hud = await harness.hudMap();
        // Godot expands the longer axis. The shorter fit sets the pixel
        // scale on both wide phones and the square embedded test display.
        const view = await harness.renderReport();
        const px = Math.min(Number(view.viewportWidth) / 1280, Number(view.viewportHeight) / 576);
        widths.push(hud['hud.minimap'][2]);
        expect(hud['hud.minimap_size'][3] / px).toBeGreaterThanOrEqual((37.5 * percent) / 100);
        for (const [i, a] of keys.entries()) {
          for (const b of keys.slice(i + 1)) {
            expect(hud[a], a).toBeTruthy();
            const [ra, rb] = [hud[a], hud[b]];
            if (!rb) continue;
            const clear =
              round(a) && round(b)
                ? Math.hypot(ra[0] + ra[2] / 2 - rb[0] - rb[2] / 2, ra[1] + ra[3] / 2 - rb[1] - rb[3] / 2) >
                  (ra[2] + rb[2]) / 2
                : !overlap(ra, rb);
            expect(clear, `${a} and ${b} at size ${state}`).toBe(true);
          }
        }
      }
      expect(widths[0]).toBeGreaterThan(widths[2]);
    });

    it(`TC-22.16: at ${percent}% a tap and an aimed skill meet what is under the finger`, async () => {
      // Arrange
      const near = await monster(120);

      // Act, Assert: a tap
      await tapAt(await bodyOf(near));
      await harness.waitUntil(
        async () => ((await harness.snap())?.target?.id === near ? true : null),
        4_000,
        'the tapped monster is the target',
      );
      await hurt(near);

      // Act, Assert: a skill that slides from its key
      const next = await monster(160);
      swipe(await centre('hud.skill.0'), await bodyOf(next), 500);
      await hurt(next);
      await aimGone();
    });
  }

  it('TC-22.10: 系统设置 hides the minimap and its dots', async () => {
    const toggle = async (label: string) => {
      await harness.tapHud('menu.more');
      await harness.tapHud('more.settings');
      await harness.waitForHud('sheet.settings', 5_000);
      const { idx } = (await harness.snap()).settings.options.find((o: any) => o.label === label);
      await harness.tapHud(`settings.opt.${idx}`);
      await sleep(300);
      await harness.tapHud('sheet.settings.close');
      await sleep(300);
    };

    // Act
    await toggle('显示小地图');
    const hidden = await harness.hudMap();
    await toggle('显示小地图');
    await toggle('小地图NPC显示');

    // Assert
    expect(hidden['hud.minimap']).toBeUndefined();
    expect(hidden['hud.minimap_size']).toBeUndefined();
    expect(hidden['hud.map_pill']).toBeTruthy();
    expect((await harness.hudMap())['hud.minimap']).toBeTruthy();
    const { minimapNpcs } = (await harness.snap()).settings.look;
    await toggle('小地图NPC显示');
    expect((await harness.snap()).settings.look.minimapNpcs).toBe(!minimapNpcs);
  });

  it('TC-22.11: the world map opens on the map page, and typed coordinates are a place to go', async () => {
    // Arrange
    await harness.tapHud('hud.minimap');

    // Act
    await harness.tapHud('map.world_btn');
    await harness.waitForHud('map.world_canvas');
    const world = await harness.hudMap();
    await harness.tapHud('map.world_btn');
    const me = await hero();
    const [x, y] = [Math.floor(me.x / 128) + 2, Math.floor(me.y / 64)];
    await harness.fillInput('map.filter', `${x}，${y}`);
    await harness.tapHud('map.goto');

    // Assert
    expect(world['map.world_canvas']).toBeTruthy();
    expect(world['map.canvas']).toBeUndefined();
    await harness.waitUntil(
      async () => (away(await hero(), { x: x * 128, y: y * 64 }) < 70 ? true : null),
      10_000,
      `the hero walked to ${x},${y}`,
    );
  });

  it('TC-22.12: a teammate stands in the list and on the maps; a buff shows its icon', async () => {
    // Arrange
    mate = await harness.spawnPeer();
    await mate.loginExisting({ account: 'mate-account' });
    await harness.act('team_invite', MATE);
    await mate.waitUntil(
      async () => ((await mate.snap())?.prompt ? true : null),
      8_000,
      'the invitation',
    );
    await mate.act('prompt_decide', `team_invite:${HERO}`, 1);

    // Act
    await harness.waitForHud('hud.team.0', 8_000);
    await harness.tapHud('hud.skill.1'); // 青龙气, a buff on oneself

    // Assert
    const snap = await harness.waitUntil(
      async () => {
        const now = await harness.snap();
        return now.minimap.dots.some((d: any) => d.kind === 'teammate') ? now : null;
      },
      8_000,
      'the teammate on the minimap',
    );
    expect(snap.hud.team[0]).toMatchObject({ name: MATE, prof: '道', leader: false });
    expect(snap.hud.leads).toBe(true);
    await harness.waitForHud('hud.buffs', 8_000);
    await sleep(500); // the column settles
    const world = await harness.hudMap();
    const [buffs, row] = [world['hud.buffs'], world['hud.team.0']];
    expect(buffs[1] + buffs[3] <= row[1] + 1 || row[1] + row[3] <= buffs[1] + 1).toBe(true);
  });

  it('TC-22.17: a tap that closes a window or the player menu neither attacks nor lets go', async () => {
    // Arrange: the monster is the target, far enough to see a fight begin.
    const id = await monster(160);
    await harness.tapHud('hud.cycle_target');
    await harness.waitUntil(
      async () => ((await harness.snap())?.target?.id === id ? true : null),
      4_000,
      'the monster is the target',
    );
    const stood = await hero();
    const unhurt = async () => {
      const body = await lifeOf(id);
      expect((await harness.snap())?.target?.id).toBe(id);
      expect(body.hp).toBe(body.hp_max);
      expect(away(await hero(), stood)).toBeLessThan(10);
    };

    // Act, Assert: the shade beside a window, over the world
    await harness.tapHud('hud.minimap');
    await harness.waitForHud('sheet.map', 5_000);
    await sleep(300);
    const r = await harness.renderReport();
    await tapAt([r.viewportWidth / 2, r.viewportHeight - 2]);
    await harness.waitUntil(
      async () => ((await harness.hudMap())['sheet.map'] ? null : true),
      4_000,
      'the shade closes the map page',
    );
    await sleep(1_200);
    await unhurt();

    // Act, Assert: ✕ of a window
    await harness.tapHud('menu.character');
    await harness.tapHud('sheet.character.close');
    await sleep(1_200);
    await unhurt();

    // Act, Assert: the player menu, by a tap on the ground and on the monster
    for (const place of [await beside(-60, 170), await bodyOf(id)]) {
      await harness.tapHud('hud.team.0');
      await harness.waitForHud('player_menu', 4_000);
      await tapAt(place);
      await harness.waitUntil(
        async () => ((await harness.hudMap())['player_menu'] ? null : true),
        4_000,
        'the player menu closes',
      );
      await sleep(1_200);
      await unhurt();
    }
  });

  it('TC-22.14: one tap on a chest goes there and opens it', async () => {
    // Arrange
    await harness.launchApp({ clearData: true });
    await harness.loginExisting({ account: 'chest-account' });
    const keys = async () =>
      ((await harness.snap()).bag.items as any[]).find((item) => item.name === '土宝箱钥匙')?.qty ?? 0;
    const had = await keys();
    const near = async () => {
      const me = await hero();
      return (await entities())
        .filter((e) => e.name === '土宝箱' && !e.dead)
        .sort((a, b) => away(a, me) - away(b, me))[0];
    };
    const chest = await harness.waitUntil(near, 10_000, 'a 土宝箱 in view');

    // Act
    await tapAt(await bodyOf(chest.id));

    // Assert
    expect(had).toBe(2);
    await harness.waitUntil(
      async () => ((await keys()) < had ? true : null),
      12_000,
      'a key was used',
    );
  });

  it('TC-22.15: the stick or a tap on the world stops the countdown of leaving in PK mode', async () => {
    // Arrange
    await harness.launchApp({ clearData: true });
    await harness.loginExisting({ account: 'feud-account' });
    await harness.tapHud('menu.character');
    await harness.waitForHud('sheet.character', 5_000);
    await harness.tapHud('char.pk.2');
    await harness.waitForHud('prompt.confirm', 5_000);
    await harness.tapHud('prompt.confirm');
    await harness.waitUntil(
      async () => ((await hero()).pkMode === 2 ? true : null),
      5_000,
      '仇杀',
    );
    await harness.tapHud('sheet.character.close');
    await harness.tapHud('menu.more');
    await harness.tapHud('more.settings');
    await harness.tapHud('settings.logout'); // closes the window

    // Act, Assert: the stick
    await harness.swipeHud('hud.joystick', 60, 0, 500);
    await sleep(8_000);
    expect((await harness.snap()).inGame).toBe(true);

    // Act, Assert: the exit menu of the Back key, then a tap on the ground
    harness.pressBack();
    await harness.tapHud('exit.login');
    await sleep(1_000);
    await tapAt(await beside(-60, 170));
    await sleep(8_000);
    expect((await harness.snap()).inGame).toBe(true);

    // Act, Assert: nothing stops it
    harness.pressBack();
    await harness.tapHud('exit.login');
    await harness.waitUntil(
      async () => ((await harness.snap()).inGame ? null : true),
      12_000,
      'the countdown runs out',
    );
  });
});
