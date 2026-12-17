import { afterAll, beforeAll, describe, expect, it } from 'vitest';
import { MobileDeviceHarness, sleep } from './harness';

// 单机版 (docs/mobile-redesign.md §15): the game server runs inside the app.
// No host game server and no reversed port: the only server the app can
// reach is its own.
describe('18 · 单机版: embedded server, first-start data unpack, save across restarts, no network', () => {
  const harness = new MobileDeviceHarness();
  const account = `solo${Date.now() % 1_000_000}`;
  const charName = '单机侠客';
  const metrics: Record<string, unknown> = {};

  /** The app's own process: memory (PSS) and CPU over a few seconds. */
  const sampleProcess = async (label: string): Promise<void> => {
    const pid = harness.adb('shell', 'pidof', 'com.xlqy.mobile.v2e2e').split(/\s+/)[0];
    const meminfo = harness.adb('shell', 'dumpsys', 'meminfo', pid);
    const totalPss = /TOTAL PSS:\s+(\d+)/.exec(meminfo)?.[1] ?? /TOTAL\s+(\d+)/.exec(meminfo)?.[1];
    // CPU ticks of the whole app and of the embedded server's threads
    // (`xlqy-solo-*`), from every thread's /proc stat.
    const stat = () => {
      const out = harness.adb(
        'shell',
        // Threads come and go between the glob and the read: never fail on one.
        `for t in /proc/${pid}/task/*; do cat $t/stat 2>/dev/null; done; true`,
      );
      let all = 0;
      let server = 0;
      for (const line of out.split('\n')) {
        const close = line.lastIndexOf(')');
        if (close < 0) continue;
        const comm = line.slice(line.indexOf('(') + 1, close);
        const rest = line.slice(close + 2).split(' ');
        const ticks = Number(rest[11]) + Number(rest[12]);
        all += ticks;
        if (comm.startsWith('xlqy-solo')) server += ticks;
      }
      return { all, server };
    };
    const t0 = stat();
    const w0 = Date.now();
    await sleep(5_000);
    const t1 = stat();
    const secs = (Date.now() - w0) / 1000;
    const pct = (ticks: number) => Math.round((ticks / 100 / secs) * 100);
    metrics[label] = {
      pssMb: Math.round(Number(totalPss) / 1024),
      cpuPct: pct(t1.all - t0.all),
      serverCpuPct: pct(t1.server - t0.server),
    };
  };

  const solo = async () => (await harness.snap())?.session ?? {};

  /** Wait for the local server and the login form, or with 下次自动登录 the world itself. */
  const waitOfflineLogin = async (timeoutMs: number, page: 'login' | 'game' = 'login') => {
    await harness.waitUntil(
      async () => {
        const s = await solo();
        if (s?.offline?.phase === 'failed') {
          throw new Error(`offline start failed: ${s.offline.error}`);
        }
        return s?.playMode === 'offline' && s?.offline?.phase === 'ready' && s?.screen === page
          ? true
          : null;
      },
      timeoutMs,
      `单机版 server ready and the ${page} page`,
      200,
    );
    await harness.waitForHud(page === 'login' ? 'login.panel' : 'hud.joystick', 10_000);
  };

  const hero = async () => (await harness.snap())?.hero;

  beforeAll(async () => {
    await harness.start({ noHostServer: true, recordSlug: 'e2e_18_offline_single_player' });
  });

  afterAll(async () => {
    console.log('[18] metrics', JSON.stringify(metrics));
    try {
      // Leave the device in the 联网版 for the other suites.
      harness.adb('shell', 'am', 'force-stop', 'com.xlqy.mobile.v2e2e');
      harness.adb('shell', 'pm', 'clear', 'com.xlqy.mobile.v2e2e');
    } catch {
      // ignore
    }
    await harness.stop();
  });

  it('TC-18.1..18.6: switches to 单机版, unpacks data, plays, and keeps the character across a background kill and a quit', async () => {
    // TC-18.1: fresh install opens the 联网版 login; with no server reachable
    // the version gate lets the login screen through.
    await harness.launchApp({ clearData: true });
    const fresh = await solo();
    expect(fresh.playMode).toBe('online');
    expect(fresh.offline?.available).toBe(true);
    await harness.waitForHud('login.play_mode_switch', 5_000);

    // TC-18.2: 单机版 switch → first start unpacks the data, then starts the server.
    const tSwitch = Date.now();
    await harness.tapHud('login.play_mode_switch');
    const phases = new Set<string>();
    await harness.waitUntil(
      async () => {
        const s = await solo();
        if (s?.offline?.phase) phases.add(s.offline.phase);
        if (s?.offline?.phase === 'failed') {
          throw new Error(`offline start failed: ${s.offline.error}`);
        }
        if (s?.offline?.phase === 'starting' && metrics.unpackMs === undefined) {
          metrics.unpackMs = Date.now() - tSwitch;
        }
        return s?.offline?.phase === 'ready' ? true : null;
      },
      180_000,
      'first 单机版 start (unpack + server)',
      100,
    );
    metrics.firstStartMs = Date.now() - tSwitch;
    expect(phases.has('extracting') || phases.has('starting')).toBe(true);
    await harness.waitForHud('login.panel', 10_000);
    const ready = await solo();
    expect(ready.playMode).toBe('offline');
    expect(await harness.eval<string>(
      `document.querySelector('[data-hud-id="login.play_mode"]')?.textContent ?? ''`,
    )).toContain('单机版');

    // TC-18.3: register, create a character and enter 杭州城 on the local server.
    const entry = await harness.registerAndEnterGame({ account, charName, sect: 'warrior' });
    metrics.enterWorld = entry;
    const start = await hero();
    expect(start.map).toBe('杭州城');
    await sampleProcess('inTown');

    // TC-18.4: walk, then fight the nearest monster until it dies.
    await harness.swipeHud('hud.joystick', 48, 0, 1_600);
    await harness.waitUntil(
      async () => {
        const h = await hero();
        return Math.hypot(h.x - start.x, h.y - start.y) > 24 ? true : null;
      },
      8_000,
      'hero walked',
    );
    const killed = await killNearestMonster();
    metrics.killed = killed;
    await sampleProcess('afterFight');

    // Optional soak (XLQY_E2E_SOLO_SOAK_MS): stand in the world so the server
    // log gets its minute owner stats (docs/mobile-redesign.md §15.4).
    const soakMs = Number(process.env.XLQY_E2E_SOLO_SOAK_MS || 0);
    if (soakMs > 0) {
      await sleep(soakMs);
      const log = harness.adb('shell', 'run-as', 'com.xlqy.mobile.v2e2e', 'cat', 'files/offline/server.log');
      metrics.soak = {
        ms: soakMs,
        slowTickWarnings: (log.match(/held its state too long/g) ?? []).length,
        peakHoldUs: log
          .split('\n')
          .filter((line) => line.includes('world owner stats'))
          .map((line) => Number(/peak_hold_us=(\d+)/.exec(line)?.[1])),
      };
      await sampleProcess('afterSoak');
    }

    // TC-18.5: background the app (the pause saves), then the OS kills it.
    const beforeKill = await hero();
    harness.adb('shell', 'input', 'keyevent', 'KEYCODE_HOME');
    await sleep(2_000);
    harness.adb('shell', 'am', 'force-stop', 'com.xlqy.mobile.v2e2e');
    await sleep(500);
    const tRestart = Date.now();
    await harness.launchApp({ skipWaitLogin: true });
    // 下次自动登录 is on by default: the same character enters by itself.
    await waitOfflineLogin(60_000, 'game');
    metrics.warmStartMs = Date.now() - tRestart;
    const afterKill = await hero();
    expect(afterKill.map).toBe(beforeKill.map);
    expect(Math.hypot(afterKill.x - beforeKill.x, afterKill.y - beforeKill.y)).toBeLessThan(48);
    expect(afterKill.level).toBe(beforeKill.level);

    // TC-18.6: walk again, return to the login screen and quit with BACK
    // (the app saves and stops its server), then start again.
    await harness.swipeHud('hud.joystick', -48, 0, 1_600);
    await sleep(600);
    const beforeQuit = await hero();
    await harness.act('logout', 'login');
    await harness.waitForHud('login.panel', 15_000);
    harness.pressBack();
    // The activity finishes after the server saved and stopped (Android may
    // keep the empty process around, so wait for the log, not the pid).
    const readServerLog = () =>
      harness.adb('shell', 'run-as', 'com.xlqy.mobile.v2e2e', 'cat', 'files/offline/server.log');
    const serverLog = await harness.waitUntil(
      async () => {
        const log = readServerLog();
        return log.includes('embedded server stopped after saving every session') ? log : null;
      },
      30_000,
      'server stopped after BACK on the login screen',
      500,
    );
    // The world tick's holds of the world (docs/mobile-redesign.md §15.4).
    metrics.slowTickWarnings = (serverLog.match(/held its state too long/g) ?? []).length;
    metrics.ownerStats = serverLog
      .split('\n')
      .filter((line) => line.includes('world owner stats'))
      .map((line) => /peak_hold_us=(\d+)/.exec(line)?.[1]);
    await harness.launchApp({ skipWaitLogin: true });
    await waitOfflineLogin(60_000);
    await harness.loginExisting({ account });
    const afterQuit = await hero();
    expect(afterQuit.map).toBe(beforeQuit.map);
    expect(Math.hypot(afterQuit.x - beforeQuit.x, afterQuit.y - beforeQuit.y)).toBeLessThan(48);
    await sampleProcess('afterRestart');
  });

  const HUNTING_GROUND = { x: 5_500, y: 6_400 };

  /** Walk to the nearest live monster, lock it and attack until it dies. */
  async function killNearestMonster(): Promise<string> {
    const deadline = Date.now() + 150_000;
    let lastName = '';
    while (Date.now() < deadline) {
      const [r, h] = await Promise.all([harness.renderReport(), hero()]);
      const monsters = ((r.entities ?? []) as any[])
        .filter((e) => e.kind === 'enemy' && !e.dead && e.hp > 0)
        .map((e) => ({ ...e, d: Math.hypot(e.x - h.x, e.y - h.y) }))
        .sort((a, b) => a.d - b.d);
      if (monsters.length === 0) {
        // 杭州城's nearest monsters (红蚂蚁, 野兔, 山鸡) live north-west of
        // the arrival point (data/monsters/population_by_map.json).
        await harness.act('walk_to', '', HUNTING_GROUND.x, HUNTING_GROUND.y);
        await sleep(3_000);
        continue;
      }
      const m = monsters[0];
      lastName = m.name;
      if (m.d > 96) {
        await harness.act('walk_to', '', m.x - 48, m.y);
        await sleep(Math.min(4_000, 400 + m.d * 4));
        continue;
      }
      await harness.tapHud('hud.cycle_target');
      await sleep(150);
      await harness.tapHud('hud.attack');
      const gone = await harness
        .waitUntil(
          async () => {
            const rr = await harness.renderReport();
            const e = ((rr.entities ?? []) as any[]).find((x) => x.id === m.id);
            return !e || e.dead || e.hp <= 0 ? true : null;
          },
          12_000,
          `${m.name} dies`,
          250,
        )
        .catch(() => null);
      if (gone) {
        return m.name;
      }
    }
    throw new Error(`no monster killed (last tried ${lastName || 'none'})`);
  }
});
