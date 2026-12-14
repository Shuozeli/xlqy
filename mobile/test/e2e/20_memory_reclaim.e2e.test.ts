import { afterAll, beforeAll, describe, expect, it } from 'vitest';
import { APP_ACTIVITY, APP_PKG, MobileDeviceHarness, sleep } from './harness';

// Suite 20 · pictures that are not on screen leave memory when the app goes to
// the background, and the whole view is back after the return (docs/
// mobile-redesign.md §20).

const HERO = '回收测试甲';

const SUITE_20_WORLD = {
  format: 'xlqy-test-world',
  id: 'mobile/memory-reclaim',
  random_seed: 262020,
  clock: { kind: 'system' },
  accounts: [
    {
      id: 'reclaim-account',
      password: { kind: 'test-default' },
      characters: [
        {
          id: 'reclaim-hero',
          name: HERO,
          archetype: 'fresh-character',
          profession: 'taoist',
          gender: 'male',
          level: 30,
          location: { map: '杭州城', x: 20780, y: 8944 },
        },
      ],
    },
  ],
  guilds: [],
};

describe('20 · Memory is given back in the background and the view returns', () => {
  const harness = new MobileDeviceHarness();

  beforeAll(async () => {
    await harness.start({ worldJson: SUITE_20_WORLD });
  });
  afterAll(async () => {
    await harness.stop();
  });

  /** The driver's textures for this app, in MiB. */
  const graphicsMiB = (): number => {
    const text = harness.adb('shell', 'dumpsys', 'meminfo', APP_PKG);
    return Math.round(Number(/ GL mtrack\s+(\d+)/.exec(text)?.[1] ?? 0) / 1024);
  };
  /** Every map tile in view is drawn and the hero stands on them. */
  const wholeView = async (): Promise<any> => {
    const r = await harness.renderReport();
    const tiles = r.map?.background;
    return tiles?.expected > 0 && tiles.loaded === tiles.expected && r.player?.sprite_drawn ? r : null;
  };

  it('drops what is off screen on HOME and draws the full view again on return', async () => {
    // Arrange: walk away from the first view, so its pictures are off screen.
    await harness.launchApp({ clearData: true });
    await harness.loginExisting({ account: 'reclaim-account' });
    await harness.act('guide_find', '故事老人');
    await sleep(2_000);
    await harness.swipeHud('hud.joystick', 48, 0, 6_000);
    const before = await harness.waitUntil(wholeView, 15_000, 'the view before HOME');
    const graphicsBefore = graphicsMiB();

    // Act
    harness.adb('shell', 'input', 'keyevent', 'KEYCODE_HOME');
    await sleep(4_000);
    const graphicsAway = graphicsMiB();
    harness.adb('shell', 'am', 'start', '-n', APP_ACTIVITY);
    const after = await harness.waitUntil(
      async () => ((await wholeView())?.texturesReclaimed > before.texturesReclaimed ? wholeView() : null),
      20_000,
      'the whole view after the return',
    );

    // Assert
    process.stdout.write(
      `${JSON.stringify({
        graphicsMiB: [graphicsBefore, graphicsAway, graphicsMiB()],
        textureMB: [before, after].map((r) => Math.round(r.vramBytes / 1e6)),
        reclaimed: after.texturesReclaimed - before.texturesReclaimed,
      })}\n`,
    );
    expect(after.texturesReclaimed - before.texturesReclaimed).toBeGreaterThan(20);
    expect(after.map.textures.failed).toBe(before.map.textures.failed);
    expect((await harness.snap())?.hero?.name).toBe(HERO);
  });
});
