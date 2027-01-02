// A local logic-update mirror for the E2E suites (docs/mobile-redesign.md §13):
// signed `android` channel sites built with the real release tool
// (`xlqy-dist`) and the test keys `scripts/build-e2e-apk.sh` embedded in the
// E2E APK, served on loopback and reached from the device by `adb reverse`.
import { execFileSync } from 'node:child_process';
import { cpSync, createReadStream, existsSync, mkdtempSync, rmSync, statSync, writeFileSync } from 'node:fs';
import { createServer, type Server } from 'node:http';
import { homedir, tmpdir } from 'node:os';
import path from 'node:path';
import { APP_PKG, resolveGodotBin, type MobileDeviceHarness } from './harness';

const MOBILE_DIR = path.resolve(import.meta.dirname, '..', '..');
const REPO_DIR = path.resolve(MOBILE_DIR, '..');
/** `XLQY_DEFAULT_BASE_URL` of the E2E build. */
export const MIRROR_PORT = Number(process.env.XLQY_E2E_LOGIC_PORT || 17640);
const KEYS = process.env.XLQY_E2E_LOGIC_KEYS || path.join(homedir(), '.cache', 'xlqy', 'e2e-logic-keys');
const DIST = path.join(REPO_DIR, 'dist', 'target', 'release', 'xlqy-dist');

export class LogicMirror {
  private readonly work = mkdtempSync(path.join(tmpdir(), 'xlqy-logic-mirror-'));
  private readonly store = path.join(this.work, 'store');
  private readonly site = path.join(this.work, 'site');
  private base: string | null = null;
  private server: Server | null = null;

  private constructor(
    private readonly harness: MobileDeviceHarness,
    /** `arm64-v8a` or `x86_64`: the device's ABI. */
    readonly abi: string,
  ) {}

  static async start(harness: MobileDeviceHarness): Promise<LogicMirror> {
    for (const need of [DIST, path.join(KEYS, 'root.key'), path.join(KEYS, 'release.key')]) {
      if (!existsSync(need)) {
        throw new Error(`${need} is missing: build the APK with scripts/build-e2e-apk.sh`);
      }
    }
    const abi = harness.adb('shell', 'getprop', 'ro.product.cpu.abi').trim();
    const mirror = new LogicMirror(harness, abi);
    mirror.dist('keyset', '--store', mirror.store, '--root-key', path.join(KEYS, 'root.key'),
      '--release-pub', path.join(KEYS, 'release.key.pub'), '--version', '1');
    // Godot's Android export plugin stops the adb server when it exits,
    // which drops every port reverse: build the bundle before forwarding,
    // then wait for a USB phone to reconnect to the restarted server.
    mirror.bundle();
    harness.waitForDevice();
    mirror.server = await serve(mirror.site, MIRROR_PORT);
    harness.adbReverse(MIRROR_PORT);
    return mirror;
  }

  get platform(): string {
    return this.abi === 'x86_64' ? 'android-x86_64' : 'android-arm64';
  }

  /**
   * Publish logic build `seq`: the tree `scripts/build-logic-bundle.sh` makes
   * from the installed APK's library and scripts, or (`broken`) the same tree
   * with a library that cannot load. `minShell`: the oldest APK shell it runs on.
   */
  publish(seq: number, opts: { broken?: boolean; minShell?: number } = {}): void {
    const tree = path.join(this.work, `tree-${seq}`);
    cpSync(this.bundle(), tree, { recursive: true });
    if (opts.broken) {
      writeFileSync(path.join(tree, 'libxlqy_godot.so'), 'not a shared library\n'.repeat(64));
    }
    this.dist('build', '--store', this.store, '--product', 'game', '--platform', this.platform,
      '--version', `0.0.${seq}`, '--build-seq', String(seq), '--input', `=${tree}`,
      '--min-launcher-build-seq', String(opts.minShell ?? 1));
    const pending = path.join(this.store, 'pending', `game-${this.platform}-${seq}.xrm`);
    this.dist('sign', '--store', this.store, '--key', path.join(KEYS, 'release.key'), pending);
    this.dist('channel', '--store', this.store, '--channel', 'android',
      '--set', `game/${this.platform}=${seq}`, '--base-url', `http://127.0.0.1:${MIRROR_PORT}/`,
      '--key', path.join(KEYS, 'release.key'));
    this.takeOffline();
    this.dist('assemble', '--store', this.store, '--out', this.site);
    this.harness.adbReverse(MIRROR_PORT);
  }

  /** Leave the test server returning 404 until the next publish. */
  takeOffline(): void {
    rmSync(this.site, { recursive: true, force: true });
  }

  /** Read the app's boot record (debuggable build: `run-as`). */
  bootRecord(): string {
    try {
      return this.harness.adb('shell', 'run-as', APP_PKG, 'cat', 'files/logic/state/boot.cfg');
    } catch {
      return '';
    }
  }

  /** Run a shell line in the app's files directory (debuggable build: `run-as`). */
  inAppFiles(line: string): void {
    this.harness.adb('shell', `run-as ${APP_PKG} sh -c ${JSON.stringify(`cd files && ${line}`).replaceAll('$', '\\$')}`);
  }

  async stop(): Promise<void> {
    try {
      this.harness.adb('reverse', '--remove', `tcp:${MIRROR_PORT}`);
    } catch {
      // the device may be gone
    }
    await new Promise<void>((resolve) => (this.server ? this.server.close(() => resolve()) : resolve()));
    rmSync(this.work, { recursive: true, force: true });
  }

  /** One bundle tree for this ABI, built once by the release script. */
  private bundle(): string {
    if (!this.base) {
      const out = path.join(this.work, 'bundle');
      execFileSync('sh', ['scripts/build-logic-bundle.sh', this.abi, out], {
        cwd: MOBILE_DIR,
        env: { ...process.env, GODOT_BIN: resolveGodotBin() },
        stdio: 'ignore',
      });
      this.base = out;
    }
    return this.base;
  }

  private dist(...args: string[]): void {
    execFileSync(DIST, args, { stdio: 'ignore' });
  }
}

/** A loopback static server for one site directory (GET/HEAD only). */
function serve(root: string, port: number): Promise<Server> {
  const server = createServer((req, res) => {
    const rel = decodeURIComponent((req.url || '/').split('?')[0]).replace(/^\/+/, '');
    const file = path.resolve(root, rel);
    if (
      (req.method !== 'GET' && req.method !== 'HEAD') ||
      !file.startsWith(path.resolve(root) + path.sep) ||
      !existsSync(file) ||
      !statSync(file).isFile()
    ) {
      res.writeHead(404).end();
      return;
    }
    res.writeHead(200, { 'content-type': 'application/octet-stream', 'content-length': statSync(file).size });
    if (req.method === 'HEAD') {
      res.end();
      return;
    }
    createReadStream(file).pipe(res);
  });
  return new Promise((resolve, reject) => {
    server.once('error', reject);
    server.listen(port, '127.0.0.1', () => resolve(server));
  });
}
