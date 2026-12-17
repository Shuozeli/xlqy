import { execFileSync } from 'node:child_process';
import { mkdirSync, writeFileSync } from 'node:fs';
import path from 'node:path';
import { afterAll, beforeAll, describe, expect, it } from 'vitest';
import { APP_PKG, MobileDeviceHarness, sleep } from './harness';

// Suite 17 · the phone's wider world view (PHONE_WORLD_SCALE), tap picking at
// several zooms, the round skill wheel with cooldown sweeps, and the 自定义按键
// 布局 editor (drag, save to the device, restore after a restart, defaults).
//
// Set XLQY_E2E_SHOTS=<dir> to also save before/after screenshots there.

const HERO = '视野轮盘甲';

const SUITE_17_WORLD = {
  format: 'xlqy-test-world',
  id: 'mobile/world-zoom-skill-wheel-layout',
  random_seed: 261717,
  clock: { kind: 'system' },
  accounts: [
    {
      id: 'wheel-account',
      password: { kind: 'test-default' },
      characters: [
        {
          id: 'wheel-hero',
          name: HERO,
          archetype: 'fresh-character',
          profession: 'taoist',
          gender: 'male',
          level: 30,
          ascension: 0,
          attributes: {
            strength: 40,
            celerity: 80,
            body: 400,
            soul: 120,
            base_points: 0,
            fight_points: 0,
            life_skill_points: 0,
          },
          pools: { life: 400, thew: 200, mana: 400 },
          currencies: { gold: 1000 },
          location: { map: '杭州城', x: 7200, y: 5488 },
          bag: [{ slot: 0, item: '金创药', quantity: 5 }],
          skills: [
            { skill: '道家/剑术/001', level: 1 },
            { skill: '道家/符术/001', level: 1 },
            { skill: '道家/剑术/003', level: 1 },
            { skill: '道家/咒术/001', level: 1 },
          ],
          quick_skills: [
            { slot: 0, skill: '道家/剑术/001' },
            { slot: 1, skill: '道家/符术/001' },
            { slot: 2, skill: '道家/剑术/003' },
            { slot: 3, skill: '道家/咒术/001' },
          ],
        },
      ],
    },
  ],
  guilds: [],
};

type Rect = [number, number, number, number];
const center = (r: Rect): [number, number] => [r[0] + r[2] / 2, r[1] + r[3] / 2];

describe('17 · Wider world view, tap picking at every zoom, round skill wheel and the HUD layout editor', () => {
  const harness = new MobileDeviceHarness();
  const shotDir = process.env.XLQY_E2E_SHOTS || '';

  function shot(name: string): void {
    if (!shotDir) return;
    mkdirSync(shotDir, { recursive: true });
    const png = execFileSync(harness.adbBin, ['-s', harness.serial, 'exec-out', 'screencap', '-p'], {
      maxBuffer: 64 * 1024 * 1024,
    });
    writeFileSync(path.join(shotDir, `${name}.png`), png);
  }

  async function enterGame(): Promise<void> {
    await harness.fillInput('login.account', 'wheel-account');
    await harness.fillInput('login.password', 'pass1234');
    await harness.tapHud('login.submit');
    await harness.waitForHud('select.panel', 12_000);
    await harness.tapHud('select.slot.0');
    await sleep(100);
    await harness.tapHud('select.enter');
    await harness.waitUntil(
      async () => {
        const [st, r] = await Promise.all([harness.snap(), harness.renderReport()]);
        return st?.inGame && st?.hero?.name === HERO && r.map?.background?.ready && r.player?.sprite_drawn
          ? true
          : null;
      },
      15_000,
      `entered game as ${HERO}`,
    );
  }

  /**
   * Spawn two 赤血蝶 in a row (the debug spawner lays `count` actors out in
   * rows of 8, 112 px apart, starting 392 px left of `x`), the first about
   * `dx` east of the hero. Returns their ids, west to east.
   */
  async function spawnPair(dx: number): Promise<[string, string]> {
    const hero = (await harness.snap()).hero;
    await harness.debugSimPost(
      `/debug/simulation/combat/showcase?map=${encodeURIComponent(hero.map)}&name=${encodeURIComponent('赤血蝶')}&x=${hero.x + 392 + dx}&y=${hero.y}&count=2&reset=true`,
    );
    return harness.waitUntil(
      async () => {
        const ents = ((await harness.renderReport()).entities ?? [])
          .filter((e: any) => e.name === '赤血蝶' && !e.dead)
          .sort((a: any, b: any) => a.x - b.x);
        return ents.length === 2 ? ([String(ents[0].id), String(ents[1].id)] as [string, string]) : null;
      },
      6_000,
      'two 赤血蝶 spawned beside the hero',
    );
  }

  async function tapSelects(id: string, what: string): Promise<void> {
    await tapEntity(id);
    await harness.waitUntil(
      async () => ((await harness.snap())?.target?.id === id ? true : null),
      4_000,
      what,
    );
  }

  /** Tap the drawn position of entity `id` (canvas → device pixels). */
  async function tapEntity(id: string): Promise<void> {
    const r = await harness.renderReport();
    const ent = (r.entities ?? []).find((e: any) => e.id === id);
    expect(ent, `entity ${id} in the render report`).toBeTruthy();
    const k = Number(r.viewportWidth) / Number(r.canvasWidth);
    // Aim at the body, a little above the feet anchor.
    const x = Math.round(Number(ent.view_x) * k);
    const y = Math.round((Number(ent.view_y) - 30 * Number(r.camera.scale)) * k);
    harness.adb('shell', 'input', 'swipe', String(x), String(y), String(x), String(y), '35');
  }

  async function setZoom(pct: number): Promise<void> {
    await harness.act('set_zoom', '', pct);
    await harness.waitUntil(
      async () => {
        const z = Number((await harness.renderReport()).camera?.world_zoom ?? 0);
        return Math.abs(z - pct / 100) < 0.02 ? true : null;
      },
      4_000,
      `world zoom ${pct}%`,
    );
  }

  async function openSettings(): Promise<void> {
    await harness.tapHud('menu.more');
    await harness.tapHud('more.settings');
    await harness.waitForHud('sheet.settings', 5_000);
  }

  function savedLayout(): string {
    try {
      return harness.adb('shell', 'run-as', APP_PKG, 'cat', 'files/hud_layout.cfg');
    } catch {
      return '';
    }
  }

  beforeAll(async () => {
    await harness.start({ worldJson: SUITE_17_WORLD, recordSlug: 'e2e_17_world_zoom_skill_wheel' });
  });

  afterAll(async () => {
    await harness.stop();
  });

  it('TC-17.1..17.4: draws the world a quarter smaller, picks targets under the finger at 50/70/100%, and shows round keys with a cooldown sweep', async () => {
    // Arrange
    await harness.launchApp({ clearData: true });
    await enterGame();
    await setZoom(70);
    await spawnPair(200);
    await sleep(600);

    // TC-17.1: same spot, same HUD state as the old build, for the comparison.
    await harness.tapHud('hud.cycle_target');
    await harness.waitUntil(
      async () => (String((await harness.snap())?.target?.id ?? '') !== '' ? true : null),
      5_000,
      'locked onto a 赤血蝶',
    );
    await harness.tapHud('hud.skill.2'); // F3 青龙气: a self buff with a 30 s cooldown
    await harness.waitUntil(
      async () => (Number((await harness.snap())?.quickSkills?.[2]?.cd ?? 0) > 0 ? true : null),
      6_000,
      'F3 青龙气 is cooling down',
    );
    await sleep(2_500);
    shot('combat-zoom70');

    // TC-17.2: the phone scale and the 70% zoom multiply into the drawn scale.
    const r = await harness.renderReport();
    const base = Math.max(r.canvasWidth / 800, r.canvasHeight / 600);
    expect(r.camera.phone_world_scale).toBeCloseTo(0.75, 3);
    expect(r.camera.scale).toBeCloseTo(base * 0.75 * 0.7, 3);
    const visibleW = r.camera.world_viewport.max_x - r.camera.world_viewport.min_x;
    expect(visibleW).toBeCloseTo(r.canvasWidth / r.camera.scale, 0);

    // TC-17.3: a tap on a drawn monster picks that one at 50%, 100% and 70%;
    // the two stand 112 world pixels apart, so each tap must hit the right one.
    // A tap also starts the fight: every zoom gets two living ones.
    for (const pct of [50, 100, 70]) {
      await setZoom(pct);
      const [near, far] = await spawnPair(200);
      await sleep(300);
      await tapSelects(near, `tap on the nearer 赤血蝶 selects it at ${pct}%`);
      await tapSelects(far, `tap on the farther 赤血蝶 selects it at ${pct}%`);
    }

    // TC-17.4: round keys on an arc around the big 攻击 key.
    const hud = await harness.hudMap();
    const atk = hud['hud.attack'];
    const [ax, ay] = center(atk);
    expect(Math.abs(atk[2] - atk[3])).toBeLessThan(3);
    const dists = [0, 1, 2, 3].map((i) => {
      const s = hud[`hud.skill.${i}`];
      expect(Math.abs(s[2] - s[3])).toBeLessThan(3);
      expect(s[2]).toBeLessThan(atk[2]);
      const [sx, sy] = center(s);
      expect(sx < ax || sy < ay).toBe(true); // left of or above the 攻击 key
      return Math.hypot(sx - ax, sy - ay);
    });
    expect(Math.max(...dists) - Math.min(...dists)).toBeLessThan(6);
    // Round keys overlap neither each other nor the chat pill / joystick, and
    // all stay on screen.
    const rr = await harness.renderReport();
    const keys = ['hud.attack', 'hud.skill.0', 'hud.skill.1', 'hud.skill.2', 'hud.skill.3', 'hud.cycle_target', 'hud.skill_page', 'menu.inventory', 'menu.more', 'hud.autoplay', 'hud.mount', 'hud.item.0'].filter(
      (k) => k !== 'hud.item.0' || hud[k],
    );
    const circle = (id: string) => {
      const r = hud[id];
      return { c: center(r), rad: Math.min(r[2], r[3]) / 2, r };
    };
    for (const id of keys) {
      const r = hud[id];
      expect(r, id).toBeTruthy();
      expect(r[0]).toBeGreaterThanOrEqual(0);
      expect(r[1]).toBeGreaterThanOrEqual(0);
      expect(r[0] + r[2]).toBeLessThanOrEqual(Number(rr.viewportWidth) + 1);
      expect(r[1] + r[3]).toBeLessThanOrEqual(Number(rr.viewportHeight) + 1);
    }
    const round = keys.filter((k) => k !== 'hud.item.0');
    for (let i = 0; i < round.length; i++) {
      for (let j = i + 1; j < round.length; j++) {
        const a = circle(round[i]);
        const b = circle(round[j]);
        expect(Math.hypot(a.c[0] - b.c[0], a.c[1] - b.c[1]), `${round[i]} vs ${round[j]}`).toBeGreaterThan(a.rad + b.rad);
      }
    }
    const overlaps = (a: Rect, b: Rect) =>
      a[0] < b[0] + b[2] && b[0] < a[0] + a[2] && a[1] < b[1] + b[3] && b[1] < a[1] + a[3];
    for (const id of keys) {
      for (const other of ['hud.chat_pill', 'hud.joystick', 'hud.minimap'].filter((o) => hud[o])) {
        expect(overlaps(hud[id], hud[other]), `${id} vs ${other}`).toBe(false);
      }
    }
    if (hud['hud.item.0']) {
      for (const id of round) {
        expect(overlaps(hud[id], hud['hud.item.0']), `${id} vs hud.item.0`).toBe(false);
      }
    }
    expect(Number((await harness.snap()).quickSkills[2].cdMax)).toBeGreaterThanOrEqual(30);
  });

  it('TC-17.5..17.8: drags 攻击 in the layout editor, keeps it after a restart, Back cancels, and 恢复默认 puts it back', async () => {
    // Arrange
    const home = (await harness.hudMap())['hud.attack'];

    // TC-17.5: drag in the editor and save.
    await openSettings();
    await harness.tapHud('settings.hud_layout.edit');
    await harness.waitForHud('hud.layout_editor', 5_000);
    const [x0, y0] = center(home).map(Math.round);
    const dx = -420;
    const dy = -160;
    harness.adb('shell', 'input', 'swipe', String(x0), String(y0), String(x0 + dx), String(y0 + dy), '700');
    await sleep(400);
    shot('layout-editor');
    await harness.tapHud('hud.layout.save');
    await harness.waitUntil(
      async () => (!(await harness.hudMap())['hud.layout_editor'] ? true : null),
      4_000,
      'editor closed',
    );
    const moved = (await harness.hudMap())['hud.attack'];
    expect(moved[0] - home[0]).toBeCloseTo(dx, -1.5);
    expect(moved[1] - home[1]).toBeCloseTo(dy, -1.5);
    expect(savedLayout()).toContain('attack');
    shot('layout-saved');

    // TC-17.6: the saved place survives a restart.
    await harness.launchApp();
    await enterGame();
    await sleep(500);
    const restored = (await harness.hudMap())['hud.attack'];
    expect(Math.abs(restored[0] - moved[0])).toBeLessThan(3);
    expect(Math.abs(restored[1] - moved[1])).toBeLessThan(3);

    // TC-17.7: Back leaves the editor without keeping the drag.
    await openSettings();
    await harness.tapHud('settings.hud_layout.edit');
    await harness.waitForHud('hud.layout_editor', 5_000);
    const [x1, y1] = center(restored).map(Math.round);
    harness.adb('shell', 'input', 'swipe', String(x1), String(y1), String(x1 + 200), String(y1 + 60), '500');
    await sleep(300);
    harness.pressBack();
    await harness.waitUntil(
      async () => (!(await harness.hudMap())['hud.layout_editor'] ? true : null),
      4_000,
      'Back closed the editor',
    );
    const afterBack = (await harness.hudMap())['hud.attack'];
    expect(Math.abs(afterBack[0] - moved[0])).toBeLessThan(3);

    // TC-17.8: 恢复默认布局 returns 攻击 home and forgets the file.
    await openSettings();
    await harness.tapHud('settings.hud_layout.reset');
    await harness.tapHud('sheet.settings.close');
    await sleep(300);
    const back = (await harness.hudMap())['hud.attack'];
    expect(Math.abs(back[0] - home[0])).toBeLessThan(3);
    expect(Math.abs(back[1] - home[1])).toBeLessThan(3);
    expect(savedLayout()).not.toContain('attack');
  });
});
