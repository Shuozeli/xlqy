import { execFileSync } from 'node:child_process';
import { writeFileSync } from 'node:fs';
import { afterAll, beforeAll, describe, expect, it } from 'vitest';
import { MobileDeviceHarness } from '../e2e/harness';

/**
 * Frame times, CPU and memory of fixed scenes on a real device:
 *
 *   XLQY_PERF_OUT=before.json pnpm exec vitest run --config vitest.perf.config.ts
 *
 * XLQY_PERF_PROFILE=<dir> also records every scene with simpleperf.
 */
const APP = 'com.xlqy.mobile.v2e2e';
const SECONDS = Number(process.env.XLQY_PERF_SECONDS ?? 20);
const WORLD = {
  format: 'xlqy-test-world',
  id: 'mobile/frame-cost',
  random_seed: 261214,
  clock: { kind: 'system' },
  accounts: [
    {
      id: 'frame-cost',
      password: { kind: 'test-default' },
      characters: [
        {
          id: 'frame-cost-hero',
          name: '帧率测试',
          archetype: 'fresh-character',
          profession: 'taoist',
          gender: 'female',
          level: 90,
          ascension: 3,
          attributes: { strength: 10000, celerity: 10000, body: 5000, soul: 5000 },
          currencies: { gold: 1000 },
          location: { map: '杭州城', x: 2000, y: 1600 },
          equipment: [{ slot: 'weapon', item: '青霜剑' }],
          skills: [{ skill: '道家/剑术/001', level: 5 }],
          quick_skills: [{ slot: 0, skill: '道家/剑术/001' }],
        },
      ],
    },
  ],
  guilds: [],
};

describe('frame cost', () => {
  const harness = new MobileDeviceHarness();
  const results: Record<string, unknown> = {};

  beforeAll(async () => {
    await harness.start({ worldJson: WORLD });
    await harness.launchApp({ clearData: true });
    await harness.waitForHud('login.panel', 30_000);
    await harness.fillInput('login.account', 'frame-cost');
    await harness.fillInput('login.password', 'pass1234');
    await harness.tapHud('login.submit');
    await harness.waitForHud('select.panel', 12_000);
    await harness.tapHud('select.enter');
    await harness.waitUntil(
      async () => ((await harness.snap())?.hero?.name === '帧率测试' ? true : null),
      30_000,
      'in game',
    );
  });

  afterAll(async () => {
    if (process.env.XLQY_PERF_OUT) {
      writeFileSync(process.env.XLQY_PERF_OUT, JSON.stringify(results, null, 1));
    }
    await harness.stop();
  });

  const pause = (ms: number) => new Promise((resolve) => setTimeout(resolve, ms));

  /** CPU ms used so far by each thread of the app. */
  function threadCpu(): Map<string, number> {
    const pid = harness.adb('shell', 'pidof', APP);
    const out = harness.adb('shell', `run-as ${APP} sh -c 'cat /proc/${pid}/task/*/stat'`);
    const used = new Map<string, number>();
    for (const line of out.split('\n')) {
      const [, id, name, rest] = /^(\d+) \((.*)\) (.*)$/.exec(line.trim()) ?? [];
      if (!rest) continue;
      const fields = rest.split(' ');
      used.set(`${name}/${id}`, (Number(fields[11]) + Number(fields[12])) * 10);
    }
    return used;
  }

  async function measure(scene: string): Promise<void> {
    await pause(4_000);
    let profiler: Promise<void> | null = null;
    if (process.env.XLQY_PERF_PROFILE) {
      const pid = harness.adb('shell', 'pidof', APP);
      const args = `record -p ${pid} -f 2000 -g --duration ${SECONDS} -o perf.data`;
      profiler = import('node:child_process').then(
        ({ spawn }) =>
          new Promise((done) => {
            spawn(harness.adbBin, ['-s', harness.serial, 'shell', `run-as ${APP} simpleperf ${args}`], {
              stdio: 'ignore',
            }).on('exit', () => done());
          }),
      );
    }
    await harness.startFrameCost();
    const before = threadCpu();
    const startedAt = Date.now();
    await pause(SECONDS * 1_000);
    const parts = await harness.stopFrameCost();
    const wall = Date.now() - startedAt;
    const after = threadCpu();
    const cpu = [...after]
      .map(([name, ms]) => [name, (100 * (ms - (before.get(name) ?? 0))) / wall] as const)
      .filter(([, share]) => share >= 0.5)
      .sort((a, b) => b[1] - a[1])
      .map(([name, share]) => [name, Math.round(share * 10) / 10]);
    const memory = harness.adb('shell', 'dumpsys', 'meminfo', APP);
    const pss = Number(/TOTAL PSS:\s+(\d+)/.exec(memory)?.[1] ?? 0);
    const graphics = Number(/Graphics:\s+(\d+)/.exec(memory)?.[1] ?? 0);
    const hero = (await harness.snap()).hero;
    results[scene] = { parts, cpu, pssMb: pss >> 10, graphicsMb: graphics >> 10, wall };
    console.log(scene, hero.map, hero.x, hero.y, JSON.stringify(results[scene]));
    if (profiler) {
      await profiler;
      const data = execFileSync(
        harness.adbBin,
        ['-s', harness.serial, 'exec-out', `run-as ${APP} cat perf.data`],
        { maxBuffer: 1 << 30 },
      );
      writeFileSync(`${process.env.XLQY_PERF_PROFILE}/${scene}.data`, data);
    }
    expect(parts.frame.count).toBeGreaterThan(SECONDS * 20);
  }

  it('stands in the city', () => measure('city-stand'));

  it('walks through the city', async () => {
    // The joystick repeats its direction too; to and fro, so no wall ends it.
    let steps = 0;
    const walking = setInterval(() => {
      const direction = Math.floor(steps++ / 26) % 2 === 0 ? 1000 : -1000;
      harness.act('stick', '', direction, 0).catch(() => {});
    }, 140);
    await measure('city-walk');
    clearInterval(walking);
    await harness.act('stick_stop');
  });

  it('fights with 仙侣助手', async () => {
    await harness.act('assistant_run', '', 1);
    await measure('fight');
    await harness.act('assistant_run', '', 0);
  });

  it('keeps the bag open', async () => {
    await harness.tapHud('menu.inventory');
    await measure('bag-open');
  });
});
