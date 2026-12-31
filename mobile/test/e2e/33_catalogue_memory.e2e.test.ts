import { chmodSync, cpSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import net from 'node:net';
import { tmpdir } from 'node:os';
import path from 'node:path';
import { afterAll, beforeAll, describe, expect, it } from 'vitest';
import { APP_PKG, MobileDeviceHarness } from './harness';

/**
 * The phone keeps the item catalogue the server sent
 * (`client/crates/godot-client/src/catalogue_memory.rs`): a server whose data
 * is newer than the APK sends it once, not at every login and reconnect.
 *
 * The app reaches the server through a counter, so every connection's bytes
 * are known. The server reads a copy of `data/` in which one item is described
 * in other words while `changed` stands beside it.
 */
const REPO = path.resolve(import.meta.dirname, '..', '..', '..');
const ACCOUNT = 'catalogue01';
const PASSWORD = 'pass1234';
const ITEM = '灵泉露';
const OLD_TEXT = '灵兽谷产出的灵泉精华';
const NEW_TEXT = '灵兽谷产出的新灵泉精华';
/** The catalogue packed for the wire; a login without it is far below. */
const CATALOGUE = 300_000;
const RECORD = { zh: 'files/catalogue-zh-cn.bin', en: 'files/catalogue-en.bin' };

/** Counts what the server sends on each connection. */
class Counter {
  connections: { bytes: number }[] = [];
  private server!: net.Server;
  port = 0;

  async start(target: () => number): Promise<void> {
    this.server = net.createServer((app) => {
      const connection = { bytes: 0 };
      this.connections.push(connection);
      const game = net.connect(target(), '127.0.0.1');
      game.on('data', (bytes) => (connection.bytes += bytes.length));
      app.pipe(game).pipe(app);
      for (const [one, other] of [[app, game], [game, app]]) {
        one.on('error', () => other.destroy());
        one.on('close', () => other.destroy());
      }
    });
    await new Promise<void>((ready) => this.server.listen(0, '127.0.0.1', ready));
    this.port = (this.server.address() as net.AddressInfo).port;
  }

  stop(): void {
    this.server?.close();
  }
}

describe('33 · the catalogue the server sent stays on the phone', () => {
  const harness = new MobileDeviceHarness();
  const counter = new Counter();
  let work = '';
  const log: Record<string, number> = {};

  const useChangedData = (changed: boolean) => {
    if (changed) writeFileSync(path.join(work, 'changed'), '');
    else rmSync(path.join(work, 'changed'), { force: true });
  };
  const inGame = (what: string) =>
    harness.waitUntil(
      async () => {
        const state = await harness.snap();
        return state?.inGame && state?.conn === 'live' && !state?.reconnectMsg ? state : null;
      },
      60_000,
      what,
    );
  /** The bytes of the newest game connection once the player is in the game. */
  const settled = async (label: string): Promise<number> => {
    await new Promise((done) => setTimeout(done, 3_000));
    log[label] = Math.max(...counter.connections.map((connection) => connection.bytes));
    console.log('[bytes]', label, log[label]);
    for (const connection of counter.connections) connection.bytes = 0;
    return log[label];
  };
  const onDevice = (...command: string[]) => harness.adb('shell', 'run-as', APP_PKG, ...command);
  const record = (file: string) =>
    Number(onDevice('sh', '-c', `'wc -c < ${file} 2>/dev/null || echo 0'`).trim() || 0);
  const described = async () => {
    const item = (await harness.snap()).bag.items.find((i: any) => i.name === ITEM);
    return item.hint.map(([line]: [string]) => line).join('');
  };
  /** Start again; the remembered login goes into the game by itself. */
  const startAgain = async (what: string) => {
    counter.connections = [];
    await harness.launchApp({ skipWaitLogin: true });
    await inGame(what);
  };

  beforeAll(async () => {
    work = mkdtempSync(path.join(tmpdir(), 'xlqy-catalogue-'));
    cpSync(path.join(REPO, 'data'), path.join(work, 'data'), { recursive: true });
    const items = path.join(work, 'data', 'items', 'extension_items.json');
    const before = readFileSync(items, 'utf8');
    const after = before.replace(OLD_TEXT, NEW_TEXT);
    expect(after).not.toBe(before);
    writeFileSync(items, after);
    const binary =
      process.env.XLQY_SERVER_BIN || path.join(REPO, 'server', 'target', 'release', 'server');
    const wrapper = path.join(work, 'server.sh');
    writeFileSync(
      wrapper,
      `#!/bin/bash
a=("$@")
if [ -e '${work}/changed' ]; then
  for i in "\${!a[@]}"; do [ "\${a[$i]}" = --data ] && a[$((i+1))]='${work}/data'; done
fi
exec '${binary}' "\${a[@]}"
`,
    );
    chmodSync(wrapper, 0o755);
    process.env.XLQY_SERVER_BIN = wrapper;
    useChangedData(true);
    await counter.start(() => harness.wsPort);
    // The device's port leads to the counter instead of the server.
    const adb = harness.adb.bind(harness);
    harness.adb = (...args: string[]) =>
      args[0] === 'reverse' && args[2] === `tcp:${harness.wsPort}`
        ? adb('reverse', args[1], `tcp:${counter.port}`)
        : adb(...args);
    await harness.start({
      recordSlug: 'e2e_33_catalogue_memory',
      worldJson: {
        format: 'xlqy-test-world',
        id: 'mobile/catalogue-memory',
        random_seed: 7,
        clock: { kind: 'system' },
        accounts: [
          {
            id: ACCOUNT,
            password: { kind: 'test-default' },
            characters: [
              {
                id: 'h',
                name: '目录侠客',
                archetype: 'fresh-character',
                profession: 'buddhist',
                gender: 'male',
                level: 35,
                bag: [{ slot: 0, item: ITEM, quantity: 5 }],
                location: { map: '杭州城', x: 16605, y: 6309 },
              },
            ],
          },
        ],
      },
    });
  }, 300_000);

  afterAll(async () => {
    await harness.stop();
    counter.stop();
    rmSync(work, { recursive: true, force: true });
  }, 60_000);

  it('downloads a new catalogue once, and not at the next logins and reconnects', async () => {
    // Arrange
    await harness.launchApp({ clearData: true });
    counter.connections = [];

    // Act
    await harness.loginExisting({
      account: ACCOUNT, password: PASSWORD, rememberAccount: true, rememberLogin: true,
    });
    const first = await settled('first login');
    const kept = record(RECORD.zh);
    await startAgain('the second start');
    const second = await settled('second login');
    const shown = await described();
    const reconnects: number[] = [];
    for (const n of [1, 2]) {
      await harness.restartServerInPlace();
      await inGame(`reconnect ${n}`);
      reconnects.push(await settled(`reconnect ${n}`));
    }

    // Assert
    expect(first).toBeGreaterThan(CATALOGUE);
    expect(kept).toBeGreaterThan(1_000_000);
    expect(shown).toContain(NEW_TEXT);
    for (const bytes of [second, ...reconnects]) expect(bytes).toBeLessThan(first - CATALOGUE);
  }, 240_000);

  it('drops a damaged file, plays on and fetches the catalogue again', async () => {
    for (const [name, damage] of [
      ['half', `head -c 900000 ${RECORD.zh} > files/x && mv files/x ${RECORD.zh}`],
      ['garbage', `echo broken > ${RECORD.zh}`],
      ['empty', `: > ${RECORD.zh}`],
    ]) {
      // Arrange
      harness.adb('shell', 'am', 'force-stop', APP_PKG);
      onDevice('sh', '-c', `'${damage}'`);

      // Act
      await startAgain(`a start with a file that is ${name}`);
      const bytes = await settled(`after a file that is ${name}`);
      const kept = record(RECORD.zh);
      await startAgain('the start after it');
      const next = await settled(`the start after ${name}`);

      // Assert
      expect(bytes).toBeGreaterThan(CATALOGUE);
      expect(kept).toBeGreaterThan(1_000_000);
      expect(next).toBeLessThan(bytes - CATALOGUE);
    }
  }, 300_000);

  it('keeps one catalogue for each language', async () => {
    // Act
    await harness.tapHud('menu.more');
    await harness.tapHud('more.settings');
    await harness.waitForHud('sheet.settings', 5_000);
    await harness.tapHud('settings.locale.en');
    const switched = await settled('switched to English');
    const english = record(RECORD.en);
    await startAgain('an English start');
    const inEnglish = await settled('English login');
    const locale = (await harness.snap()).settings.locale;
    await harness.tapHud('menu.more');
    await harness.tapHud('more.settings');
    await harness.waitForHud('sheet.settings', 5_000);
    await harness.tapHud('settings.locale.zh');
    await settled('switched back');
    await startAgain('a Chinese start');
    const inChinese = await settled('Chinese login');

    // Assert
    expect(switched).toBeGreaterThan(CATALOGUE);
    expect(english).toBeGreaterThan(1_000_000);
    expect(locale).toBe('en');
    for (const bytes of [inEnglish, inChinese]) expect(bytes).toBeLessThan(CATALOGUE);
  }, 240_000);

  it('follows a server that goes back to the old catalogue', async () => {
    // Act: the APK's own catalogue is right again.
    useChangedData(false);
    await harness.restartServerInPlace();
    await inGame('the reconnect to the old server');
    const back = await settled('server went back');
    const kept = record(RECORD.zh);
    await startAgain('the start after it');
    const next = await settled('the start after the server went back');
    const shown = await described();

    // Assert: sent once more, then the APK's own is named and no file is kept.
    expect(back).toBeGreaterThan(CATALOGUE);
    expect(kept).toBe(0);
    expect(next).toBeLessThan(CATALOGUE);
    expect(shown).toContain(OLD_TEXT);
    harness.assertNoJsExceptions();
  }, 240_000);
});
