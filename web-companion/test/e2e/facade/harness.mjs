// Facade-tier E2E harness: the real web-facade WASM in Node over a real
// WebSocket to a real game server (throwaway SQLite storage, token-seeded accounts:
// `restore_login`, never a password). Every C2S/S2C frame is classified by
// its FlatBuffers union tag so tests assert on the packets the server saw.
// An optional one-way delay (`latencyMs`) stands in for a slow link.
import { readFileSync } from 'node:fs';
import path from 'node:path';
import { performance } from 'node:perf_hooks';

export const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

/** Load a wasm-bindgen `--target web` facade build from `dir`. */
export async function loadFacade(dir) {
  const mod = await import(path.join(dir, 'xlqy_web_facade.js'));
  mod.initSync({ module: readFileSync(path.join(dir, 'xlqy_web_facade_bg.wasm')) });
  return mod;
}

/** Member names of `union name { … }` in a schema file, in tag order (tag 1 first). */
export function unionNames(schemaFile, name) {
  const text = readFileSync(schemaFile, 'utf8');
  const start = text.indexOf(`union ${name} {`);
  if (start < 0) throw new Error(`union ${name} not found in ${schemaFile}`);
  const body = text.slice(text.indexOf('{', start) + 1, text.indexOf('}', start));
  return body
    .split('\n')
    .map((line) => line.replace(/\/\/.*$/, '').trim().replace(/,$/, ''))
    .filter((line) => /^[A-Za-z0-9_]+$/.test(line));
}

/** The union tag of a (size-prefixed) wrapper frame. */
export function unionTag(bytes) {
  let b = bytes;
  const dv0 = new DataView(b.buffer, b.byteOffset, b.byteLength);
  if (b.length >= 8 && dv0.getUint32(0, true) === b.length - 4) b = b.subarray(4);
  const dv = new DataView(b.buffer, b.byteOffset, b.byteLength);
  const root = dv.getUint32(0, true);
  const vtable = root - dv.getInt32(root, true);
  if (dv.getUint16(vtable, true) < 6) return 0;
  const offset = dv.getUint16(vtable + 4, true);
  return offset ? b[root + offset] : 0;
}

export class Client {
  constructor(mod, { url, c2sNames, s2cNames, latencyMs = 0 }) {
    this.mod = mod;
    this.facade = new mod.WebFacade(undefined);
    this.url = url;
    this.c2sNames = c2sNames;
    this.s2cNames = s2cNames;
    this.latencyMs = latencyMs;
    this.ws = null;
    this.open = false;
    this.log = [];
    this.timer = setInterval(() => this.tick(), 50);
  }

  later(fn) {
    if (this.latencyMs > 0) setTimeout(fn, this.latencyMs);
    else fn();
  }

  pump() {
    const { TransportAction } = this.mod;
    for (let action = this.facade.next_transport(); action !== undefined; action = this.facade.next_transport()) {
      if (action === TransportAction.Open) this.connect();
      else if (action === TransportAction.Close) this.ws?.close();
    }
    if (!this.open) return;
    for (let bytes = this.facade.next_outgoing(); bytes; bytes = this.facade.next_outgoing()) {
      const name = this.c2sNames[unionTag(bytes) - 1] ?? 'c2s?';
      this.log.push({ t: performance.now(), dir: '>', name });
      const buffer = bytes.slice().buffer;
      const ws = this.ws;
      this.later(() => ws.readyState === 1 && ws.send(buffer));
    }
  }

  tick() {
    this.facade.tick(Date.now());
    this.pump();
  }

  act(fn) {
    const result = fn(this.facade);
    this.pump();
    return result;
  }

  connect() {
    const ws = new WebSocket(this.url);
    ws.binaryType = 'arraybuffer';
    this.ws = ws;
    ws.onopen = () => {
      this.open = true;
      this.facade.on_open();
      this.pump();
    };
    ws.onmessage = (event) => this.later(() => {
      const bytes = new Uint8Array(event.data);
      let name = 's2c?';
      try {
        name = this.s2cNames[unionTag(bytes) - 1] ?? name;
      } catch {
        // A frame batch: the facade splits it.
      }
      this.log.push({ t: performance.now(), dir: '<', name });
      this.facade.on_message(bytes);
      this.pump();
    });
    ws.onclose = () => {
      this.open = false;
      this.facade.on_close();
      this.pump();
    };
  }

  /** Sent C2S names since `since` (performance.now()). */
  sent(since = 0) {
    return this.log.filter((entry) => entry.dir === '>' && entry.t >= since).map((entry) => entry.name);
  }

  combat() {
    return this.facade.combat_view();
  }

  /** The hero's position: API v2 `combat_view`, or the v1 `scene_view`. */
  position() {
    if (this.facade.combat_view) {
      const view = this.facade.combat_view();
      return { x: view.x, y: view.y };
    }
    const player = this.facade.scene_view().player;
    return { x: player.x, y: player.y };
  }

  async until(predicate, ms, label) {
    const end = Date.now() + ms;
    while (Date.now() < end) {
      const result = predicate(this.facade);
      if (result) return result;
      await sleep(50);
    }
    throw new Error(`timeout: ${label} (screen ${this.facade.view().screen})`);
  }

  close() {
    clearInterval(this.timer);
    this.ws?.close();
  }
}

/**
 * Resume `account` with its seeded token and enter `character` (created on
 * first use), then load the map's navigation file from `navDir`.
 */
export async function enter(mod, options, { account, token, character, profession = 0 }) {
  const { ScreenView } = mod;
  const client = new Client(mod, options);
  const stored = `xlqy-login-v1\n${account}\n${character}\n${token}`;
  if (!client.act((f) => f.restore_login(stored))) throw new Error('restore_login rejected');
  const ready = [ScreenView.CharacterSelect, ScreenView.CharacterCreate, ScreenView.InWorld];
  await client.until((f) => ready.includes(f.view().screen), 20_000, 'resume');
  let view = client.facade.view();
  if (view.screen === ScreenView.CharacterSelect) {
    const index = view.characters.findIndex((row) => row.name === character);
    if (index >= 0) client.act((f) => { f.select_character(index); f.enter_game(); });
    else client.act((f) => f.open_character_create());
  }
  view = client.facade.view();
  if (view.screen === ScreenView.CharacterCreate) {
    client.act((f) => {
      f.edit_character_name(character);
      f.choose_profession(profession);
      f.choose_gender(0);
      f.submit_character_create();
    });
    await client.until(
      (f) => f.view().screen === ScreenView.InWorld || f.view().characters?.some((row) => row.name === character),
      20_000,
      'create',
    );
    view = client.facade.view();
    if (view.screen === ScreenView.CharacterSelect) {
      const index = Math.max(0, view.characters.findIndex((row) => row.name === character));
      client.act((f) => { f.select_character(index); f.enter_game(); });
    }
  }
  const placed = (f) => (f.combat_view ? f.combat_view() : f.scene_view());
  await client.until((f) => f.view().screen === ScreenView.InWorld && placed(f), 30_000, 'enter world');
  const asset = client.facade.view().play?.map_asset ?? '';
  if (asset && options.navDir) {
    client.act((f) => f.on_map_digest(readFileSync(path.join(options.navDir, path.basename(asset)))));
  }
  return client;
}

/** POST a debug-simulation request; returns the status line. */
export async function debugPost(httpBase, route) {
  const response = await fetch(`${httpBase}${route}`, { method: 'POST' });
  return `${response.status}`;
}

/**
 * Sample the hero's display position every 50 ms for `ms`, calling
 * `onTick(elapsedMs)` first each time. Returns movement statistics.
 */
export async function sampleMotion(client, ms, onTick) {
  const start = client.position();
  let last = { x: start.x, y: start.y };
  let moving = 0;
  let samples = 0;
  let pathPx = 0;
  const t0 = performance.now();
  while (performance.now() - t0 < ms) {
    onTick?.(performance.now() - t0);
    await sleep(50);
    const now = client.position();
    const step = Math.hypot(now.x - last.x, now.y - last.y);
    samples += 1;
    if (step > 0.5) moving += 1;
    pathPx += step;
    last = { x: now.x, y: now.y };
  }
  const end = client.position();
  return {
    samples,
    moving,
    movingShare: samples ? moving / samples : 0,
    pathPx,
    netPx: Math.hypot(end.x - start.x, end.y - start.y),
    pxPerSecond: pathPx / (ms / 1000),
    start,
    end,
    t0,
  };
}

/**
 * Rewrite the saved position of `account`'s `character` in the run's
 * throwaway SQLite storage (XLQY_E2E_STORAGE_FILE, set by run.sh). Call it
 * while the character is logged out. The revision bump makes the server skip
 * a stale background snapshot instead of letting it overwrite the edit.
 */
export function moveSavedCharacter(account, character, x, y) {
  const file = process.env.XLQY_E2E_STORAGE_FILE;
  if (!file) throw new Error('XLQY_E2E_STORAGE_FILE is not set: run through run.sh');
  // Loaded on first use, so scripts that never edit a save skip node:sqlite.
  const { DatabaseSync } = process.getBuiltinModule('node:sqlite');
  const db = new DatabaseSync(file);
  try {
    db.exec('PRAGMA busy_timeout = 10000');
    db.exec('BEGIN IMMEDIATE');
    try {
      const row = db.prepare('SELECT data FROM characters WHERE account = ? AND name = ?').get(account, character);
      if (!row) throw new Error(`no saved character ${character} on account ${account}`);
      const record = JSON.parse(row.data);
      record.player.x = x;
      record.player.y = y;
      db.prepare('UPDATE characters SET data = ?, revision = revision + 1 WHERE account = ? AND name = ?')
        .run(JSON.stringify(record), account, character);
      db.exec('COMMIT');
    } catch (error) {
      db.exec('ROLLBACK');
      throw error;
    }
  } finally {
    db.close();
  }
}
