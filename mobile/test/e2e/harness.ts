import { ChildProcess, execFileSync, spawn } from 'node:child_process';
import {
  closeSync,
  existsSync,
  mkdirSync,
  mkdtempSync,
  openSync,
  readFileSync,
  rmSync,
  writeFileSync,
} from 'node:fs';
import http from 'node:http';
import net from 'node:net';
import { tmpdir } from 'node:os';
import path from 'node:path';

export const APP_PKG = process.env.XLQY_ANDROID_PKG || 'com.xlqy.mobile.v2e2e';
export const APP_ACTIVITY = `${APP_PKG}/com.xlqy.mobile.MainActivity`;
export const APP_ORIGIN = 'https://appassets.androidplatform.net';

function resolveAdbBin(): string {
  if (process.env.ADB) return process.env.ADB;
  const sdk = process.env.ANDROID_HOME || process.env.ANDROID_SDK_ROOT;
  if (sdk) {
    const candidate = path.join(sdk, 'platform-tools', 'adb');
    if (existsSync(candidate)) return candidate;
  }
  return 'adb';
}

function resolveFfmpegBin(): string {
  if (process.env.FFMPEG) return process.env.FFMPEG;
  for (const p of ['/opt/homebrew/bin/ffmpeg', '/usr/local/bin/ffmpeg']) {
    if (existsSync(p)) return p;
  }
  return 'ffmpeg';
}

export function resolveGodotBin(): string {
  if (process.env.XLQY_GODOT_BIN) return process.env.XLQY_GODOT_BIN;
  const candidates = [
    '/opt/homebrew/bin/godot',
    '/usr/local/bin/godot',
    '/Applications/Godot.app/Contents/MacOS/Godot',
  ];
  for (const c of candidates) {
    if (existsSync(c)) return c;
  }
  return 'godot';
}

export function resolveSerial(): string {
  const serial = process.env.XLQY_ANDROID_SERIAL || 'emulator-5554';
  if (!serial.startsWith('emulator-') && process.env.XLQY_ALLOW_PHYSICAL_DEVICE !== '1') {
    throw new Error(
      `Refusing non-emulator serial "${serial}" without XLQY_ALLOW_PHYSICAL_DEVICE=1`,
    );
  }
  return serial;
}

/**
 * `XLQY_E2E_HEADLESS=1`: the player under test is a headless Godot on this host
 * too, with no phone, no emulator and no window. Taps go through the engine's
 * own input. It draws nothing, so steps that look at pictures need a device.
 */
export const HEADLESS = ['1', 'draw'].includes(process.env.XLQY_E2E_HEADLESS ?? '');

/**
 * `XLQY_E2E_HEADLESS=draw` (macOS): as `1`, and the client draws every picture
 * as on a phone (OpenGL), still without a window. `hud_watch.gd` looks at them.
 */
export const DRAWN = process.env.XLQY_E2E_HEADLESS === 'draw';

export const sleep = (ms: number): Promise<void> => new Promise((r) => setTimeout(r, ms));

function findFreePort(): Promise<number> {
  return new Promise((resolve, reject) => {
    const srv = net.createServer();
    srv.listen(0, '127.0.0.1', () => {
      const addr = srv.address();
      if (!addr || typeof addr === 'string') {
        srv.close();
        reject(new Error('Failed to allocate TCP port'));
        return;
      }
      const port = addr.port;
      srv.close(() => resolve(port));
    });
    srv.on('error', reject);
  });
}

/** Longer waits on a slow emulator (`XLQY_E2E_WAIT_FACTOR=4`). */
const WAIT_FACTOR = Number(process.env.XLQY_E2E_WAIT_FACTOR ?? 1);

function waitTcpReady(host: string, port: number, timeoutMs = 20_000): Promise<void> {
  const deadline = Date.now() + timeoutMs;
  return new Promise((resolve, reject) => {
    const probe = () => {
      const sock = net.connect({ host, port });
      sock.once('connect', () => {
        sock.destroy();
        resolve();
      });
      sock.once('error', () => {
        sock.destroy();
        if (Date.now() > deadline) {
          reject(new Error(`Timed out waiting for server at ${host}:${port}`));
        } else {
          setTimeout(probe, 150);
        }
      });
    };
    probe();
  });
}

function httpGetText(url: string): Promise<string> {
  return new Promise((resolve, reject) => {
    http
      .get(url, (res) => {
        let data = '';
        // A character may arrive in two pieces
        res.setEncoding('utf8');
        res.on('data', (chunk) => {
          data += chunk;
        });
        res.on('end', () => resolve(data));
      })
      .on('error', reject);
  });
}

function httpPostEmpty(host: string, port: number, urlPath: string): Promise<number> {
  return new Promise((resolve, reject) => {
    const req = http.request(
      { host, port, path: urlPath, method: 'POST', headers: { 'Content-Length': 0 } },
      (res) => {
        res.resume();
        res.on('end', () => resolve(res.statusCode ?? 0));
      },
    );
    req.on('error', reject);
    req.end();
  });
}

function httpPostJson(port: number, urlPath: string, payload: unknown): Promise<any> {
  const body = Buffer.from(JSON.stringify(payload), 'utf8');
  return new Promise((resolve, reject) => {
    const req = http.request(
      {
        host: '127.0.0.1',
        port,
        path: urlPath,
        method: 'POST',
        headers: {
          'Content-Type': 'application/json; charset=utf-8',
          'Content-Length': body.length,
        },
      },
      (res) => {
        let data = '';
        // A character may arrive in two pieces
        res.setEncoding('utf8');
        res.on('data', (chunk) => {
          data += chunk;
        });
        res.on('end', () => {
          try {
            resolve(data ? JSON.parse(data) : {});
          } catch {
            resolve({});
          }
        });
      },
    );
    req.on('error', reject);
    req.write(body);
    req.end();
  });
}

/** One look of `hud_watch.gd` at the screen. */
export interface HudLook {
  /** Seconds since the start. */
  at: number;
  /** Keys that are a plain white square now. */
  white: string[];
  /** Keys and maps that were looked at. */
  seen: number;
  /** Pictures `BakedFace` holds, and names it has used since the start. */
  looks: number;
  names: number;
  textureMiB: number;
  heapMiB: number;
}

/**
 * A second player for the multiplayer suites: the same native Godot client and
 * GDExtension as the APK, run headless on the host and driven over the same
 * E2E RPC as the device. No browser is involved.
 */
/** The script errors a headless Godot wrote to its log. */
function scriptErrorsIn(logPath: string): string[] {
  try {
    return readFileSync(logPath, 'utf8').split('\n').filter((line) => line.includes('SCRIPT ERROR:'));
  } catch {
    return [];
  }
}

export class GodotPeerClient {
  constructor(
    private readonly proc: ChildProcess,
    private readonly homeDir: string,
    public readonly rpcPort: number,
    public readonly logPath: string,
    /** The app's data outlives this process, as on a phone. */
    private readonly keepHome = false,
  ) {}

  private async rpcGetJson<T = any>(urlPath: string): Promise<T> {
    const text = await httpGetText(`http://127.0.0.1:${this.rpcPort}${urlPath}`);
    return JSON.parse(text || '{}') as T;
  }

  async health(): Promise<{ ok?: boolean; ready?: boolean }> {
    return this.rpcGetJson('/health');
  }

  async snap(): Promise<any> {
    return this.rpcGetJson('/snap');
  }

  async renderReport(): Promise<any> {
    return this.rpcGetJson('/render');
  }

  async act(verb: string, arg = '', a = 0, b = 0): Promise<void> {
    await httpPostJson(this.rpcPort, '/act', { verb, arg, a, b });
  }

  async waitUntil<T>(
    predicate: () => Promise<T | null | undefined | false>,
    timeoutMs = 15_000,
    label = 'peer condition',
    intervalMs = 120,
  ): Promise<T> {
    const deadline = Date.now() + timeoutMs * WAIT_FACTOR;
    let lastErr: unknown = null;
    while (Date.now() <= deadline) {
      try {
        const val = await predicate();
        if (val !== null && val !== undefined && val !== false) return val as T;
      } catch (err) {
        lastErr = err;
      }
      await sleep(intervalMs);
    }
    throw new Error(
      `Peer timed out after ${timeoutMs * WAIT_FACTOR}ms waiting for ${label}${lastErr ? ` (${String(lastErr)})` : ''}`,
    );
  }

  async loginExisting(opts: {
    account: string;
    password?: string;
    charIndex?: number;
  }): Promise<void> {
    const pwd = opts.password ?? 'pass1234';
    await this.act('session_account', opts.account);
    await this.act('session_password', pwd);
    await sleep(80);
    await this.act('session_login');
    await this.waitUntil(
      async () => ((await this.snap())?.session?.screen === 'select' ? true : null),
      12_000,
      'peer character select',
    );
    if (opts.charIndex !== undefined) {
      await this.act('session_select_char', '', opts.charIndex);
      await sleep(80);
    }
    await this.act('session_enter_char');
    await this.waitUntil(
      async () => ((await this.snap())?.inGame ? true : null),
      15_000,
      'peer inGame',
    );
  }

  async registerAndEnter(opts: {
    account: string;
    password?: string;
    charName: string;
    archetype?: string;
  }): Promise<void> {
    const pwd = opts.password ?? 'pass1234';
    await this.act('session_account', opts.account);
    await this.act('session_password', pwd);
    await sleep(80);
    await this.act('session_register');
    await this.waitUntil(
      async () => {
        const scr = (await this.snap())?.session?.screen;
        return scr === 'select' || scr === 'create' ? scr : null;
      },
      12_000,
      'peer register select/create',
    );
    if ((await this.snap())?.session?.screen === 'select') {
      await this.act('session_open_create');
      await sleep(120);
    }
    if (opts.archetype) {
      await this.act('session_archetype', opts.archetype);
    }
    await this.act('session_char_name', opts.charName);
    await sleep(80);
    await this.act('session_create_submit');
    await this.waitUntil(
      async () => {
        const st = await this.snap();
        if (st?.inGame) return 'game';
        return st?.session?.screen === 'select' ? 'select' : null;
      },
      12_000,
      'peer character created',
    );
    if (!(await this.snap())?.inGame) {
      await this.act('session_enter_char');
    }
    await this.waitUntil(
      async () => ((await this.snap())?.inGame ? true : null),
      15_000,
      'peer entered world',
    );
  }

  close(): void {
    try {
      if (this.proc.pid) {
        process.kill(-this.proc.pid, 'SIGKILL');
      } else {
        this.proc.kill('SIGKILL');
      }
    } catch {
      try {
        this.proc.kill('SIGKILL');
      } catch {
        // already gone
      }
    }
    if (this.keepHome) return;
    try {
      rmSync(this.homeDir, { recursive: true, force: true, maxRetries: 5, retryDelay: 120 });
    } catch {
      // ignore cleanup race with the exiting process
    }
  }
}

/** A key of a 3.0 page wherever it is: choices, list, cards or foot. */
export function v3Key(page: any, id: string): any {
  const keys = [
    ...(page.choices ?? []).flatMap((choice: any) => choice.keys),
    ...(page.picks ?? []).map((pick: any) => pick.key),
    ...(page.cards ?? []).flatMap((card: any) => card.keys),
    ...(page.foot ?? []),
  ];
  return keys.find((key: any) => key.id === id);
}

/** Every text of a 3.0 page: its own lines and those of its cards. */
export function v3Text(page: any): string {
  const cards = (page.cards ?? []).flatMap((card: any) => [{ text: card.title }, { text: card.badge }, ...card.lines]);
  return [...(page.lines ?? []), ...cards].map((line: any) => line.text).join('\n');
}

type V3Affix = { id: string; label: string; value: number; unit: string; is_gold: boolean };

/** A character's 3.0 record as the server stores it: pieces with their own lines, and stacks. */
export function v3Record(goods: {
  pieces?: { name: string; tier: string; level: number; slot?: number; affixes?: V3Affix[] }[];
  stacks?: { name: string; category: string; quantity: number }[];
  /** The ids of the titles that were won, and the one that is worn. */
  titles?: string[];
  worn?: string;
}): unknown {
  let uid = 0;
  const equip_bag = (goods.pieces ?? []).map((piece) => ({
    item_uid: (uid += 1),
    name: piece.name,
    slot_kind: piece.slot ?? 0, // 武器
    tier: piece.tier,
    level: piece.level,
    enhance_stars: 0,
    affixes: piece.affixes ?? [],
    temp_enchant: null,
  }));
  const item_bag = (goods.stacks ?? []).map((stack) => ({
    item_uid: (uid += 1),
    bound: false,
    mount_affixes: [],
    ...stack,
  }));
  return {
    bag: { next_uid: uid, equip_bag, item_bag, stalled_equips: {} },
    filter_rule: {
      auto_recycle_enabled: false,
      min_affix_count: 0,
      min_gold_affixes: 0,
      always_keep_min_tier: 'immortal',
    },
    soft_pity: { gold_equip_dry: 0, enhance_gem_dry: 0, rare_consumable_dry: 0 },
    gacha_pity: { mythic_pity: 0, rare_pity: 0, total_pulls: 0 },
    titles: {
      equipped_title_id: goods.worn ?? null,
      owned: (goods.titles ?? []).map((id) => ({ id, unlocked_at_ms: 1, expires_at_ms: 0 })),
    },
  };
}

/** The seeder knows no 3.0 goods; they go straight into the save before the server starts. */
function writeV3Records(dbPath: string, records: Record<string, unknown>): void {
  const { DatabaseSync } = process.getBuiltinModule('node:sqlite');
  const db = new DatabaseSync(dbPath);
  try {
    const put = db.prepare('UPDATE characters SET v3 = ? WHERE name = ?');
    for (const [name, record] of Object.entries(records)) {
      const { changes } = put.run(JSON.stringify(record), name);
      if (Number(changes) !== 1) throw new Error(`no character ${name} to give 3.0 goods to`);
    }
  } finally {
    db.close();
  }
}

export interface StartHarnessOptions {
  worldFixture?: string;
  worldJson?: Record<string, unknown>;
  defaultPassword?: string;
  recordSlug?: string;
  /** What characters of `worldJson` own in 3.0's own bag, by name; see `v3Record`. */
  v3Records?: Record<string, unknown>;
  /**
   * 单机版 suites: start no host game server and reverse no port, so the app
   * has no server to reach but its own embedded one. The online socket
   * points at a free host port nothing listens on.
   */
  noHostServer?: boolean;
}

export class MobileDeviceHarness {
  private readonly scriptErrors: string[] = [];
  public readonly adbBin = resolveAdbBin();
  public readonly serial = resolveSerial();
  private serverProc: ChildProcess | null = null;
  private serverBinPath = '';
  private dataDirPath = '';
  private dbPath = '';
  private debugClockUnixMs: number | null = null;
  private debugRandomSeed: number | null = null;
  private tempDir: string | null = null;
  public wsPort = 0;
  private rpcPort = 0;
  private noHostServer = false;
  private peers: GodotPeerClient[] = [];
  private headlessClient: GodotPeerClient | null = null;
  /** Godot draws without a window only for an editor that listens here. */
  private editorEar: net.Server | null = null;
  private activeRecordSlug: string | null = null;
  private recordProc: ChildProcess | null = null;
  private recordSegments: string[] = [];

  adb(...args: string[]): string {
    if (HEADLESS) return this.headlessAdb(args);
    return execFileSync(this.adbBin, ['-s', this.serial, ...args], {
      encoding: 'utf8',
    }).trim();
  }

  /** What a device command means for the headless client; the rest is for devices only. */
  private headlessAdb(args: string[]): string {
    const [shell, tool, kind, ...rest] = args;
    if (shell !== 'shell' || tool !== 'input') return '';
    const post = (urlPath: string, body: unknown) =>
      execFileSync('curl', [
        '-sS', '-X', 'POST', '--data-binary', JSON.stringify(body),
        `http://127.0.0.1:${this.rpcPort}${urlPath}`,
      ]);
    if (kind === 'keyevent' && rest[0] === '4') post('/back', {});
    if (kind === 'tap' || kind === 'swipe') {
      const [x, y, x1 = x, y1 = y, ms = '35'] = rest;
      post('/fill_input', { hudId: 'ui.sim_swipe', value: [x, y, x1, y1, ms].join(',') });
      // `adb shell input` also returns when the finger is up again.
      execFileSync('sleep', [String((Number(ms) + 40) / 1000)]);
    }
    return '';
  }

  private spawnServerProcess(): ChildProcess {
    const args = [
      '--ws-plain-bind',
      `127.0.0.1:${this.wsPort}`,
      '--data',
      this.dataDirPath,
      '--storage-url',
      `sqlite:${this.dbPath}`,
      '--debug-simulation',
    ];
    if (this.debugClockUnixMs !== null) {
      args.push('--debug-clock-unix-ms', String(this.debugClockUnixMs));
    }
    if (this.debugRandomSeed !== null) {
      args.push('--debug-random-seed', String(this.debugRandomSeed));
    }
    return spawn(this.serverBinPath, args, {
      env: {
        ...process.env,
        XLQY_WEB_ORIGINS: APP_ORIGIN,
      },
      stdio: 'ignore',
    });
  }

  async start(opts: StartHarnessOptions = {}): Promise<void> {
    const repoRoot = path.resolve(import.meta.dirname, '..', '..', '..');
    this.dataDirPath = path.join(repoRoot, 'data');
    this.tempDir = mkdtempSync(path.join(tmpdir(), 'xlqy-mobile-e2e-'));

    const externalPort = process.env.XLQY_E2E_WS_PORT
      ? Number(process.env.XLQY_E2E_WS_PORT)
      : null;

    if (opts.noHostServer) {
      this.noHostServer = true;
      this.wsPort = await findFreePort();
    } else if (externalPort && !opts.worldFixture && !opts.worldJson) {
      this.wsPort = externalPort;
      await waitTcpReady('127.0.0.1', this.wsPort, 5_000);
    } else {
      this.serverBinPath =
        process.env.XLQY_SERVER_BIN ||
        path.join(repoRoot, 'server', 'target', 'release', 'server');
      if (!existsSync(this.serverBinPath)) {
        throw new Error(`Release game server binary missing at ${this.serverBinPath}`);
      }
      this.wsPort = await findFreePort();
      const nsTag = Math.random().toString(36).slice(2, 10);
      this.dbPath = path.join(this.tempDir, `xlqy3_e2e_${nsTag}.sqlite3`);

      if (opts.worldFixture || opts.worldJson) {
        const seederBin = path.join(
          repoRoot,
          'server',
          'target',
          'release',
          'examples',
          'seed_test_world',
        );
        if (!existsSync(seederBin)) {
          throw new Error(`seed_test_world binary missing at ${seederBin}`);
        }
        const declPath = opts.worldFixture
          ? path.isAbsolute(opts.worldFixture)
            ? opts.worldFixture
            : path.join(
                repoRoot,
                'server',
                'crates',
                'test-world',
                'tests',
                'fixtures',
                opts.worldFixture,
              )
          : path.join(this.tempDir, 'inline.world.json');
        if (opts.worldJson) {
          writeFileSync(declPath, JSON.stringify(opts.worldJson, null, 2));
        }
        const provPath = path.join(this.tempDir, 'provenance.json');
        const defaultPwd = opts.defaultPassword ?? 'pass1234';
        execFileSync(
          seederBin,
          [
            this.dataDirPath,
            declPath,
            provPath,
            `sqlite:${this.dbPath}`,
            defaultPwd,
            'mobile-e2e',
          ],
          {
            env: { ...process.env, XLQY_E2E_PASSWORD: defaultPwd },
            encoding: 'utf8',
          },
        );
        const prov = JSON.parse(readFileSync(provPath, 'utf8'));
        if (prov?.clock?.kind === 'controlled' && typeof prov.clock.unix_ms === 'number') {
          this.debugClockUnixMs = prov.clock.unix_ms;
        }
        if (typeof prov?.random_seed === 'number') {
          this.debugRandomSeed = prov.random_seed;
        }
        if (opts.v3Records) writeV3Records(this.dbPath, opts.v3Records);
      }

      this.serverProc = this.spawnServerProcess();
      await waitTcpReady('127.0.0.1', this.wsPort, 25_000);
    }

    this.rpcPort = await findFreePort();
    if (!this.noHostServer) {
      this.adb('reverse', `tcp:${this.wsPort}`, `tcp:${this.wsPort}`);
    }

    if (opts.recordSlug && process.env.XLQY_RECORD_DIR) {
      await this.startRecording(opts.recordSlug);
    }
  }

  async restartServerInPlace(): Promise<void> {
    if (!this.serverProc) {
      throw new Error('Cannot restart external server');
    }
    const oldProc = this.serverProc;
    this.serverProc = null;
    await new Promise<void>((resolve) => {
      oldProc.once('exit', () => resolve());
      oldProc.kill('SIGTERM');
      setTimeout(() => {
        try {
          oldProc.kill('SIGKILL');
        } catch {
          // ignore
        }
      }, 3_000);
    });
    this.serverProc = this.spawnServerProcess();
    await waitTcpReady('127.0.0.1', this.wsPort, 25_000);
    this.adb('reverse', `tcp:${this.wsPort}`, `tcp:${this.wsPort}`);
  }

  async advanceServerClock(ms: number): Promise<void> {
    const code = await httpPostEmpty(
      '127.0.0.1',
      this.wsPort,
      `/debug/simulation/advance/${Math.max(1, Math.round(ms))}`,
    );
    if (code !== 204) {
      throw new Error(`Expected 204 advancing simulation clock, got ${code}`);
    }
  }

  async debugSimPost(pathWithQuery: string): Promise<void> {
    const code = await httpPostEmpty('127.0.0.1', this.wsPort, pathWithQuery);
    if (code < 200 || code >= 300) {
      throw new Error(`Expected 2xx on ${pathWithQuery}, got HTTP ${code}`);
    }
  }

  /**
   * Starts a second player: headless Godot on the host with this repo's Godot
   * project and its host GDExtension build (`mobile/scripts/prepare-godot-android.sh`).
   * Each peer gets its own HOME, so its `user://` data never touches a real profile.
   */
  async spawnPeer(): Promise<GodotPeerClient> {
    return this.spawnHeadlessClient(await findFreePort());
  }

  /** `app`: where the player under test keeps its files between two starts. */
  private async spawnHeadlessClient(
    firstPort: number,
    app?: { home: string; anyScreen: boolean; probeVersion?: string },
  ): Promise<GodotPeerClient> {
    const repoRoot = path.resolve(import.meta.dirname, '..', '..', '..');
    const projectDir = path.join(repoRoot, 'mobile', 'godot');
    const hostLib = path.join(projectDir, 'bin', 'libxlqy_godot.dylib');
    if (process.platform === 'darwin' && !existsSync(hostLib)) {
      throw new Error(
        `Host GDExtension missing at ${hostLib}; run mobile/scripts/prepare-godot-android.sh`,
      );
    }
    const godotBin = resolveGodotBin();
    const assetsDir = process.env.XLQY_E2E_ASSETS ?? path.join(repoRoot, 'assets');
    const display = app && DRAWN ? await this.drawnDisplay() : ['--headless'];
    let lastErr: unknown = null;
    for (let tryIdx = 0; tryIdx < 2; tryIdx++) {
      const rpcPort = tryIdx === 0 ? firstPort : await findFreePort();
      const homeDir = app?.home ?? mkdtempSync(path.join(tmpdir(), 'xlqy-peer-godot-'));
      const logPath = path.join(homeDir, 'godot.log');
      const logFd = openSync(logPath, 'a');
      const args = [
        ...display,
        '--path',
        projectDir,
        '--',
        `--xlqy-ws=ws://127.0.0.1:${this.wsPort}/ws`,
        `--xlqy-e2e-port=${rpcPort}`,
      ];
      if (existsSync(assetsDir)) {
        args.push(`--xlqy-assets-dir=${assetsDir}`);
      }
      if (app) args.push(`--xlqy-files-dir=${path.join(app.home, 'files')}`);
      // Match the Android test Activity so the real server sees the requested login version.
      if (app?.probeVersion) args.push(`--xlqy-probe-version=${app.probeVersion}`);
      const proc = spawn(godotBin, args, {
        env: { ...process.env, HOME: homeDir },
        stdio: ['ignore', logFd, logFd],
        detached: true,
      });
      closeSync(logFd);
      const peer = new GodotPeerClient(proc, homeDir, rpcPort, logPath, Boolean(app));
      try {
        await peer.waitUntil(
          async () => {
            const snap = await peer.snap();
            const screen = snap?.session?.screen;
            if (app?.anyScreen) return screen ? true : null;
            return snap?.session?.versionGate === 'ok' && screen === 'login' ? true : null;
          },
          45_000,
          'Godot peer login screen',
        );
        this.peers.push(peer);
        return peer;
      } catch (err) {
        lastErr = err;
        let tail = '';
        try {
          tail = readFileSync(logPath, 'utf8').split('\n').slice(-15).join('\n');
        } catch {
          // no log
        }
        peer.close();
        if (tail) {
          lastErr = new Error(`${String(err)}\n--- godot peer log ---\n${tail}`);
        }
        await sleep(500);
      }
    }
    throw lastErr ?? new Error('Failed to start the Godot peer');
  }

  /** Runs a script in a drawing Godot of its own until it quits; returns its log. */
  async runDrawn(script: string): Promise<string> {
    const project = path.resolve(import.meta.dirname, '..', '..', 'godot');
    const args = [...(await this.drawnDisplay(script)), '--path', project];
    return execFileSync(resolveGodotBin(), args, { encoding: 'utf8', timeout: 90_000 });
  }

  private async drawnDisplay(script = 'hud_watch.gd'): Promise<string[]> {
    if (!this.editorEar) {
      const ear = net.createServer((sock) => sock.on('error', () => {}).resume());
      await new Promise<void>((done) => ear.listen(0, '127.0.0.1', done));
      this.editorEar = ear;
    }
    const { port } = this.editorEar.address() as net.AddressInfo;
    return [
      ...['--embedded', '--display-driver', 'embedded', '--rendering-driver', 'opengl3'],
      ...['--audio-driver', 'Dummy', '--remote-debug', `tcp://127.0.0.1:${port}`],
      ...['--script', path.join(import.meta.dirname, script)],
    ];
  }

  /** What `hud_watch.gd` has seen since the start, one entry for each look. */
  watched(): HudLook[] {
    const log = readFileSync(this.headlessClient!.logPath, 'utf8');
    return [...log.matchAll(/^\[watch\] (.*)$/gm)].map((line) => JSON.parse(line[1]));
  }

  private spawnRecordSegment(slug: string, segIdx: number): void {
    if (this.activeRecordSlug !== slug) return;
    const remotePath = `/sdcard/${slug}_seg${segIdx}.mp4`;
    this.adb('shell', 'rm', '-f', remotePath);
    this.recordSegments.push(remotePath);
    const proc = spawn(
      this.adbBin,
      [
        '-s',
        this.serial,
        'shell',
        'screenrecord',
        '--size',
        '1920x864',
        '--bit-rate',
        '6000000',
        '--time-limit',
        '175',
        remotePath,
      ],
      { stdio: 'ignore' },
    );
    this.recordProc = proc;
    proc.on('exit', () => {
      if (this.activeRecordSlug === slug && this.recordProc === proc) {
        this.spawnRecordSegment(slug, segIdx + 1);
      }
    });
  }

  async startRecording(slug: string): Promise<void> {
    if (this.activeRecordSlug) {
      await this.stopRecording();
    }
    this.activeRecordSlug = slug;
    this.recordSegments = [];
    try {
      this.adb('shell', 'sh -c "kill -2 $(pidof screenrecord) 2>/dev/null || true"');
    } catch {
      // ignore
    }
    await sleep(250);
    this.spawnRecordSegment(slug, 0);
  }

  async stopRecording(explicitOutDir?: string): Promise<string | null> {
    const slug = this.activeRecordSlug;
    if (!slug) return null;
    this.activeRecordSlug = null;
    const segments = [...this.recordSegments];
    this.recordSegments = [];

    try {
      this.adb('shell', 'sh -c "kill -2 $(pidof screenrecord) 2>/dev/null || true"');
    } catch {
      // ignore
    }
    for (let i = 0; i < 25; i++) {
      const running = this.adb('shell', 'sh -c "pidof screenrecord || true"');
      if (!running) break;
      await sleep(150);
    }
    await sleep(300);
    if (this.recordProc) {
      try {
        this.recordProc.kill('SIGTERM');
      } catch {
        // ignore
      }
      this.recordProc = null;
    }

    const outDir = explicitOutDir || process.env.XLQY_RECORD_DIR;
    if (!outDir || !this.tempDir || segments.length === 0) {
      return null;
    }
    mkdirSync(outDir, { recursive: true });
    const localSegs: string[] = [];
    for (let i = 0; i < segments.length; i++) {
      const remote = segments[i];
      const local = path.join(this.tempDir, `${slug}_seg${i}.mp4`);
      try {
        this.adb('pull', remote, local);
        localSegs.push(local);
      } catch {
        // ignore empty trailing segment if rotated at exact stop moment
      }
      try {
        this.adb('shell', 'rm', '-f', remote);
      } catch {
        // ignore
      }
    }
    if (localSegs.length === 0) return null;

    const finalMp4 = path.join(outDir, `${slug}.mp4`);
    const ffmpeg = resolveFfmpegBin();
    if (localSegs.length === 1) {
      execFileSync(
        ffmpeg,
        [
          '-y',
          '-i',
          localSegs[0],
          '-vf',
          'scale=1920:864',
          '-r',
          '30',
          '-c:v',
          'libx264',
          '-preset',
          'fast',
          '-crf',
          '23',
          '-pix_fmt',
          'yuv420p',
          '-movflags',
          '+faststart',
          finalMp4,
        ],
        { stdio: 'ignore' },
      );
    } else {
      const listPath = path.join(this.tempDir, `${slug}_concat.txt`);
      writeFileSync(
        listPath,
        localSegs.map((p) => `file '${p.replace(/'/g, "'\\''")}'`).join('\n') + '\n',
      );
      execFileSync(
        ffmpeg,
        [
          '-y',
          '-f',
          'concat',
          '-safe',
          '0',
          '-i',
          listPath,
          '-vf',
          'scale=1920:864',
          '-r',
          '30',
          '-c:v',
          'libx264',
          '-preset',
          'fast',
          '-crf',
          '23',
          '-pix_fmt',
          'yuv420p',
          '-movflags',
          '+faststart',
          finalMp4,
        ],
        { stdio: 'ignore' },
      );
    }
    return finalMp4;
  }

  /**
   * Script errors of the app since the last question. The engine goes on after
   * one, and the release engine does not even print it: only a suite can tell.
   */
  private async collectScriptErrors(): Promise<void> {
    if (this.rpcPort <= 0) return;
    try {
      this.scriptErrors.push(...(await this.rpcGetJson<string[]>('/script_errors')));
    } catch {
      // The app is not running.
    }
  }

  /** Ends the test; fails when the app, or a peer, had a script error. */
  async stop(): Promise<void> {
    await this.collectScriptErrors();
    for (const peer of this.peers) this.scriptErrors.push(...scriptErrorsIn(peer.logPath));
    await this.shutDown();
    const errors = this.scriptErrors.splice(0);
    if (errors.length > 0) throw new Error(`Script errors:\n${[...new Set(errors)].join('\n')}`);
  }

  private async shutDown(): Promise<void> {
    if (this.activeRecordSlug) {
      try {
        await this.stopRecording();
      } catch {
        // ignore recording teardown errors
      }
    }
    for (const p of this.peers.splice(0)) {
      p.close();
    }
    this.editorEar?.close();
    this.editorEar = null;
    if (this.rpcPort > 0) {
      try {
        this.adb('forward', '--remove', `tcp:${this.rpcPort}`);
      } catch {
        // ignore
      }
    }
    if (this.wsPort > 0 && !this.noHostServer) {
      try {
        this.adb('reverse', '--remove', `tcp:${this.wsPort}`);
      } catch {
        // ignore
      }
    }
    if (this.serverProc) {
      const sp = this.serverProc;
      this.serverProc = null;
      await new Promise<void>((resolve) => {
        sp.once('exit', () => resolve());
        sp.kill('SIGTERM');
        setTimeout(() => {
          try {
            sp.kill('SIGKILL');
          } catch {
            // ignore
          }
          resolve();
        }, 2_000);
      });
    }
    if (this.tempDir) {
      try {
        rmSync(this.tempDir, {
          recursive: true,
          force: true,
          maxRetries: 5,
          retryDelay: 120,
        });
      } catch {
        // ignore transient sqlite shm cleanup race
      }
      this.tempDir = null;
    }
  }

  adbReverse(devicePort: number, hostPort: number = devicePort): void {
    this.adb('reverse', `tcp:${devicePort}`, `tcp:${hostPort}`);
  }

  /**
   * Block until the device is attached again. After the adb server restarts,
   * an emulator is back at once but a USB phone reconnects a moment later.
   */
  waitForDevice(timeoutMs = 60_000): void {
    execFileSync(this.adbBin, ['-s', this.serial, 'wait-for-device'], {
      timeout: timeoutMs,
      stdio: 'ignore',
    });
  }

  private async rpcGetJson<T = any>(urlPath: string): Promise<T> {
    const text = await httpGetText(`http://127.0.0.1:${this.rpcPort}${urlPath}`);
    return JSON.parse(text || '{}') as T;
  }

  private async rpcPostJson<T = any>(urlPath: string, payload: unknown): Promise<T> {
    return httpPostJson(this.rpcPort, urlPath, payload) as Promise<T>;
  }

  async launchApp(
    opts: {
      clearData?: boolean;
      skipWaitLogin?: boolean;
      /** A tap on the icon: what is left of the app before stays. Device only. */
      reopen?: boolean;
      intentExtras?: Record<string, string>;
    } = {},
  ): Promise<number> {
    await this.collectScriptErrors();
    if (HEADLESS) {
      const began = Date.now();
      this.headlessClient?.close();
      const home = path.join(this.tempDir!, 'app');
      if (opts.clearData) rmSync(home, { recursive: true, force: true });
      mkdirSync(path.join(home, 'files'), { recursive: true });
      this.headlessClient = await this.spawnHeadlessClient(await findFreePort(), {
        home,
        anyScreen: Boolean(opts.skipWaitLogin),
        probeVersion: opts.intentExtras?.probe_version?.trim(),
      });
      this.rpcPort = this.headlessClient.rpcPort;
      if (!opts.skipWaitLogin) await this.waitForHud('login.panel', 30_000);
      return Date.now() - began;
    }
    this.adb('shell', 'input', 'keyevent', '224');
    this.adb('shell', 'wm', 'dismiss-keyguard');
    if (!opts.reopen) this.adb('shell', 'am', 'force-stop', APP_PKG);
    // Android's crash window (suite 16 installs a broken build on purpose)
    // stays in front of the next start and takes its first tap.
    this.adb('shell', 'am', 'broadcast', '-a', 'android.intent.action.CLOSE_SYSTEM_DIALOGS');
    if (opts.clearData) {
      this.adb('shell', 'pm', 'clear', APP_PKG);
    }
    await sleep(250);
    if (!this.noHostServer) {
      this.adb('reverse', `tcp:${this.wsPort}`, `tcp:${this.wsPort}`);
    }
    this.adb('forward', `tcp:${this.rpcPort}`, 'tcp:19777');

    const extraArgs: string[] = [];
    if (opts.intentExtras) {
      for (const [k, v] of Object.entries(opts.intentExtras)) {
        extraArgs.push('--es', k, v);
      }
    }

    const t0 = Date.now();
    this.adb(
      'shell',
      'am',
      'start',
      '-W',
      '-n',
      APP_ACTIVITY,
      '--es',
      'ws',
      `ws://127.0.0.1:${this.wsPort}/ws`,
      '--es',
      'http',
      APP_ORIGIN,
      '--es',
      'e2e_port',
      '19777',
      '--es',
      'debug',
      '1',
      ...extraArgs,
    );

    let rpcReady = false;
    let otherOwner: string | null = null;
    for (const until = Date.now() + 40_000 * WAIT_FACTOR; Date.now() < until; ) {
      try {
        const h = await this.rpcGetJson<{ ok?: boolean; ready?: boolean; package?: string }>(
          '/health',
        );
        if (h?.ok && h.package !== APP_PKG) {
          // Another debug build on the device holds the port: never drive it.
          otherOwner = h.package || 'an older build';
        } else if (h?.ok && h?.ready) {
          rpcReady = true;
          break;
        }
      } catch {
        // wait for native Godot E2E HTTP listener
      }
      await sleep(220);
    }
    if (!rpcReady && otherOwner) {
      throw new Error(`E2E port 19777 belongs to ${otherOwner}, not ${APP_PKG}; stop that app first`);
    }
    if (!rpcReady) {
      throw new Error('Failed to connect to native Godot E2E RPC on tcp:19777');
    }

    if (!opts.skipWaitLogin) {
      await this.waitForHud('login.panel', 30_000);
    }
    return Date.now() - t0;
  }

  async eval<T = any>(expression: string): Promise<T> {
    const [hudData, render, snap, health] = await Promise.all([
      this.rpcGetJson<{
        rects?: Record<string, [number, number, number, number]>;
        texts?: Record<string, string>;
      }>('/hud'),
      this.rpcGetJson<any>('/render'),
      this.rpcGetJson<any>('/snap'),
      this.rpcGetJson<any>('/health'),
    ]);
    const rects = hudData.rects ?? {};
    const texts = hudData.texts ?? {};
    const vw = Number(render.viewportWidth || 1920);
    const vh = Number(render.viewportHeight || 864);
    const pendingOps: Array<Promise<any>> = [];

    const makeEl = (hudId: string, rect: [number, number, number, number]) => {
      let valStr = texts[hudId] ?? '';
      return {
        textContent: valStr,
        complete: true,
        naturalWidth: Math.round(rect[2]),
        naturalHeight: Math.round(rect[3]),
        getAttribute: (attr: string) => (attr === 'data-hud-id' ? hudId : null),
        getBoundingClientRect: () => ({
          left: rect[0],
          top: rect[1],
          width: rect[2],
          height: rect[3],
        }),
        scrollIntoView: () => {},
        dispatchEvent: () => true,
        get value() {
          return valStr;
        },
        set value(next: string) {
          valStr = String(next);
          pendingOps.push(httpPostJson(rpcPort, '/fill_input', { hudId, value: valStr }));
        },
      };
    };
    const rpcPort = this.rpcPort;

    const fakeDoc = {
      querySelector: (sel: string) => {
        const m = /\[data-hud-id="([^"]+)"\]/.exec(sel);
        if (m) {
          const id = m[1];
          const r = rects[id];
          return r ? makeEl(id, r) : null;
        }
        if (sel === '#game') {
          return {
            getBoundingClientRect: () => ({ left: 0, top: 0, width: vw, height: vh }),
          };
        }
        if (sel === '.xm-pregame-bg') {
          return rects['login.panel'] || rects['select.panel'] || rects['create.sect_panel']
            ? { complete: true, naturalWidth: 1280, naturalHeight: 720 }
            : null;
        }
        if (sel === '.xm-hero-sprite') {
          return rects['select.panel'] || rects['create.sect_panel']
            ? { complete: true, naturalWidth: 512, naturalHeight: 512 }
            : null;
        }
        return null;
      },
      querySelectorAll: (sel: string) => {
        if (sel === '[data-hud-id]') {
          return Object.entries(rects).map(([id, r]) => makeEl(id, r));
        }
        const single = fakeDoc.querySelector(sel);
        return single ? [single] : [];
      },
    };

    const fakeStorage = {
      setItem: (k: string, v: string) => {
        if (k === 'xlqy.stored-login') {
          pendingOps.push(this.rpcPostJson('/stored_login', { value: String(v) }));
        }
      },
      removeItem: (k: string) => {
        if (k === 'xlqy.stored-login') {
          pendingOps.push(this.rpcPostJson('/stored_login', { value: null }));
        }
      },
    };

    const fakeFetch = async (url: string, init?: any) => {
      const check = await this.rpcGetJson<{
        fullStatus: number;
        rangeStatus: number;
        acceptRanges: string;
        contentRange: string;
        byteLen: number;
        magic: string;
      }>('/pack_check');
      const hasRange = Boolean(init?.headers?.Range || init?.headers?.range);
      if (hasRange || url.includes('content-index.bin')) {
        const bytes = new Uint8Array([...(check.magic || '')].map((c) => c.charCodeAt(0)));
        return {
          status: check.rangeStatus,
          headers: {
            get: (h: string) => {
              const lower = h.toLowerCase();
              if (lower === 'content-range') return check.contentRange;
              if (lower === 'accept-ranges') return check.acceptRanges;
              return null;
            },
          },
          arrayBuffer: async () => bytes.buffer,
        };
      }
      return {
        status: check.fullStatus,
        headers: { get: () => null },
        arrayBuffer: async () => new ArrayBuffer(0),
      };
    };

    const fakeWin: any = {
      innerWidth: vw,
      innerHeight: vh,
      devicePixelRatio: 1,
      xlqy_ready: true,
      xlqy_render: () => render,
      xlqy_cmd: (cmd: string) => {
        pendingOps.push(this.rpcPostJson('/cmd', { cmd }));
      },
      __xlqyMobile: {
        poll: () => snap,
        act: (verb: string, arg = '', a = 0, b = 0) => {
          pendingOps.push(this.rpcPostJson('/act', { verb, arg, a, b }));
        },
      },
      // The APK is complete: there is no updater, only the bundled release.
      XlqyUpdater: {
        currentRelease: () => String(health?.release || ''),
      },
      requestAnimationFrame: (cb: (t: number) => void) => setTimeout(() => cb(Date.now()), 16),
    };

    const AsyncFunction = Object.getPrototypeOf(async function () {}).constructor;
    let fn: any;
    try {
      fn = new AsyncFunction(
        'window',
        'document',
        'localStorage',
        'fetch',
        'requestAnimationFrame',
        'Event',
        `return (${expression});`,
      );
    } catch {
      const trimmed = expression.trim().replace(/;+\s*$/, '');
      const lastSemi = trimmed.lastIndexOf(';');
      const body =
        lastSemi >= 0
          ? `${trimmed.slice(0, lastSemi)}; return (${trimmed.slice(lastSemi + 1)});`
          : `${trimmed};`;
      fn = new AsyncFunction(
        'window',
        'document',
        'localStorage',
        'fetch',
        'requestAnimationFrame',
        'Event',
        body,
      );
    }
    const FakeEvent = class {
      constructor(public type: string, public opts?: any) {}
    };
    const out = await fn(
      fakeWin,
      fakeDoc,
      fakeStorage,
      fakeFetch,
      fakeWin.requestAnimationFrame,
      FakeEvent,
    );
    if (pendingOps.length > 0) {
      await Promise.all(pendingOps);
      await sleep(35);
    }
    return out as T;
  }

  /** Record main-thread frame times by part (`frame_cost.rs`); `/hud`, `/snap` and `/render` stand still meanwhile. */
  async startFrameCost(): Promise<void> {
    await this.rpcPostJson('/frame_cost/start', {});
  }

  async stopFrameCost(): Promise<Record<string, Record<string, number>>> {
    return this.rpcPostJson('/frame_cost/stop', {});
  }

  async act(verb: string, arg = '', a = 0, b = 0): Promise<void> {
    await this.rpcPostJson('/act', { verb, arg, a, b });
  }

  async fillInput(hudId: string, value: string): Promise<void> {
    if (
      hudId !== 'chat.send_ch' &&
      hudId !== 'world.sim_pinch' &&
      hudId !== 'login.account' &&
      hudId !== 'login.password' &&
      hudId !== 'create.name' &&
      hudId !== 'delete.input'
    ) {
      await this.waitForHud(hudId, 6_000);
    }
    await this.rpcPostJson('/fill_input', { hudId, value });
    await sleep(40);
  }

  /** The app's `/health`: engine, package, logic build and updater phase. */
  async health(): Promise<any> {
    return this.rpcGetJson('/health');
  }

  /** Asks the app for an error (`provoke_errors` in `e2e_rpc.rs`). */
  async provoke(kind: 'error' | 'panic', words: string): Promise<void> {
    await this.rpcPostJson('/provoke', { kind, words });
  }

  assertNoJsExceptions(): void {
    // Native Godot + Rust client runs zero JavaScript / WebView; `stop` fails
    // on the errors of the Godot scripts.
  }

  async waitUntil<T>(
    predicate: () => Promise<T | null | undefined | false>,
    timeoutMs = 15_000,
    label = 'condition',
    intervalMs = 120,
  ): Promise<T> {
    const deadline = Date.now() + timeoutMs * WAIT_FACTOR;
    let lastErr: unknown = null;
    while (Date.now() <= deadline) {
      try {
        const val = await predicate();
        if (val !== null && val !== undefined && val !== false) return val as T;
      } catch (err) {
        lastErr = err;
      }
      await sleep(intervalMs);
    }
    throw new Error(
      `Timed out after ${timeoutMs * WAIT_FACTOR}ms waiting for ${label}${lastErr ? ` (${String(lastErr)})` : ''}`,
    );
  }

  async snap(): Promise<any> {
    return this.rpcGetJson('/snap');
  }

  async renderReport(): Promise<any> {
    return this.rpcGetJson('/render');
  }

  /** The 3.0 page on the screen (`v3_pages/page.rs`). */
  async v3Page(): Promise<any> {
    return (await this.snap())?.v3Page ?? null;
  }

  async v3PageWhen(ready: (page: any) => boolean, label: string, timeoutMs = 8_000): Promise<any> {
    return this.waitUntil(
      async () => {
        const page = await this.v3Page();
        return page && ready(page) ? page : null;
      },
      timeoutMs,
      label,
    );
  }

  /** Taps a key of the 3.0 page once it can be pressed. */
  async tapV3(id: string): Promise<void> {
    await this.v3PageWhen((page) => v3Key(page, id)?.off === false, `${id} can be pressed`);
    await this.tapHud(id);
  }

  async hudMap(): Promise<Record<string, [number, number, number, number]>> {
    const data = await this.rpcGetJson<{ rects?: Record<string, [number, number, number, number]> }>(
      '/hud',
    );
    return data.rects ?? {};
  }

  /** Text of each HUD element; an image reports its loaded size ("128x160") or "". */
  async hudTexts(): Promise<Record<string, string>> {
    const data = await this.rpcGetJson<{ texts?: Record<string, string> }>('/hud');
    return data.texts ?? {};
  }

  async waitForHud(hudId: string, timeoutMs = 10_000): Promise<[number, number, number, number]> {
    let scrollRequested = false;
    return this.waitUntil(
      async () => {
        const map = await this.hudMap();
        if (map[hudId]) {
          return map[hudId];
        }
        if (!scrollRequested) {
          scrollRequested = true;
          try {
            await this.rpcPostJson('/scroll_hud', { hudId });
          } catch {
            // ignore
          }
        }
        return null;
      },
      timeoutMs,
      `HUD element [${hudId}]`,
    );
  }

  async tapHud(hudId: string, timeoutMs = 10_000): Promise<[number, number, number, number]> {
    // These stand behind the 切换 key, in the place of the skills.
    if (['menu.character', 'menu.skill', 'menu.task'].includes(hudId) && !(await this.hudMap())[hudId]) {
      await this.tapHud('menu.more', timeoutMs);
    }
    let rect = await this.waitForHud(hudId, timeoutMs);
    // The places of the keys come up to 0.2 s after the state they belong to: a list that was
    // just sorted anew or scrolled still shows the old ones. Wait until the key stands still.
    for (let seen = ''; seen !== String(rect); rect = await this.waitForHud(hudId, timeoutMs)) {
      seen = String(rect);
      await sleep(250);
    }
    const px = String(Math.round(rect[0] + rect[2] * 0.5));
    const py = String(Math.round(rect[1] + rect[3] * 0.5));
    // Hold touch for 35ms (2 frames @ 60Hz) at 0px delta so Android/Godot never coalesces/drops 0ms taps under load
    this.adb('shell', 'input', 'swipe', px, py, px, py, '35');
    await sleep(45);
    return rect;
  }

  /** Wait for a system line in the strip over the open window. */
  async waitForNotice(text: string, timeoutMs = 6_000): Promise<void> {
    await this.waitUntil(
      async () =>
        (await this.hudTexts())['hud.notice']?.includes(text) && (await this.hudMap())['hud.notice']
          ? true
          : null,
      timeoutMs,
      `"${text}" over the open window`,
    );
  }

  /** The keys and texts of the open window that the strip lies over; `null` without a strip. */
  async coveredByNotice(): Promise<string[] | null> {
    const rects = await this.hudMap();
    const strip = rects['hud.notice'];
    if (!strip) return null;
    const apart = (a: number[], b: number[], axis: number) =>
      a[axis] + a[axis + 2] <= b[axis] || b[axis] + b[axis + 2] <= a[axis];
    return Object.entries(rects)
      .filter(([id]) => !/^(hud|menu|more)\.|^sheet\.[a-z_]+$/.test(id)) // the HUD is hidden, the window holds the strip
      .filter(([, rect]) => !apart(rect, strip, 0) && !apart(rect, strip, 1))
      .map(([id]) => id);
  }

  /** Tap a player or a monster where the game drew it. */
  async tapEntity(name: string, timeoutMs = 10_000): Promise<void> {
    const [x, y] = await this.waitUntil(
      async () => {
        const r = await this.renderReport();
        const body = (r.entities ?? []).find((e: any) => e.name === name);
        if (!body) return null;
        const px = Number(r.viewportWidth) / Number(r.canvasWidth);
        // The chest: a name plate or the feet may lie under something else.
        return [body.view_x * px, (body.view_y - 40) * px] as const;
      },
      timeoutMs,
      `${name} in the world`,
    );
    const at = [String(Math.round(x)), String(Math.round(y))];
    this.adb('shell', 'input', 'swipe', ...at, ...at, '35');
    await sleep(45);
  }

  async swipeHud(
    hudId: string,
    dxCss: number,
    dyCss: number,
    durationMs = 1000,
  ): Promise<void> {
    const rect = await this.waitForHud(hudId, 8_000);
    const r = await this.renderReport();
    const scale = Math.max(1, Number(r.viewportWidth || 1920) / 1280);
    const x0 = Math.round(rect[0] + rect[2] * 0.5);
    const y0 = Math.round(rect[1] + rect[3] * 0.5);
    const x1 = Math.round(x0 + dxCss * scale);
    const y1 = Math.round(y0 + dyCss * scale);
    this.adb(
      'shell',
      'input',
      'swipe',
      String(x0),
      String(y0),
      String(x1),
      String(y1),
      String(durationMs),
    );
  }

  pressBack(): void {
    this.adb('shell', 'input', 'keyevent', '4');
  }

  async eguiNodeCount(): Promise<number> {
    const report = await this.renderReport();
    return Array.isArray(report?.ui_trace?.nodes) ? report.ui_trace.nodes.length : 0;
  }

  /** 仙侣助手: changes work only after 应用设置, as on the desktop. */
  async applyAssistant(): Promise<void> {
    await sleep(250); // the last tap may still be on its way
    if ((await this.snap())?.assistant?.dirty !== true) return;
    await this.tapHud('assistant.apply');
    await this.waitUntil(
      async () => {
        const a = (await this.snap())?.assistant;
        return a?.dirty === false && !a?.saving ? true : null;
      },
      6_000,
      'assistant settings applied',
    );
  }

  /**
   * Wait until `id` is drawn where it stands. A debug spawn takes over the id of
   * the one before it, and the phone lets it glide over from that one's place.
   */
  async drawnInPlace(id: string): Promise<void> {
    await this.waitUntil(
      async () => {
        const r = await this.renderReport();
        const e = (r.entities ?? []).find((one: any) => one.id === id);
        if (!e) return null;
        const { min_x, min_y } = r.camera.world_viewport;
        const off = Math.hypot(min_x + e.view_x / r.camera.scale - e.x, min_y + e.view_y / r.camera.scale - e.y);
        return off < 20 ? true : null;
      },
      5_000,
      `${id} drawn in its place`,
      60,
    );
  }

  /** Ends the open conversation the way a player can: ✕ where there is one,
   * else on through the lines and out by the last choice. */
  async leaveDialogue(): Promise<void> {
    await this.waitUntil(
      async () => {
        const convo = (await this.snap())?.convo;
        if (!convo) return true;
        if (!convo.requiresResponse) return null;
        if (convo.canClose) {
          const [, top] = await this.tapHud('dialogue.close');
          if (top < 0) throw new Error(`✕ of the dialogue lies above the screen (y ${top})`);
        } else if ((convo.choices ?? []).length > 0) {
          await this.tapHud(`dialogue.choice.${convo.choices.at(-1).idx}`);
        } else await this.act('dialogue_continue');
        return null;
      },
      10_000,
      'conversation left',
      250,
    );
  }

  async loginExisting(opts: {
    account: string;
    password?: string;
    charIndex?: number;
    rememberAccount?: boolean;
    rememberLogin?: boolean;
  }): Promise<void> {
    const pwd = opts.password ?? 'pass1234';
    await this.fillInput('login.account', opts.account);
    await this.fillInput('login.password', pwd);
    await sleep(80);

    if (opts.rememberAccount !== undefined) {
      const cur = Boolean((await this.snap())?.session?.rememberAccount);
      if (cur !== opts.rememberAccount) {
        await this.tapHud('login.remember');
        await sleep(80);
      }
    }
    // On by default, as on the desktop; a suite that restarts the app and
    // wants the login page leaves it off.
    if (Boolean((await this.snap())?.session?.rememberLogin) !== (opts.rememberLogin ?? false)) {
      await this.tapHud('login.remember_login');
      await sleep(80);
    }

    await this.tapHud('login.submit');
    await this.waitUntil(
      async () => ((await this.snap())?.session?.screen === 'select' ? true : null),
      12_000,
      'character select after login',
    );
    if (opts.charIndex !== undefined) {
      await this.tapHud(`select.slot.${opts.charIndex}`);
      await sleep(100);
    }
    await this.tapHud('select.enter');
    await this.waitUntil(
      async () => {
        const [st, r] = await Promise.all([this.snap(), this.renderReport()]);
        const drawn = HEADLESS || (r.map?.background?.ready && r.player?.sprite_drawn);
        return st?.inGame && drawn ? true : null;
      },
      25_000,
      'entered world with map.background.ready + player.sprite_drawn',
    );
  }

  /** 注册新账号: fill the form and send it; ends on the login page with the account filled in. */
  async registerAccount(account: string, password: string): Promise<void> {
    await this.tapHud('login.register');
    await this.waitForHud('register.submit', 5_000);
    await this.fillInput('register.account', account);
    if ((await this.hudMap())['register.qq']) await this.fillInput('register.qq', '123456789');
    await this.fillInput('register.password', password);
    await this.fillInput('register.password_again', password);
    await sleep(150);
    await this.tapHud('register.submit');
    await this.waitUntil(
      async () => {
        const s = (await this.snap())?.session;
        const { open, sending, good, note } = s?.register ?? {};
        if (open && !sending && !good && note) throw new Error(`registration refused: ${note}`);
        return !open && s?.account === account ? true : null;
      },
      12_000,
      'account registered',
    );
  }

  async registerAndEnterGame(opts: {
    account: string;
    password?: string;
    charName: string;
    sect?: 'warrior' | 'mage' | 'taoist';
    female?: boolean;
  }): Promise<{
    bgReadyMs: number;
    playerReadyMs: number;
    sceneVisualReadyMs: number;
    allMapReadyMs: number;
  }> {
    const password = opts.password ?? 'pass1234';
    await this.registerAccount(opts.account, password);
    await this.tapHud('login.submit');
    await this.waitUntil(
      async () => {
        const scr = (await this.snap())?.session?.screen;
        return scr === 'select' || scr === 'create' ? scr : null;
      },
      12_000,
      'select or create screen after the registration',
    );

    if ((await this.snap())?.session?.screen === 'select') {
      await this.tapHud('select.create');
      await this.waitForHud('create.sect_panel', 8_000);
    }

    if (opts.sect) {
      await this.tapHud(`create.sect.${opts.sect}`);
      await sleep(120);
    }
    if (opts.female !== undefined) {
      await this.tapHud(opts.female ? 'create.gender.female' : 'create.gender.male');
      await sleep(120);
    }

    await this.eval(`(() => {
      window.xlqy_render && window.xlqy_render();
      window.__xlqyMobile.act("session_char_name", ${JSON.stringify(opts.charName)});
    })()`);
    await sleep(120);
    await this.tapHud('create.submit');

    await this.waitUntil(
      async () => {
        const scr = (await this.snap())?.session?.screen;
        return scr === 'select' || scr === 'entering' || scr === 'game' ? scr : null;
      },
      12_000,
      'character created',
    );
    if ((await this.snap())?.session?.screen === 'select') {
      await this.tapHud('select.enter');
    }

    const tEnter = Date.now();
    let bgReadyMs: number | null = null;
    let playerReadyMs: number | null = null;
    let sceneVisualReadyMs: number | null = null;
    let allMapReadyMs: number | null = null;

    await this.waitUntil(
      async () => {
        const dt = Date.now() - tEnter;
        const [st, r] = await Promise.all([this.snap(), this.renderReport()]);
        if (st?.inGame && r.map?.background?.ready && bgReadyMs === null) {
          bgReadyMs = dt;
        }
        if (st?.inGame && r.player?.sprite_drawn && playerReadyMs === null) {
          playerReadyMs = dt;
        }
        // The scene looks complete: every background tile and every map
        // object (building, tree, prop) in view is drawn from its image.
        const objects = r.map?.objects;
        if (
          st?.inGame &&
          r.map?.background?.ready &&
          r.player?.sprite_drawn &&
          (objects?.visible ?? 0) > 0 &&
          objects?.drawn === objects?.visible &&
          sceneVisualReadyMs === null
        ) {
          sceneVisualReadyMs = dt;
        }
        if (st?.inGame && r.map?.ready && r.player?.sprite_drawn) {
          allMapReadyMs = dt;
          return true;
        }
        return false;
      },
      15_000,
      'in-game map.ready + player.sprite_drawn',
      80,
    );

    return {
      bgReadyMs: bgReadyMs ?? Date.now() - tEnter,
      playerReadyMs: playerReadyMs ?? Date.now() - tEnter,
      sceneVisualReadyMs: sceneVisualReadyMs ?? allMapReadyMs!,
      allMapReadyMs: allMapReadyMs!,
    };
  }
}
