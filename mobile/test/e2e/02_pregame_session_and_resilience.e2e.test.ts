import { afterAll, beforeAll, describe, expect, it } from 'vitest';
import { MobileDeviceHarness, sleep } from './harness';

describe('02 · Pre-Game Lifecycle, Auto-Resume, Server Reconnect & Duplicate-Login Kick', () => {
  const harness = new MobileDeviceHarness();

  beforeAll(async () => {
    await harness.start({ recordSlug: 'e2e_02_pregame_session_resilience' });
  });

  afterAll(async () => {
    await harness.stop();
  });

  it('TC-02.1..02.11: validates credentials, cycles all 6 hero archetypes, manages multi-char select/delete, auto-resumes login, reconnects, and handles S2cKick', async () => {
    await harness.launchApp({ clearData: true });

    // 下次自动登录 is on until the player turns it off, as on the desktop.
    expect((await harness.snap()).session.rememberLogin).toBe(true);

    // TC-02.1: Empty login validation
    await sleep(250);
    await harness.tapHud('login.submit');
    const emptyStatus = await harness.waitUntil(
      async () => {
        const s = await harness.snap();
        if ((s?.session?.status || '').length > 0) return s.session.status as string;
        await harness.tapHud('login.submit');
        return null;
      },
      5_000,
      'empty login status',
      450,
    );
    expect(emptyStatus.length).toBeGreaterThan(0);

    // TC-02.2: Clear button empties inputs
    await harness.fillInput('login.account', 'tempuser');
    await harness.fillInput('login.password', 'temppass');
    await sleep(100);
    await harness.tapHud('login.clear');
    await harness.waitUntil(
      async () => ((await harness.snap())?.session?.account === '' ? true : null),
      4_000,
      'cleared credentials',
    );

    // TC-02.3: Register fresh account
    const acct = `ses${Date.now() % 1_000_000}`;
    await harness.tapHud('login.register');
    await harness.waitForHud('register.qq', 5_000);
    await harness.tapHud('register.submit');
    await harness.waitUntil(
      async () => ((await harness.snap())?.session?.register?.note?.includes('3–30') ? true : null),
      4_000,
      'an empty form is refused',
    );
    harness.pressBack();
    await harness.waitForHud('login.submit', 5_000);
    await harness.registerAccount(acct, 'pass1234');
    await harness.tapHud('login.submit');

    await harness.waitUntil(
      async () => {
        const scr = (await harness.snap())?.session?.screen;
        return scr === 'select' || scr === 'create' ? scr : null;
      },
      12_000,
      'post-register screen',
    );
    if ((await harness.snap())?.session?.screen === 'select') {
      await harness.tapHud('select.create');
    }
    await harness.waitForHud('create.sect_panel', 8_000);

    // TC-02.4: Cycle ALL 6 sect × gender archetypes and verify live hero sprite
    for (const [sect, female, expectedKey] of [
      ['warrior', false, 'warrior-male'],
      ['warrior', true, 'warrior-female'],
      ['mage', false, 'mage-male'],
      ['mage', true, 'mage-female'],
      ['taoist', false, 'taoist-male'],
      ['taoist', true, 'taoist-female'],
    ] as const) {
      await harness.tapHud(`create.sect.${sect}`);
      await sleep(100);
      await harness.tapHud(female ? 'create.gender.female' : 'create.gender.male');
      await harness.waitUntil(
        async () => {
          const s = await harness.snap();
          const imgOk = await harness.eval<boolean>(
            `Boolean(document.querySelector('.xm-hero-sprite')?.complete && document.querySelector('.xm-hero-sprite')?.naturalWidth > 0)`,
          );
          return s?.session?.archetype === expectedKey && imgOk;
        },
        8_000,
        `hero sprite ready for ${expectedKey}`,
      );
      await harness.tapHud('pregame.hero_replay');
    }

    // TC-02.5: Roll poetic name & create character #1
    await harness.tapHud('create.random_name');
    const char1Name = await harness.waitUntil(
      async () => {
        const n = (await harness.snap())?.session?.newCharacterName;
        return n && n.length >= 2 ? (n as string) : null;
      },
      4_000,
      'rolled poetic name',
    );
    await harness.tapHud('create.submit');

    await harness.waitUntil(
      async () => {
        const scr = (await harness.snap())?.session?.screen;
        return scr === 'select' || scr === 'game' ? scr : null;
      },
      15_000,
      'post-create char 1',
    );
    if ((await harness.snap())?.session?.screen === 'game') {
      await harness.tapHud('menu.more');
      await harness.tapHud('more.settings');
      await harness.tapHud('settings.logout');
      await harness.waitForHud('login.panel', 10_000);

      // Wrong password rejection check (TC-02.1)
      await harness.fillInput('login.account', acct);
      await harness.fillInput('login.password', 'wrongpass99');
      await harness.tapHud('login.submit');
      await harness.waitUntil(
        async () => {
          const st = await harness.snap();
          return st?.session?.screen === 'login' && (st?.session?.status || '').length > 0
            ? true
            : null;
        },
        6_000,
        'wrong password rejected',
      );

      await harness.fillInput('login.password', 'pass1234');
      await harness.tapHud('login.submit');
    }

    await harness.waitForHud('select.panel', 12_000);
    expect((await harness.snap()).session.characters[0].name).toBe(char1Name);

    // TC-02.6: Create 2nd character & switch slots
    await harness.tapHud('select.create');
    await harness.waitForHud('create.sect_panel', 8_000);
    await harness.tapHud('create.sect.warrior');
    await harness.tapHud('create.gender.male');
    const char2Name = `刚猛僧${Date.now() % 1000}`;
    await harness.fillInput('create.name', char2Name);
    await sleep(100);
    await harness.tapHud('create.submit');

    await harness.waitUntil(
      async () => {
        const scr = (await harness.snap())?.session?.screen;
        return scr === 'select' || scr === 'game' ? scr : null;
      },
      15_000,
      'char 2 created',
    );
    if ((await harness.snap())?.session?.screen === 'game') {
      await harness.act('logout', 'login');
      await harness.waitForHud('login.panel', 10_000);
      await harness.fillInput('login.account', acct);
      await harness.fillInput('login.password', 'pass1234');
      await harness.tapHud('login.submit');
      await harness.waitForHud('select.panel', 12_000);
    }

    const charsSnap = (await harness.snap()).session.characters as Array<{ name: string }>;
    expect(charsSnap.length).toBe(2);
    await harness.tapHud('select.slot.0');
    await harness.waitUntil(async () => (await harness.snap())?.session?.selected === 0, 4_000);
    await harness.tapHud('select.slot.1');
    await harness.waitUntil(async () => (await harness.snap())?.session?.selected === 1, 4_000);

    const char2Slot = charsSnap.findIndex((c) => c.name === char2Name);
    expect(char2Slot).toBeGreaterThanOrEqual(0);
    await harness.tapHud(`select.slot.${char2Slot}`);
    await harness.waitUntil(
      async () => (await harness.snap())?.session?.selected === char2Slot,
      4_000,
      'char2 slot selected',
    );

    // TC-02.7: Delete safety: mismatch rejected -> cancel -> exact match deletes char #2!
    await harness.tapHud('select.delete');
    await harness.waitForHud('delete.modal', 5_000);
    await harness.fillInput('delete.input', '不匹配名字');
    await harness.tapHud('delete.confirm');
    await harness.waitUntil(async () => (await harness.snap())?.session?.deletePrompt === null, 4_000);
    expect((await harness.snap()).session.characters.length).toBe(2);

    await harness.tapHud('select.delete');
    await harness.waitForHud('delete.modal', 5_000);
    await harness.tapHud('delete.cancel');
    await harness.waitUntil(async () => (await harness.snap())?.session?.deletePrompt === null, 4_000);

    await harness.tapHud('select.delete');
    await harness.waitForHud('delete.modal', 5_000);
    await harness.fillInput('delete.input', char2Name);
    await sleep(100);
    await harness.tapHud('delete.confirm');
    await harness.waitUntil(
      async () => ((await harness.snap())?.session?.characters?.length === 1 ? true : null),
      8_000,
      'exact name soft-deleted char 2',
    );

    // TC-02.8: Enable Remember Account + Remember Login -> Enter -> Cold restart App -> Auto-resume!
    await harness.tapHud('select.back');
    await harness.waitForHud('login.panel', 8_000);
    await harness.loginExisting({
      account: acct,
      password: 'pass1234',
      rememberAccount: true,
      rememberLogin: true,
    });
    await sleep(700); // allow ResumeToken to persist in WebView localStorage

    await harness.launchApp({ clearData: false, skipWaitLogin: true });
    await harness.waitUntil(
      async () => {
        const st = await harness.snap();
        return st?.inGame && st?.hero?.name === char1Name ? true : null;
      },
      20_000,
      'auto-resumed directly into world via Remember Login ResumeToken',
    );

    // TC-02.9: Server restart in-place -> automatic reconnect!
    await harness.restartServerInPlace();
    await harness.waitUntil(
      async () => {
        const st = await harness.snap();
        return st?.inGame && st?.conn === 'live' && !st?.reconnectMsg ? true : null;
      },
      20_000,
      'automatic reconnect after server restart',
    );

    // TC-02.10: Duplicate login from a second client triggers S2cKick -> returns to Login without loop!
    const peer = await harness.spawnPeer();
    await peer.loginExisting({ account: acct, password: 'pass1234' });
    await harness.waitUntil(
      async () => {
        const st = await harness.snap();
        return !st?.inGame && st?.session?.screen === 'login' ? true : null;
      },
      12_000,
      'kicked back to Login on duplicate account login',
    );
    await sleep(1_200);
    expect((await harness.snap()).session.screen).toBe('login');
    peer.close();

    // TC-02.11: Re-login and clean logout via Settings sheet
    await harness.loginExisting({ account: acct, password: 'pass1234' });
    await harness.tapHud('menu.more');
    await harness.tapHud('more.settings');
    await harness.tapHud('settings.logout');
    await harness.waitForHud('login.panel', 10_000);

    harness.assertNoJsExceptions();
  });
});
