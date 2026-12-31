import { createServer, type Server } from 'node:http';
import type { AddressInfo } from 'node:net';
import { afterAll, beforeAll, describe, expect, it } from 'vitest';
import { APP_PKG, MobileDeviceHarness, sleep } from './harness';

/**
 * Error reports (`client/crates/godot-client/src/error_report/`): an error of
 * the engine, a panic of the library and a native crash reach the receiver
 * without names, chat, account and password; switched off nothing leaves.
 */
/** Where `scripts/build-e2e-apk.sh` lets the E2E build send its reports. */
const RECEIVER_PORT = 17641;
const ACCOUNT = 'reports01';
const PASSWORD = 'pass1234';
const NAME = '报错侠客';
const SAID = '今晚八点老地方见';
/** 发送错误报告 in `SystemOption::ALL`. */
const SWITCH = 25;

class Receiver {
  private server: Server | null = null;
  readonly bodies: string[] = [];

  async start(): Promise<number> {
    this.server = createServer((request, response) => {
      const parts: Buffer[] = [];
      request.on('data', (part) => parts.push(part));
      request.on('end', () => {
        this.bodies.push(Buffer.concat(parts).toString('utf8'));
        response.end();
      });
    });
    await new Promise<void>((ready) => this.server!.listen(0, '127.0.0.1', ready));
    return (this.server.address() as AddressInfo).port;
  }

  async stop(): Promise<void> {
    const server = this.server;
    this.server = null;
    if (server) {
      server.closeAllConnections();
      await new Promise((done) => server.close(done));
    }
  }

  events(): any[] {
    return this.bodies.map((body) => JSON.parse(body.split('\n')[2]));
  }
}

describe('35 · error reports', () => {
  const harness = new MobileDeviceHarness();
  const receiver = new Receiver();

  let port = 0;
  const connect = async () => {
    port = await receiver.start();
    harness.adbReverse(RECEIVER_PORT, port);
  };
  const disconnect = async () => {
    harness.adb('reverse', '--remove', `tcp:${RECEIVER_PORT}`);
    await receiver.stop();
  };
  const arrived = (kind: string, words: string) =>
    harness.waitUntil(
      async () =>
        receiver.events().find((event) =>
          event.tags.kind === kind && event.message.formatted.includes(words)) ?? null,
      45_000,
      `a report of a ${kind}: ${words}`,
    );
  const gone = () =>
    harness.waitUntil(
      async () => {
        try {
          return harness.adb('shell', 'pidof', APP_PKG).trim() === '' ? true : null;
        } catch {
          return true;
        }
      },
      30_000,
      'the app has ended',
    );
  /** A restarted adb server has forgotten the way to the receiver. */
  const launch = async () => {
    harness.adbReverse(RECEIVER_PORT, port);
    await harness.launchApp();
  };
  const enter = async () => {
    await launch();
    await harness.loginExisting({ account: ACCOUNT, password: PASSWORD });
  };
  const flip = async (wanted: boolean) => {
    await harness.tapHud('menu.more');
    await harness.tapHud('more.settings');
    await harness.waitForHud('sheet.settings', 8_000);
    await harness.tapHud(`settings.opt.${SWITCH}`);
    await harness.waitUntil(
      async () => {
        const rows = (await harness.snap()).settings.options as any[];
        return rows.find((row) => row.idx === SWITCH).checked === wanted ? true : null;
      },
      5_000,
      `the switch is ${wanted}`,
    );
  };

  beforeAll(async () => {
    await harness.start({
      recordSlug: 'e2e_35_error_reports',
      worldJson: {
        format: 'xlqy-test-world',
        id: 'mobile/error-reports',
        random_seed: 11,
        clock: { kind: 'system' },
        accounts: [
          {
            id: ACCOUNT,
            password: { kind: 'test-default' },
            characters: [
              {
                id: 'h',
                name: NAME,
                archetype: 'fresh-character',
                profession: 'buddhist',
                gender: 'male',
                level: 35,
                location: { map: '杭州城', x: 16605, y: 6309 },
              },
            ],
          },
        ],
      },
    });
    await connect();
    await harness.launchApp({ clearData: true });
    await harness.loginExisting({ account: ACCOUNT, password: PASSWORD });
  }, 900_000);

  afterAll(async () => {
    await receiver.stop();
    await harness.stop();
  }, 900_000);

  it('TC-35.1: an error arrives with the version and the phone, without anything private', async () => {
    // Arrange
    await harness.act('chat_send', SAID, 1);
    await sleep(1_000);
    const words = `no picture for ${NAME}, account=${ACCOUNT} password=${PASSWORD}, said ${SAID}`;

    // Act
    await harness.provoke('error', `first ${words}`);
    const event = await arrived('engine', 'first no picture');

    // Assert
    const all = receiver.bodies.join('\n');
    for (const secret of [NAME, ACCOUNT, PASSWORD, SAID, '127.0.0.1:' + harness.wsPort]) {
      expect(all).not.toContain(secret);
    }
    expect(event.release).toMatch(/^xlqy@/);
    expect(event.environment).toBe('dev');
    expect(event.contexts.os.name).toBe('Android');
    expect(event.contexts.device.model).not.toBe('');
    expect(event.extra.free_memory_mb).toBeGreaterThan(0);
    expect(event.breadcrumbs.values.length).toBeGreaterThan(0);
  }, 900_000);

  it('TC-35.2: switched off, nothing leaves the phone', async () => {
    // Arrange
    await flip(false);
    const before = receiver.bodies.length;

    // Act
    await harness.provoke('error', 'second error');
    await sleep(4_000);
    await harness.provoke('panic', 'a panic nobody hears of');
    await gone();
    await enter();
    await sleep(4_000);

    // Assert
    expect(receiver.bodies.length).toBe(before);
    await flip(true);
  }, 900_000);

  it('TC-35.3: a panic is reported at the next start, once', async () => {
    // Act
    await harness.provoke('panic', `broken at ${NAME}`);
    await gone();
    await enter();
    const event = await arrived('panic', 'panicked at');
    await enter();
    await sleep(4_000);

    // Assert
    expect(event.level).toBe('fatal');
    expect(receiver.events().filter((one) => one.tags.kind === 'panic').length).toBe(1);
    expect(receiver.events().filter((one) => one.tags.kind === 'crash').length).toBe(0);
    expect(receiver.bodies.join('\n')).not.toContain(NAME);
  }, 900_000);

  it('TC-35.4: a native crash is reported at the next start, a player’s own exit is not', async () => {
    // Arrange: the player closes the app.
    await launch();
    const before = receiver.bodies.length;

    // Act
    const pid = harness.adb('shell', 'pidof', APP_PKG).trim();
    harness.adb('shell', 'run-as', APP_PKG, 'kill', '-SEGV', pid);
    await gone();
    await launch();
    const event = await arrived('crash', 'native crash');

    // Assert
    expect(before).toBe(receiver.bodies.length - 1);
    expect(event.level).toBe('fatal');
  }, 900_000);

  it('TC-35.5: without a connection a report waits for the next start', async () => {
    // Arrange
    await disconnect();
    await harness.provoke('error', 'third error');
    await sleep(3_000);

    // Act
    await connect();
    await launch();
    const event = await arrived('engine', 'third error');
    await launch();
    await sleep(3_000);

    // Assert
    expect(event.release).toMatch(/^xlqy@/);
    expect(receiver.events().filter((one) => one.message.formatted === event.message.formatted).length).toBe(1);
  }, 900_000);
});
