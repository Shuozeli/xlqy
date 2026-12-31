import { createConnection, createServer, type Server, type Socket } from 'node:net';
import { afterAll, beforeAll, describe, expect, it } from 'vitest';
import { MobileDeviceHarness, sleep } from './harness';

// 仙侣助手 asks the server to start, stop and save. Here the link goes dead at
// the wrong moment, and the window has to say what it waits for.
const WORLD = {
  format: 'xlqy-test-world',
  id: 'mobile/assistant-waits',
  random_seed: 261229,
  clock: { kind: 'system' },
  accounts: [
    {
      id: 'waits-account',
      password: { kind: 'test-default' },
      characters: [
        {
          id: 'waits-hero',
          name: '等候侠甲',
          archetype: 'fresh-character',
          profession: 'taoist',
          gender: 'male',
          level: 50,
          ascension: 0,
          attributes: { strength: 60, celerity: 120, body: 500, soul: 200 },
          currencies: { gold: 50_000 },
          location: { map: '仙霞岭', x: 21840, y: 4240 },
          bag: [{ slot: 0, item: '金创药', quantity: 20 }],
          skills: [{ skill: '道家/剑术/001', level: 1 }],
          quick_skills: [{ slot: 0, skill: '道家/剑术/001' }],
        },
      ],
    },
  ],
  guilds: [],
};

type Rect = [number, number, number, number];

/** The way to the server, which can fall silent or break. */
class Link {
  private server!: Server;
  private readonly pairs = new Set<[Socket, Socket]>();
  private silent = false;
  port = 0;

  async open(target: number): Promise<void> {
    this.server = createServer((near) => {
      const far = createConnection(target, '127.0.0.1');
      const pair: [Socket, Socket] = [near, far];
      this.pairs.add(pair);
      const end = () => {
        near.destroy();
        far.destroy();
        this.pairs.delete(pair);
      };
      near.on('data', (data) => far.write(data));
      far.on('data', (data) => near.write(data));
      for (const side of pair) side.on('error', end).on('close', end);
      if (this.silent) pair.forEach((side) => side.pause());
    });
    await new Promise<void>((done) => this.server.listen(0, '127.0.0.1', done));
    this.port = (this.server.address() as { port: number }).port;
  }

  /** Nothing arrives any more, in either direction; the connection stays open. */
  silence(): void {
    this.silent = true;
    for (const pair of this.pairs) pair.forEach((side) => side.pause());
  }

  speak(): void {
    this.silent = false;
    for (const pair of this.pairs) pair.forEach((side) => side.resume());
  }

  /** The connection breaks; a new one goes through. */
  cut(): void {
    this.silent = false;
    for (const pair of [...this.pairs]) pair[0].destroy();
  }

  close(): void {
    this.cut();
    this.server?.close();
  }
}

describe('32 · 仙侣助手 says what it waits for when the link is dead', () => {
  const harness = new MobileDeviceHarness();
  const link = new Link();
  let serverPort = 0;

  beforeAll(async () => {
    await harness.start({ worldJson: WORLD, recordSlug: 'e2e_32_assistant_waits' });
    serverPort = harness.wsPort;
    await link.open(serverPort);
    harness.wsPort = link.port;
    await harness.launchApp({ clearData: true });
    await harness.loginExisting({ account: 'waits-account' });
    await harness.tapHud('menu.more');
    await harness.tapHud('more.assistant');
    await harness.waitForHud('sheet.assistant', 5_000);
    await harness.waitUntil(async () => ((await assistant())?.synchronized ? true : null), 8_000, 'the settings are read');
  });

  afterAll(async () => {
    link.close();
    harness.adb('reverse', '--remove', `tcp:${link.port}`);
    harness.wsPort = serverPort;
    await harness.stop();
  });

  const assistant = async () => (await harness.snap())?.assistant;
  const text = async (id: string) => (await harness.hudTexts())[id];
  const rect = async (id: string) => (await harness.hudMap())[id] as Rect | undefined;
  const says = (id: string, words: string, timeout = 4_000) =>
    harness.waitUntil(async () => ((await text(id))?.includes(words) ? true : null), timeout, `${id} says ${words}`, 100);
  const settled = (running: boolean, timeout = 20_000) =>
    harness.waitUntil(
      async () => {
        const now = await assistant();
        return now?.running === running && !now.saving && !now.waits?.run && !now.waits?.line ? true : null;
      },
      timeout,
      running ? 'the run goes on' : 'the run stands still',
    );
  /** The page can be left and 关闭 closes the window, whatever is under way. */
  const usable = async () => {
    await harness.tapHud('sheet.assistant.tab.med');
    await harness.tapHud('sheet.assistant.tab.basic');
    await harness.tapHud('sheet.assistant.close');
    await harness.waitUntil(async () => ((await rect('sheet.assistant')) ? null : true), 4_000, 'the window is closed');
    await harness.tapHud('menu.more');
    await harness.tapHud('more.assistant');
    await harness.waitForHud('sheet.assistant', 5_000);
  };

  it('TC-32.1: a start says 正在开始… in a button of the same size, then the slow line', async () => {
    // Arrange
    const before = (await rect('assistant.toggle_run'))!;
    link.silence();

    // Act
    await harness.tapHud('assistant.toggle_run');

    // Assert
    await says('assistant.toggle_run', '正在开始');
    expect((await rect('assistant.toggle_run'))!.map(Math.round)).toEqual(before.map(Math.round));
    await says('assistant.wait', '还在等服务器', 9_000);
    await usable();
    link.speak();
    await settled(true);
    expect(await text('assistant.toggle_run')).toContain('停止挂机');
  });

  it('TC-32.2: a stop on a dead link holds after the reconnect', async () => {
    // Arrange
    const before = (await rect('assistant.toggle_run'))!;
    link.silence();

    // Act
    await harness.tapHud('assistant.toggle_run');

    // Assert
    await says('assistant.toggle_run', '正在停止');
    expect((await rect('assistant.toggle_run'))!.map(Math.round)).toEqual(before.map(Math.round));
    link.cut();
    await harness.waitUntil(async () => ((await harness.snap())?.inGame ? true : null), 30_000, 'back in the game');
    await settled(false, 30_000);
    await sleep(6_000); // the resume that used to follow came within a few seconds
    expect((await assistant()).running).toBe(false);
  });

  it('TC-32.3: a save covers the settings, not the keys beside them, and arrives later', async () => {
    // Arrange
    if (!(await rect('sheet.assistant'))) {
      await harness.tapHud('menu.more');
      await harness.tapHud('more.assistant');
      await harness.waitForHud('sheet.assistant', 5_000);
    }
    await harness.tapHud('sheet.assistant.tab.basic');
    const gather = Boolean((await assistant()).autoGather);
    await harness.tapHud('assistant.opt.gather');
    await harness.waitUntil(async () => ((await assistant())?.dirty ? true : null), 4_000, 'there is a change to save');
    const before = (await rect('assistant.apply'))!;
    link.silence();

    // Act
    await harness.tapHud('assistant.apply');

    // Assert
    await says('assistant.veil', '正在保存');
    await says('assistant.apply', '正在保存');
    const [now, veil, page, close] = [
      (await rect('assistant.apply'))!,
      (await rect('assistant.veil'))!,
      (await rect('sheet.assistant'))!,
      (await rect('sheet.assistant.close'))!,
    ];
    expect(now.map(Math.round)).toEqual(before.map(Math.round));
    expect(veil[0]).toBeGreaterThan(page[0]);
    expect(veil[1]).toBeGreaterThan(now[1] + now[3]);
    expect(veil[1]).toBeGreaterThan(close[1] + close[3]);
    await says('assistant.wait', '还在等服务器', 9_000);
    expect(await rect('assistant.veil')).toBeUndefined();
    await usable();
    link.speak();
    await harness.waitUntil(
      async () => {
        const a = await assistant();
        return a && !a.saving && !a.dirty && Boolean(a.autoGather) !== gather ? true : null;
      },
      20_000,
      'the change is saved',
    );
    expect(await rect('assistant.wait')).toBeUndefined();
  });

  it('TC-32.4: waiting note appears over a non-assistant window when the server is slow', async () => {
    // Arrange: leave the assistant and open the activity window (covered by AnswerWatch).
    if (await rect('sheet.assistant')) {
      await harness.tapHud('sheet.assistant.close');
      await harness.waitUntil(async () => ((await rect('sheet.assistant')) ? null : true), 4_000, 'assistant closed');
    }
    await harness.tapHud('menu.more');
    await harness.tapHud('more.activity');
    await harness.waitForHud('sheet.activity', 6_000);
    await harness.waitForHud('activity.signin', 6_000);
    link.silence();

    // Act: tap 每日签到 while the link is silent (>0.15s triggers WaitPlaque).
    await harness.tapHud('activity.signin');

    // Assert: hud.waiting appears with the spinning waiting note, does not block taps,
    // and clears once the link speaks again.
    await harness.waitForHud('hud.waiting', 4_000);
    await says('hud.waiting.text', '正在', 4_000);
    link.speak();
    await harness.waitUntil(
      async () => ((await rect('hud.waiting')) ? null : true),
      15_000,
      'waiting plaque cleared after answer arrived',
    );
    await harness.tapHud('sheet.activity.close');
    harness.assertNoJsExceptions();
  });
});
