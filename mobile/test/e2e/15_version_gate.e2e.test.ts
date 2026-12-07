import { afterAll, beforeAll, describe, expect, it } from 'vitest';
import { MobileDeviceHarness, sleep } from './harness';

// The APK is complete (docs/mobile-redesign.md §0): the app downloads nothing
// and its only connection is the game WebSocket. An outdated client is
// blocked before the login screen and told to install the new APK; there is
// no in-app update. The pre-login probe is an empty-token Resume, so it never
// logs in or creates an account.
describe('15 · Pre-login version gate (complete APK, no in-app update)', () => {
  const harness = new MobileDeviceHarness();

  beforeAll(async () => {
    await harness.start({
      recordSlug: 'e2e_15_version_gate',
      worldJson: {
        format: 'xlqy-test-world',
        id: 'mobile/version-gate',
        random_seed: 261205,
        clock: { kind: 'system' },
        accounts: [
          {
            id: 'gate01',
            password: { kind: 'test-default' },
            characters: [
              {
                id: 'gate-hero',
                name: '门禁侠客',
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
  }, 120_000);

  afterAll(async () => {
    await harness.stop();
  }, 60_000);

  it('TC-15.1: an outdated client never shows the login screen', async () => {
    // Arrange: probe as LOGIN_VERSION 1.
    await harness.launchApp({
      clearData: true,
      skipWaitLogin: true,
      intentExtras: { probe_version: '1' },
    });

    // Act
    let sawAnyLoginElement = false;
    const outdated = await harness.waitUntil(
      async () => {
        const check = await harness.eval<{
          hasLoginPanel: boolean;
          hasLoginAccount: boolean;
          hasOutdatedPanel: boolean;
          reasonText: string;
        }>(`(() => ({
          hasLoginPanel: Boolean(document.querySelector('[data-hud-id="login.panel"]')),
          hasLoginAccount: Boolean(document.querySelector('[data-hud-id="login.account"]')),
          hasOutdatedPanel: Boolean(document.querySelector('[data-hud-id="version.outdated_panel"]')),
          reasonText: document.querySelector('[data-hud-id="version.reason"]')?.textContent || '',
        }))()`);
        if (check.hasLoginPanel || check.hasLoginAccount) sawAnyLoginElement = true;
        return check.hasOutdatedPanel ? check : null;
      },
      10_000,
      'outdated version gate panel',
      60,
    );
    await sleep(600);
    const loginAfterSettle = await harness.eval<boolean>(
      `Boolean(document.querySelector('[data-hud-id="login.panel"]') || document.querySelector('[data-hud-id="login.submit"]'))`,
    );

    // Assert
    expect(sawAnyLoginElement).toBe(false);
    expect(loginAfterSettle).toBe(false);
    expect(outdated.reasonText).toContain('过期');
  });

  it('TC-15.2: the outdated screen points to the new APK and offers no download', async () => {
    // Arrange
    await harness.launchApp({
      clearData: false,
      skipWaitLogin: true,
      intentExtras: { probe_version: '1' },
    });
    await harness.waitForHud('version.outdated_panel', 10_000);

    // Act: HUD texts are exported once the panel has settled.
    const screen = await harness.waitUntil(
      async () => {
        const s = await harness.eval<{ howTo: string; recheck: boolean; updateNow: boolean }>(`(() => ({
          howTo: document.querySelector('[data-hud-id="version.how_to_update"]')?.textContent || '',
          recheck: Boolean(document.querySelector('[data-hud-id="version.recheck"]')),
          updateNow: Boolean(document.querySelector('[data-hud-id="version.update_now"]')),
        }))()`);
        return s.howTo ? s : null;
      },
      10_000,
      'outdated screen text',
      60,
    );

    // Assert
    expect(screen.howTo).toContain('QQ 群');
    expect(screen.recheck).toBe(true);
    expect(screen.updateNow).toBe(false);
  });

  it('TC-15.3: a current client passes the gate and logs in normally', async () => {
    // Arrange
    await harness.launchApp({ clearData: true, skipWaitLogin: true });
    await harness.waitForHud('login.panel', 10_000);

    // Act
    await harness.fillInput('login.account', 'gate01');
    await harness.fillInput('login.password', 'pass1234');
    await sleep(150);
    await harness.tapHud('login.submit');
    await harness.waitForHud('select.enter', 10_000);
    await harness.tapHud('select.enter');
    const entered = await harness.waitUntil(
      async () => {
        const s = await harness.snap();
        return s?.inGame && s?.hero?.map === '杭州城' ? true : null;
      },
      15_000,
      'enter 杭州城 after the gate',
    );

    // Assert
    expect(entered).toBe(true);
  });
});
