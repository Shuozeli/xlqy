import { ChildProcess, execFileSync, spawn } from 'node:child_process';
import {
  createReadStream,
  existsSync,
  mkdirSync,
  mkdtempSync,
  readFileSync,
  rmSync,
  statSync,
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

function resolveChromeBin(): string {
  if (process.env.XLQY_CHROMIUM_PATH) return process.env.XLQY_CHROMIUM_PATH;
  const candidates = [
    '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome',
    '/Applications/Chromium.app/Contents/MacOS/Chromium',
    '/usr/bin/google-chrome',
    '/usr/bin/chromium',
    '/usr/bin/chromium-browser',
  ];
  for (const c of candidates) {
    if (existsSync(c)) return c;
  }
  throw new Error('No Chrome/Chromium binary found; set XLQY_CHROMIUM_PATH');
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

function mimeForExt(filePath: string): string {
  const ext = path.extname(filePath).toLowerCase();
  switch (ext) {
    case '.html':
      return 'text/html; charset=utf-8';
    case '.js':
    case '.mjs':
      return 'text/javascript; charset=utf-8';
    case '.css':
      return 'text/css; charset=utf-8';
    case '.wasm':
      return 'application/wasm';
    case '.json':
      return 'application/json; charset=utf-8';
    case '.png':
      return 'image/png';
    case '.jpg':
    case '.jpeg':
      return 'image/jpeg';
    case '.webp':
      return 'image/webp';
    case '.wav':
      return 'audio/wav';
    case '.mp3':
      return 'audio/mpeg';
    default:
      return 'application/octet-stream';
  }
}

function startStaticRangeServer(rootDir: string, port: number): Promise<http.Server> {
  return new Promise((resolve, reject) => {
    const srv = http.createServer((req, res) => {
      const rawPath = decodeURIComponent(new URL(req.url || '/', 'http://127.0.0.1').pathname);
      const rel = rawPath === '/' ? '/index.html' : rawPath;
      const resolved = path.resolve(rootDir, '.' + rel);
      if (!resolved.startsWith(rootDir) || !existsSync(resolved)) {
        res.writeHead(404);
        res.end('Not Found');
        return;
      }
      const st = statSync(resolved);
      if (!st.isFile()) {
        res.writeHead(404);
        res.end('Not Found');
        return;
      }
      const total = st.size;
      const baseHeaders: Record<string, string | number> = {
        'Content-Type': mimeForExt(resolved),
        'Accept-Ranges': 'bytes',
        'Access-Control-Allow-Origin': '*',
        'Cache-Control': 'no-cache',
      };
      const range = req.headers.range;
      if (range) {
        const m = /^bytes=(\d*)-(\d*)$/.exec(range);
        if (!m) {
          res.writeHead(416, { 'Content-Range': `bytes */${total}` });
          res.end();
          return;
        }
        const start = m[1] ? Number(m[1]) : 0;
        const end = m[2] ? Math.min(total - 1, Number(m[2])) : total - 1;
        if (start >= total || start > end) {
          res.writeHead(416, { 'Content-Range': `bytes */${total}` });
          res.end();
          return;
        }
        res.writeHead(206, {
          ...baseHeaders,
          'Content-Range': `bytes ${start}-${end}/${total}`,
          'Content-Length': end - start + 1,
        });
        if (req.method === 'HEAD') {
          res.end();
          return;
        }
        createReadStream(resolved, { start, end }).pipe(res);
        return;
      }
      res.writeHead(200, { ...baseHeaders, 'Content-Length': total });
      if (req.method === 'HEAD') {
        res.end();
        return;
      }
      createReadStream(resolved).pipe(res);
    });
    srv.once('error', reject);
    srv.listen(port, '127.0.0.1', () => resolve(srv));
  });
}

export class CdpClient {
  private ws: WebSocket;
  private nextId = 1;
  private pending = new Map<
    number,
    { resolve: (val: any) => void; reject: (err: Error) => void }
  >();
  public readonly jsExceptions: string[] = [];

  private constructor(ws: WebSocket) {
    this.ws = ws;
    ws.addEventListener('message', (ev) => {
      const msg = JSON.parse(String(ev.data));
      if (msg.method === 'Runtime.exceptionThrown') {
        const detail = msg.params?.exceptionDetails;
        const text = detail?.exception?.description || detail?.text || 'Runtime exception';
        this.jsExceptions.push(String(text));
      }
      if (msg.id && this.pending.has(msg.id)) {
        const entry = this.pending.get(msg.id)!;
        this.pending.delete(msg.id);
        if (msg.error) entry.reject(new Error(msg.error.message));
        else entry.resolve(msg.result);
      }
    });
  }

  static async connect(port: number, urlMatch?: string): Promise<CdpClient> {
    const raw = await httpGetText(`http://127.0.0.1:${port}/json`);
    const targets = JSON.parse(raw) as Array<{
      type?: string;
      url?: string;
      webSocketDebuggerUrl?: string;
    }>;
    const page =
      (urlMatch &&
        targets.find(
          (t) => t.type === 'page' && t.url?.includes(urlMatch) && t.webSocketDebuggerUrl,
        )) ||
      targets.find((t) => t.type === 'page' && t.webSocketDebuggerUrl) ||
      targets.find((t) => t.webSocketDebuggerUrl);
    if (!page?.webSocketDebuggerUrl) {
      throw new Error('No DevTools page target available');
    }
    const ws = new WebSocket(page.webSocketDebuggerUrl);
    await new Promise<void>((resolve, reject) => {
      ws.addEventListener('open', () => resolve(), { once: true });
      ws.addEventListener('error', () => reject(new Error('CDP WebSocket failed')), {
        once: true,
      });
    });
    const client = new CdpClient(ws);
    await client.send('Runtime.enable');
    return client;
  }

  send(method: string, params: Record<string, unknown> = {}): Promise<any> {
    const id = this.nextId++;
    return new Promise((resolve, reject) => {
      this.pending.set(id, { resolve, reject });
      this.ws.send(JSON.stringify({ id, method, params }));
    });
  }

  async eval<T = any>(expression: string): Promise<T> {
    const res = await this.send('Runtime.evaluate', {
      expression,
      returnByValue: true,
      awaitPromise: true,
    });
    if (res.exceptionDetails) {
      const desc =
        res.exceptionDetails.exception?.description ||
        res.exceptionDetails.text ||
        JSON.stringify(res.exceptionDetails);
      throw new Error(`CDP eval error: ${desc}`);
    }
    return res.result?.value as T;
  }

  close(): void {
    try {
      this.ws.close();
    } catch {
      // ignore close errors
    }
  }
}

export class WebPeerClient {
  constructor(
    private readonly proc: ChildProcess,
    private readonly profileDir: string,
    public readonly cdp: CdpClient,
  ) {}

  async eval<T = any>(expr: string): Promise<T> {
    return this.cdp.eval<T>(expr);
  }

  async snap(): Promise<any> {
    return this.eval(`window.__xlqyMobile ? window.__xlqyMobile.poll(0) : null`);
  }

  async renderReport(): Promise<any> {
    return this.eval(`(() => {
      if (!window.xlqy_render) return {};
      const raw = window.xlqy_render();
      try { return JSON.parse(raw || "{}"); } catch { return {}; }
    })()`);
  }

  async act(verb: string, arg = '', a = 0, b = 0): Promise<void> {
    await this.eval(
      `window.__xlqyMobile && window.__xlqyMobile.act(${JSON.stringify(verb)}, ${JSON.stringify(arg)}, ${a}, ${b})`,
    );
  }

  async waitUntil<T>(
    predicate: () => Promise<T | null | undefined | false>,
    timeoutMs = 15_000,
    label = 'peer condition',
    intervalMs = 120,
  ): Promise<T> {
    const deadline = Date.now() + timeoutMs;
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
      `Peer timed out after ${timeoutMs}ms waiting for ${label}${lastErr ? ` (${String(lastErr)})` : ''}`,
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
    this.cdp.close();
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
        // ignore
      }
    }
    try {
      rmSync(this.profileDir, {
        recursive: true,
        force: true,
        maxRetries: 5,
        retryDelay: 120,
      });
    } catch {
      // ignore transient Chromium child-process cleanup race
    }
  }
}

export interface StartHarnessOptions {
  worldFixture?: string;
  worldJson?: Record<string, unknown>;
  defaultPassword?: string;
  recordSlug?: string;
}

export class MobileDeviceHarness {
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
  private cdpPort = 0;
  private peerHttpPort = 0;
  private peerHttpServer: http.Server | null = null;
  private peers: WebPeerClient[] = [];
  private activeRecordSlug: string | null = null;
  private recordProc: ChildProcess | null = null;
  private recordSegments: string[] = [];
  public cdp: CdpClient | null = null;

  adb(...args: string[]): string {
    return execFileSync(this.adbBin, ['-s', this.serial, ...args], {
      encoding: 'utf8',
    }).trim();
  }

  private spawnServerProcess(): ChildProcess {
    const origins = [
      APP_ORIGIN,
      ...(this.peerHttpPort > 0 ? [`http://127.0.0.1:${this.peerHttpPort}`] : []),
    ].join(',');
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
        XLQY_WEB_ORIGINS: origins,
      },
      stdio: 'ignore',
    });
  }

  async start(opts: StartHarnessOptions = {}): Promise<void> {
    const repoRoot = path.resolve(import.meta.dirname, '..', '..', '..');
    this.dataDirPath = path.join(repoRoot, 'data');
    this.tempDir = mkdtempSync(path.join(tmpdir(), 'xlqy-mobile-e2e-'));
    this.peerHttpPort = await findFreePort();

    const externalPort = process.env.XLQY_E2E_WS_PORT
      ? Number(process.env.XLQY_E2E_WS_PORT)
      : null;

    if (externalPort && !opts.worldFixture && !opts.worldJson) {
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
      }

      this.serverProc = this.spawnServerProcess();
      await waitTcpReady('127.0.0.1', this.wsPort, 25_000);
    }

    this.cdpPort = await findFreePort();
    this.adb('reverse', `tcp:${this.wsPort}`, `tcp:${this.wsPort}`);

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

  async spawnWebPeer(): Promise<WebPeerClient> {
    const repoRoot = path.resolve(import.meta.dirname, '..', '..', '..');
    const distWeb = path.join(repoRoot, 'mobile', 'dist-web');
    if (!this.peerHttpServer) {
      this.peerHttpServer = await startStaticRangeServer(distWeb, this.peerHttpPort);
    }
    const chromeBin = resolveChromeBin();
    let lastErr: unknown = null;
    for (let tryIdx = 0; tryIdx < 2; tryIdx++) {
      const peerCdpPort = await findFreePort();
      const profileDir = mkdtempSync(path.join(tmpdir(), 'xlqy-peer-chrome-'));
      const peerUrl =
        `http://127.0.0.1:${this.peerHttpPort}/index.html?hud=mobile` +
        `&ws-url=${encodeURIComponent(`ws://127.0.0.1:${this.wsPort}/ws`)}` +
        `&server-http-base=${encodeURIComponent(`http://127.0.0.1:${this.peerHttpPort}`)}` +
        `&debug-simulation=1&asset-store=off&asset-progress=off`;

      const proc = spawn(
        chromeBin,
        [
          '--headless=new',
          '--no-sandbox',
          '--disable-background-timer-throttling',
          '--disable-renderer-backgrounding',
          '--use-gl=angle',
          '--use-angle=metal',
          '--window-size=1280,720',
          `--remote-debugging-port=${peerCdpPort}`,
          `--user-data-dir=${profileDir}`,
          peerUrl,
        ],
        { stdio: 'ignore', detached: true },
      );

      try {
        await waitTcpReady('127.0.0.1', peerCdpPort, 25_000);
        let cdp: CdpClient | null = null;
        for (let i = 0; i < 30; i++) {
          try {
            cdp = await CdpClient.connect(peerCdpPort, 'index.html');
            break;
          } catch {
            await sleep(250);
          }
        }
        if (!cdp) {
          throw new Error('Failed to attach CDP to WebPeer Chrome');
        }
        const peer = new WebPeerClient(proc, profileDir, cdp);
        await peer.waitUntil(
          () => peer.eval<boolean>(`Boolean(window.xlqy_ready && window.__xlqyMobile)`),
          30_000,
          'WebPeer WASM ready',
        );
        this.peers.push(peer);
        return peer;
      } catch (err) {
        lastErr = err;
        try {
          if (proc.pid) process.kill(-proc.pid, 'SIGKILL');
          else proc.kill('SIGKILL');
        } catch {
          // ignore
        }
        await sleep(500);
      }
    }
    throw lastErr ?? new Error('Failed to spawn WebPeer Chrome');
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

  async stop(): Promise<void> {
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
    if (this.peerHttpServer) {
      this.peerHttpServer.close();
      this.peerHttpServer = null;
    }
    if (this.cdp) {
      this.cdp.close();
      this.cdp = null;
    }
    if (this.cdpPort > 0) {
      try {
        this.adb('forward', '--remove', `tcp:${this.cdpPort}`);
      } catch {
        // ignore
      }
    }
    if (this.wsPort > 0) {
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

  private async rpcGetJson<T = any>(urlPath: string): Promise<T> {
    const text = await httpGetText(`http://127.0.0.1:${this.cdpPort}${urlPath}`);
    return JSON.parse(text || '{}') as T;
  }

  private async rpcPostJson<T = any>(urlPath: string, payload: unknown): Promise<T> {
    return httpPostJson(this.cdpPort, urlPath, payload) as Promise<T>;
  }

  async launchApp(
    opts: {
      clearData?: boolean;
      skipWaitLogin?: boolean;
      intentExtras?: Record<string, string>;
    } = {},
  ): Promise<number> {
    if (this.cdp) {
      this.cdp.close();
      this.cdp = null;
    }
    this.adb('shell', 'input', 'keyevent', '224');
    this.adb('shell', 'wm', 'dismiss-keyguard');
    this.adb('shell', 'am', 'force-stop', APP_PKG);
    if (opts.clearData) {
      this.adb('shell', 'pm', 'clear', APP_PKG);
    }
    await sleep(250);
    this.adb('reverse', `tcp:${this.wsPort}`, `tcp:${this.wsPort}`);
    this.adb('forward', `tcp:${this.cdpPort}`, 'tcp:19777');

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
    for (let attempt = 0; attempt < 110; attempt++) {
      try {
        const h = await this.rpcGetJson<{ ok?: boolean; ready?: boolean }>('/health');
        if (h?.ok && h?.ready) {
          rpcReady = true;
          break;
        }
      } catch {
        // wait for native Godot E2E HTTP listener
      }
      await sleep(220);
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
    const [hudData, render, snap, updater] = await Promise.all([
      this.rpcGetJson<{
        rects?: Record<string, [number, number, number, number]>;
        texts?: Record<string, string>;
      }>('/hud'),
      this.rpcGetJson<any>('/render'),
      this.rpcGetJson<any>('/snap'),
      this.rpcGetJson<any>('/updater'),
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
          pendingOps.push(httpPostJson(this_port, '/fill_input', { hudId, value: valStr }));
        },
      };
    };
    const this_port = this.cdpPort;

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
      XlqyUpdater: {
        currentRelease: () => String(updater.release || ''),
        stateJson: () => JSON.stringify(updater ?? {}),
        startOnlineUpdate: (force = true) => {
          pendingOps.push(this.rpcPostJson('/start_update', { force: Boolean(force) }));
        },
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

  assertNoJsExceptions(): void {
    // Native Godot + Rust client runs zero JavaScript / WebView.
  }

  async waitUntil<T>(
    predicate: () => Promise<T | null | undefined | false>,
    timeoutMs = 15_000,
    label = 'condition',
    intervalMs = 120,
  ): Promise<T> {
    const deadline = Date.now() + timeoutMs;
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
      `Timed out after ${timeoutMs}ms waiting for ${label}${lastErr ? ` (${String(lastErr)})` : ''}`,
    );
  }

  async snap(): Promise<any> {
    return this.rpcGetJson('/snap');
  }

  async renderReport(): Promise<any> {
    return this.rpcGetJson('/render');
  }

  async hudMap(): Promise<Record<string, [number, number, number, number]>> {
    const data = await this.rpcGetJson<{ rects?: Record<string, [number, number, number, number]> }>(
      '/hud',
    );
    return data.rects ?? {};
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
    const rect = await this.waitForHud(hudId, timeoutMs);
    const px = String(Math.round(rect[0] + rect[2] * 0.5));
    const py = String(Math.round(rect[1] + rect[3] * 0.5));
    // Hold touch for 35ms (2 frames @ 60Hz) at 0px delta so Android/Godot never coalesces/drops 0ms taps under load
    this.adb('shell', 'input', 'swipe', px, py, px, py, '35');
    await sleep(45);
    return rect;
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
    if (opts.rememberLogin !== undefined) {
      const cur = Boolean((await this.snap())?.session?.rememberLogin);
      if (cur !== opts.rememberLogin) {
        await this.tapHud('login.remember_login');
        await sleep(80);
      }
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
        return st?.inGame && r.map?.background?.ready && r.player?.sprite_drawn ? true : null;
      },
      25_000,
      'entered world with map.background.ready + player.sprite_drawn',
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
    await this.eval(`(() => {
      window.__xlqyMobile.act("session_account", ${JSON.stringify(opts.account)});
      window.__xlqyMobile.act("session_password", ${JSON.stringify(password)});
    })()`);
    await sleep(100);
    await this.tapHud('login.register');

    await this.waitUntil(
      async () => {
        const scr = (await this.snap())?.session?.screen;
        return scr === 'select' || scr === 'create' ? scr : null;
      },
      12_000,
      'post-register select or create screen',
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
        if (
          st?.inGame &&
          r.map?.background?.ready &&
          r.player?.sprite_drawn &&
          (r.map?.textures?.loaded ?? 0) >= 180 &&
          (r.map?.textures?.loading ?? 999) <= 6 &&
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
