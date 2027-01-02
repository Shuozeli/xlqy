import { afterAll, beforeAll, describe, expect, it } from 'vitest';
import { ANDROID_SHELL } from '../../scripts/pack-apk.mjs';
import { APP_PKG, HEADLESS, MobileDeviceHarness } from './harness';
import { LogicMirror } from './logic_mirror';

// Logic updates (docs/mobile-redesign.md §13): the APK keeps its assets, and
// the game logic (Rust library + scripts) updates from the signed `android`
// channel without a new APK. The E2E APK ships logic build 1 and trusts the
// test root key; this suite publishes builds to a local mirror.
// Never without a phone: it needs the APK, and building the bundle stops the
// adb server of the whole machine.
describe.skipIf(HEADLESS)('16 · Logic update without a new APK', () => {
  const harness = new MobileDeviceHarness();
  let mirror: LogicMirror;

  beforeAll(async () => {
    // Mirror first: its bundle build restarts adb (see logic_mirror.ts),
    // which would cut the screen recording `harness.start` begins.
    mirror = await LogicMirror.start(harness);
    await harness.start({
      recordSlug: 'e2e_16_logic_update',
      worldJson: {
        format: 'xlqy-test-world',
        id: 'mobile/logic-update',
        random_seed: 261207,
        clock: { kind: 'system' },
        accounts: [
          {
            id: 'logic01',
            password: { kind: 'test-default' },
            characters: [
              {
                id: 'logic-hero',
                name: '更新侠客',
                archetype: 'fresh-character',
                profession: 'buddhist',
                gender: 'male',
                level: 35,
                ascension: 0,
                currencies: { gold: 50000 },
                location: { map: '杭州城', x: 16605, y: 6309 },
              },
            ],
          },
        ],
      },
    });
  }, 240_000);

  afterAll(async () => {
    await mirror?.stop();
    await harness.stop();
  }, 60_000);

  /** `/health` once the app answers with `want`, across its own restarts. */
  async function waitForLogic(want: (h: any) => boolean, what: string, timeoutMs = 90_000): Promise<any> {
    return harness.waitUntil(
      async () => {
        try {
          const h = await harness.health();
          return h?.ok && h?.ready && want(h) ? h : null;
        } catch {
          return null; // restarting
        }
      },
      timeoutMs,
      what,
      500,
    );
  }

  it('TC-16.1: a newer logic build installs, restarts the app and plays', async () => {
    // Arrange: the APK runs build 1; the channel offers build 2.
    mirror.publish(2);

    // Act
    await harness.launchApp({ clearData: true, skipWaitLogin: true });
    const health = await waitForLogic((h) => h.logicSeq === 2 && h.logicUpdate === 'latest', 'logic build 2 running');
    await harness.waitForHud('login.panel', 20_000);
    await harness.fillInput('login.account', 'logic01');
    await harness.fillInput('login.password', 'pass1234');
    // 下次自动登录 off: the next start waits at the login page. The page is drawn
    // anew when the update check ends, which can swallow a tap.
    await harness.waitUntil(
      async () => {
        if ((await harness.snap()).session.rememberLogin === false) return true;
        await harness.tapHud('login.remember_login');
        return null;
      },
      8_000,
      '下次自动登录 off',
      600,
    );
    await harness.tapHud('login.submit');
    await harness.waitForHud('select.enter', 15_000);
    await harness.tapHud('select.enter');
    const entered = await harness.waitUntil(
      async () => {
        const s = await harness.snap();
        return s?.inGame && s?.hero?.map === '杭州城' ? true : null;
      },
      20_000,
      'enter 杭州城 on logic build 2',
    );

    // Assert
    expect(health.logicSeq).toBe(2);
    expect(entered).toBe(true);
    expect(mirror.bootRecord()).toMatch(/seq=2\b[\s\S]*attempts=0/);
  });

  it('TC-16.2: a build that cannot load falls back to the last good build', async () => {
    // Arrange: build 3's library is not a shared library.
    mirror.publish(3, { broken: true });

    // Act: build 2 installs 3 and restarts; Boot marks 3 bad and restarts on 2.
    await harness.launchApp({ clearData: false, skipWaitLogin: true });
    const record = await harness.waitUntil(
      async () => {
        const text = mirror.bootRecord();
        return /bad=\[3\]/.test(text) ? text : null;
      },
      90_000,
      'build 3 marked bad',
      500,
    );
    const settled = await waitForLogic(
      (h) => h.logicSeq === 2 && h.logicUpdate === 'rolled_back',
      'build 2 running, build 3 skipped',
    );
    await harness.waitForHud('login.panel', 20_000);

    // Assert
    expect(record).toMatch(/seq=2\b/);
    expect(settled.logicSeq).toBe(2);
    expect(mirror.bootRecord()).toMatch(/bad=\[3\]/);
  });

  it('TC-16.3: a build for a newer app package is left alone', async () => {
    // Arrange: build 4 needs a shell this APK does not have, as 3.0 logic does for 2.0 apps.
    mirror.publish(4, { minShell: ANDROID_SHELL + 1 });

    // Act
    await harness.launchApp({ clearData: false, skipWaitLogin: true });
    const settled = await waitForLogic((h) => h.logicUpdate === 'apk_too_old', 'build 4 refused');

    // Assert
    expect(settled.logicSeq).toBe(2);
    expect(mirror.bootRecord()).toMatch(/seq=2\b/);
  });

  it('TC-16.4: an update older than the app package is not started again', async () => {
    // Arrange: a new APK installed over an app whose last update is not newer
    // than the APK's own logic (build 1). This one could not even load.
    harness.adb('shell', 'am', 'force-stop', APP_PKG);
    mirror.inAppFiles('mv logic/versions/2 logic/versions/1');
    // The installer leaves its files read-only.
    mirror.inAppFiles('rm -f logic/versions/1/libxlqy_godot.so && echo broken > logic/versions/1/libxlqy_godot.so');
    mirror.inAppFiles("printf '[logic]\\nseq=1\\nfallback=1\\nbad=[]\\nattempts=0\\n' > logic/state/boot.cfg");

    // Act
    await harness.launchApp({ clearData: false, skipWaitLogin: true });
    await waitForLogic((h) => h.logicSeq === 1 && h.logicUpdate !== 'checking', 'the APK logic running');
    const record = mirror.bootRecord();

    // Assert: forgotten, not tried and marked bad.
    expect(record).toMatch(/seq=0\b[\s\S]*fallback=0\b/);
    expect(record).toMatch(/bad=\[\]/);
  });

  it('TC-16.5: the next update installs as usual after that', async () => {
    // Arrange
    mirror.publish(5);

    // Act
    await harness.launchApp({ clearData: false, skipWaitLogin: true });
    const health = await waitForLogic((h) => h.logicSeq === 5 && h.logicUpdate === 'latest', 'logic build 5 running');

    // Assert: nothing goes back to the forgotten update.
    expect(health.logicSeq).toBe(5);
    expect(mirror.bootRecord()).toMatch(/seq=5\b[\s\S]*fallback=0\b/);
  });

  it('TC-16.6: an outdated client retries a failed update in place', async () => {
    // Arrange: the server rejects the protocol while the test mirror is down.
    mirror.takeOffline();
    await harness.launchApp({ clearData: false, skipWaitLogin: true, intentExtras: { probe_version: '1' } });
    await harness.waitForHud('version.outdated_panel', 15_000);
    await waitForLogic((h) => h.logicUpdate === 'failed', 'mirror unavailable');
    const reason = await harness.waitUntil(async () => {
      const text = await harness.eval<string>(
        `document.querySelector('[data-hud-id="version.how_to_update"]')?.textContent || ''`,
      );
      return text.includes('网络') ? text : null;
    }, 5_000, 'network failure and retry instructions', 100);
    expect(reason).not.toContain('http://');

    // Act: only tap recheck. The installer owns the restart.
    mirror.publish(6);
    await harness.tapHud('version.recheck');

    // Assert
    await waitForLogic((h) => h.logicSeq === 6 && h.logicUpdate === 'latest', 'logic build 6 after retry');
    expect(mirror.bootRecord()).toMatch(/seq=6\b/);
  });
});
