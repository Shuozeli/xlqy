// Pumps the shared Rust game logic (web-facade WASM) over a WebSocket and
// hands typed views to the renderer and UI. The page owns the socket and the
// clock; the facade owns every rule (session, protocol, world, actions).

import {
  TransportAction,
  WebFacade,
  type AppView,
  type SceneMapGridView,
  type SceneMapResourceView,
  type SceneView,
} from '../generated/facade/xlqy_web_facade.js';
import { storage } from './storage';

export const TICK_MS = 50;
const ACCOUNT_KEY = 'xlqy_phone_account';
/** 记住登录状态: the facade's resume-token login text (`take_login_store`). */
const LOGIN_KEY = 'xlqy_phone_login';

export interface Snapshot {
  readonly revision: number;
  readonly connected: boolean;
  readonly view: AppView;
  readonly scene: SceneView | null;
}

/** Site files the driver fetches (map frames, nav digests); injectable for tests. */
export type Fetcher = (path: string) => Promise<Uint8Array>;

const defaultFetch: Fetcher = async (path) => {
  const url = path.startsWith('/') ? path : `/${path}`;
  const res = await fetch(url);
  if (!res.ok) throw new Error(`${url}: ${res.status}`);
  return new Uint8Array(await res.arrayBuffer());
};

export class GameDriver {
  readonly facade: WebFacade;
  private ws: WebSocket | null = null;
  private connected = false;
  private lastRevision = -1;
  private requested = new Set<string>();
  private mapScene: { map: string; view: SceneMapResourceView } | null = null;
  private mapGrid: { map: string; view: SceneMapGridView } | null = null;
  private listeners = new Set<() => void>();
  private current: Snapshot;

  constructor(
    private readonly wsUrl: string,
    private readonly fetchFile: Fetcher = defaultFetch,
  ) {
    this.facade = new WebFacade(storage.get(ACCOUNT_KEY) ?? undefined);
    this.current = this.snapshotNow();
    this.lastRevision = this.current.revision;
  }

  get snapshot(): Snapshot {
    return this.current;
  }

  /** 记住登录状态: resume the remembered login, if any. Returns whether one was used. */
  resumeRemembered(): boolean {
    const stored = storage.get(LOGIN_KEY);
    if (!stored) return false;
    let used = false;
    this.act((f) => {
      used = f.restore_login(stored);
    });
    if (!used) storage.remove(LOGIN_KEY);
    return used;
  }

  subscribe(listener: () => void): () => void {
    this.listeners.add(listener);
    return () => this.listeners.delete(listener);
  }

  tick(): void {
    this.act((f) => f.tick(Date.now()));
  }

  /** Run a facade action, flush transport and outgoing frames, notify. */
  act(fn: (facade: WebFacade) => void): void {
    fn(this.facade);
    this.drainTransport();
    this.drainOutbox();
    this.drainLoginStore();
    const revision = this.facade.revision();
    if (revision === this.lastRevision) return;
    this.lastRevision = revision;
    this.current = this.snapshotNow();
    this.rememberAccount();
    this.fetchMapFiles();
    for (const listener of this.listeners) listener();
  }

  /** The current map's typed frame (tiles, ground and scene objects). */
  readMapScene(): SceneMapResourceView | null {
    const map = this.current.view.sheet?.map ?? '';
    if (!map) return null;
    if (this.mapScene?.map !== map) {
      const view = this.facade.map_scene();
      if (!view || view.tile_cols === 0 || (view.map && view.map !== map)) return null;
      this.mapScene = { map, view };
    }
    return this.mapScene.view;
  }

  /** The current map's obstacle grid. */
  readMapGrid(): SceneMapGridView | null {
    const map = this.current.view.sheet?.map ?? '';
    if (!map) return null;
    if (this.mapGrid?.map !== map) {
      const view = this.facade.map_grid();
      if (!view || view.cols === 0 || (view.map && view.map !== map)) return null;
      this.mapGrid = { map, view };
    }
    return this.mapGrid.view;
  }

  dispose(): void {
    this.closeSocket();
    this.listeners.clear();
  }

  private snapshotNow(): Snapshot {
    return {
      revision: this.facade.revision(),
      connected: this.connected,
      view: this.facade.view(),
      scene: this.facade.scene_view() ?? null,
    };
  }

  private drainLoginStore(): void {
    for (let text = this.facade.take_login_store(); text !== undefined; text = this.facade.take_login_store()) {
      if (text) storage.set(LOGIN_KEY, text);
      else storage.remove(LOGIN_KEY);
    }
  }

  private rememberAccount(): void {
    const view = this.current.view;
    if (view.remember_account && view.account.trim()) storage.set(ACCOUNT_KEY, view.account.trim());
    else if (!view.remember_account) storage.remove(ACCOUNT_KEY);
  }

  private fetchMapFiles(): void {
    const nav = this.current.view.play?.map_asset ?? '';
    const frame = this.current.scene?.player.map_fbs_asset ?? '';
    this.fetchOnce(nav, (bytes) => {
      this.mapGrid = null;
      this.facade.on_map_digest(bytes);
    });
    this.fetchOnce(frame, (bytes) => {
      this.mapScene = null;
      this.facade.on_map_resource(bytes);
    });
  }

  private fetchOnce(path: string, deliver: (bytes: Uint8Array) => void): void {
    if (!path || this.requested.has(path)) return;
    this.requested.add(path);
    this.fetchFile(path)
      .then((bytes) => this.act(() => deliver(bytes)))
      .catch(() => this.requested.delete(path));
  }

  private drainTransport(): void {
    for (let action = this.facade.next_transport(); action !== undefined; action = this.facade.next_transport()) {
      if (action === TransportAction.Open) this.openSocket();
      else if (action === TransportAction.Close) this.closeSocket();
    }
  }

  private drainOutbox(): void {
    if (!this.ws || this.ws.readyState !== WebSocket.OPEN) return;
    for (let bytes = this.facade.next_outgoing(); bytes; bytes = this.facade.next_outgoing()) {
      this.ws.send(bytes.slice().buffer);
    }
  }

  private openSocket(): void {
    this.closeSocket();
    // Offer the engine envelope; the facade refuses a server that does not
    // agree to it (0.8.25 and older).
    const ws = new WebSocket(this.wsUrl, this.facade.engine_subprotocol());
    ws.binaryType = 'arraybuffer';
    this.ws = ws;
    ws.onopen = () => {
      if (this.ws !== ws) return;
      this.connected = true;
      this.act((f) => {
        f.set_socket_protocol(ws.protocol);
        f.on_open();
      });
    };
    ws.onmessage = (event) => {
      if (this.ws !== ws || !(event.data instanceof ArrayBuffer)) return;
      const bytes = new Uint8Array(event.data);
      this.act((f) => f.on_message(bytes));
    };
    ws.onclose = () => {
      if (this.ws !== ws) return;
      this.ws = null;
      this.connected = false;
      this.act((f) => f.on_close());
    };
  }

  private closeSocket(): void {
    const old = this.ws;
    if (!old) return;
    this.ws = null;
    this.connected = false;
    try {
      old.close();
    } catch {
      // already closed
    }
  }
}
