import { workerData, parentPort } from 'node:worker_threads';
import { readFileSync } from 'node:fs';
import path from 'node:path';

const { facadeDir, url, mode, startId, count, batchSize, staggerMs, tickMs } = workerData;

const mod = await import(path.join(facadeDir, 'xlqy_web_facade.js'));
mod.initSync({ module: readFileSync(path.join(facadeDir, 'xlqy_web_facade_bg.wasm')) });
const { WebFacade, TransportAction, ScreenView } = mod;

const bots = [];
const stats = {
  started: 0,
  open: 0,
  authed: 0,
  inWorld: 0,
  fighting: 0,
  closed: 0,
  errors: 0,
  rxFrames: 0,
  txFrames: 0,
};

class WasmBot {
  constructor(id) {
    this.id = id;
    this.facade = new WebFacade(undefined);
    this.ws = null;
    this.open = false;
    this.authed = false;
    this.createdSent = false;
    this.enterSent = false;
    this.inWorld = false;
    this.assistantSent = false;
    this.closed = false;

    this.facade.edit_account(`lt${id}`);
    this.facade.edit_password('loadtest1234');
    this.facade.submit_login();
    this.pump();
  }

  connect() {
    if (this.ws) {
      try { this.ws.close(); } catch {}
    }
    const proto = this.facade.engine_subprotocol();
    const ws = proto ? new WebSocket(url, [proto]) : new WebSocket(url);
    ws.binaryType = 'arraybuffer';
    this.ws = ws;
    ws.onopen = () => {
      this.open = true;
      stats.open++;
      try {
        this.facade.set_socket_protocol(ws.protocol || '');
        this.facade.on_open();
        this.pump();
      } catch {
        stats.errors++;
      }
    };
    ws.onmessage = (ev) => {
      stats.rxFrames++;
      try {
        this.facade.on_message(new Uint8Array(ev.data));
        this.pump();
        this.driveState();
      } catch {
        stats.errors++;
      }
    };
    ws.onerror = () => {
      stats.errors++;
    };
    ws.onclose = () => {
      if (this.open) {
        this.open = false;
        stats.open--;
      }
      if (!this.closed) {
        this.closed = true;
        stats.closed++;
      }
      try {
        this.facade.on_close();
      } catch {}
    };
  }

  pump() {
    for (let action = this.facade.next_transport(); action !== undefined; action = this.facade.next_transport()) {
      if (action === TransportAction.Open) this.connect();
      else if (action === TransportAction.Close) this.ws?.close();
    }
    if (!this.open || !this.ws || this.ws.readyState !== 1) return;
    for (let bytes = this.facade.next_outgoing(); bytes; bytes = this.facade.next_outgoing()) {
      stats.txFrames++;
      this.ws.send(bytes.slice().buffer);
    }
  }

  driveState() {
    if (this.assistantSent) return;
    let view;
    try {
      view = this.facade.view();
    } catch {
      return;
    }
    const screen = view.screen;
    if (screen === ScreenView.CharacterSelect) {
      if (!this.authed) {
        this.authed = true;
        stats.authed++;
      }
      if (mode === 'login-burst') {
        view.free();
        return;
      }
      if (view.characters.length === 0) {
        if (!this.createdSent) {
          this.facade.open_character_create();
          this.pump();
        }
      } else if (!this.enterSent) {
        this.enterSent = true;
        this.facade.select_character(0);
        this.facade.enter_game();
        this.pump();
      }
    } else if (screen === ScreenView.CharacterCreate && !this.createdSent) {
      this.createdSent = true;
      this.facade.edit_character_name(`压测${this.id}`);
      this.facade.choose_profession(this.id % 3);
      this.facade.submit_character_create();
      this.pump();
    } else if (screen === ScreenView.InWorld) {
      if (!this.authed) {
        this.authed = true;
        stats.authed++;
      }
      if (!this.inWorld) {
        this.inWorld = true;
        stats.inWorld++;
      }
      if (!this.assistantSent && mode === 'combat') {
        this.assistantSent = true;
        this.facade.assistant_start();
        stats.fighting++;
        this.pump();
      }
    }
    view.free();
  }

  tick(now) {
    if (this.closed) return;
    try {
      this.facade.tick(now);
      this.pump();
      if (!this.assistantSent) this.driveState();
    } catch {
      stats.errors++;
    }
  }

  stop() {
    this.closed = true;
    try { this.ws?.close(); } catch {}
    try { this.facade.free(); } catch {}
  }
}

let spawned = 0;
function spawnBatch() {
  const n = Math.min(batchSize, count - spawned);
  for (let i = 0; i < n; i++) {
    bots.push(new WasmBot(startId + spawned));
    spawned++;
    stats.started++;
  }
}

spawnBatch();
const spawnTimer = spawned < count
  ? setInterval(() => {
      spawnBatch();
      if (spawned >= count) clearInterval(spawnTimer);
    }, staggerMs)
  : null;

const tickTimer = setInterval(() => {
  const now = Date.now();
  for (const bot of bots) bot.tick(now);
}, tickMs);

const reportTimer = setInterval(() => {
  parentPort.postMessage({ type: 'stats', stats });
}, 2000);

parentPort.on('message', (msg) => {
  if (msg === 'stop') {
    if (spawnTimer) clearInterval(spawnTimer);
    clearInterval(tickTimer);
    clearInterval(reportTimer);
    for (const bot of bots) bot.stop();
    parentPort.postMessage({ type: 'stopped', stats });
    process.exit(0);
  }
});
