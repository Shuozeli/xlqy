// Pumps the shared Rust game logic (web-facade WASM) over a WebSocket and
// hands typed views to the renderer and UI. The page owns the socket and the
// clock; the facade owns every rule (session, protocol, world, actions).

import {
  ScreenView,
  TransportAction,
  WebFacade,
  type AppView,
  type SceneMapGridView,
  type SceneMapResourceView,
  type SceneView,
} from '../generated/facade/xlqy_web_facade.js';
import { fetchSiteFile } from './site_file';
import { storage } from './storage';

export const TICK_MS = 50;
const ACCOUNT_KEY = 'xlqy_phone_account';
const PASS_KEY = 'xlqy_phone_pass';
const AUTO_KEY = 'xlqy_phone_autologin';
const CHAR_KEY = 'xlqy_phone_char';

export interface HeroNotice {
  readonly seq: number;
  readonly text: string;
}

export interface ExtrasRankingRow {
  readonly c0: string;
  readonly c1: string;
  readonly c2: string;
  readonly c3: string;
}

export interface ExtrasData {
  readonly ranking: {
    readonly open: boolean;
    readonly loading: boolean;
    readonly category: number;
    readonly title: string;
    readonly columns: string[];
    readonly rows: ExtrasRankingRow[];
    readonly error: string;
  };
  readonly vending: {
    readonly on_sale: boolean;
    readonly sale_ad: string;
    readonly sale_items: { slot: number; name: string; quantity: number; icon_id: string }[];
    readonly viewing: boolean;
    readonly seller_id: string;
    readonly seller_name: string;
    readonly advertisement: string;
    readonly listings: { slot: number; name: string; quantity: number; unit_price: number; icon_id: string }[];
    readonly words: { author: string; word: string }[];
  };
  readonly craft_recipes: {
    readonly action: number;
    readonly operation: string;
    readonly recipe: string;
    readonly output_name: string;
    readonly output_qty: number;
    readonly required_skill: string;
    readonly required_level: number;
    readonly ingredients: string;
    readonly available: boolean;
  }[];
  readonly craft_status: string;
  readonly task_extras: { readonly id: string; readonly title: string; readonly can_reset: boolean }[];
  readonly enemies: { readonly name: string; readonly presence: string }[];
  readonly blocked: { readonly name: string; readonly presence: string }[];
  readonly open_panel_request: string;
  readonly feedback_answer: string;
  readonly char_meta: { readonly label: string; readonly value: string }[];
  readonly portrait: number;
  readonly enhance_prompt: string;
  readonly craft_prompt_active: boolean;
  readonly craft_prompt_action: number;
  readonly craft_prompt_ok: boolean;
  readonly craft_prompt_text: string;
  readonly resources: { readonly id: string; readonly name: string; readonly kind: number; readonly x: number; readonly y: number }[];
  readonly v3: {
    readonly loaded: boolean;
    readonly message: string;
    readonly open_sheet: number;
    readonly sky_period: string;
    readonly sky_summary: string;
    readonly sky_tides: string[];
    readonly cp_total: number;
    readonly cp_realm: string;
    readonly cp_advice: string;
    readonly cp_breakdown: string;
    readonly realms: {
      readonly id: string;
      readonly label: string;
      readonly map_name: string;
      readonly fee_text: string;
      readonly affordable: boolean;
      readonly timed_tiers: { readonly minutes: number; readonly fee_text: string; readonly label: string }[];
      readonly active_remaining_secs: number;
    }[];
    readonly gacha_tokens: number;
    readonly gacha_mythic_pity: string;
    readonly gacha_rare_pity: string;
    readonly gacha_last_reward: string;
    readonly gacha_last_batch: string[];
    readonly tower_ranks: { readonly rank: number; readonly player: string; readonly profession: string; readonly floor: number; readonly time_secs: number; readonly reward: string }[];
    readonly titles: { readonly id: string; readonly name: string; readonly category: number; readonly tier: number; readonly condition: string; readonly bonus: string; readonly owned: boolean; readonly equipped: boolean }[];
    readonly equipped_title_id: string;
    readonly equipped_title_name: string;
    readonly title_bonus: string;
    readonly title_owned: number;
    readonly daily_caps: string[];
    readonly map_recs: { readonly map_name: string; readonly track_code: number; readonly tier_label: string; readonly status_code: number; readonly cp_min: number; readonly scroll_ok: boolean }[];
    readonly filter_recipes: { readonly id: string; readonly label: string; readonly detail: string }[];
    readonly alchemy_recipes: { readonly id: string; readonly label: string; readonly detail: string }[];
    readonly enchants: { readonly id: string; readonly title: string; readonly materials: string }[];
    readonly active_timed_realm_map: string;
    readonly active_timed_realm_remaining_secs: number;
  };
}

export interface Snapshot {
  readonly revision: number;
  readonly connected: boolean;
  readonly view: AppView;
  readonly scene: SceneView | null;
  readonly heroNotices: readonly HeroNotice[];
  readonly extras: ExtrasData | null;
}

/** Site files the driver fetches (map frames, nav digests); injectable for tests. */
export type Fetcher = (path: string) => Promise<Uint8Array>;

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
  private typedPassword = '';
  private autoLoginPending = false;
  private autoEnterPending = false;
  private preferredChar = '';

  constructor(
    private readonly wsUrl: string,
    private readonly fetchFile: Fetcher = fetchSiteFile,
  ) {
    const savedAccount = storage.get(ACCOUNT_KEY) ?? '';
    const savedPass = storage.get(PASS_KEY) ?? '';
    const wantAuto = storage.get(AUTO_KEY) === '1';
    this.preferredChar = storage.get(CHAR_KEY) ?? '';
    this.facade = new WebFacade(savedAccount || undefined);
    if (savedPass) {
      this.typedPassword = savedPass;
      this.facade.edit_password(savedPass);
    }
    this.current = this.snapshotNow();
    this.lastRevision = this.current.revision;
    if (wantAuto && savedAccount && savedPass) {
      this.autoLoginPending = true;
      this.autoEnterPending = true;
      queueMicrotask(() => {
        if (this.autoLoginPending && this.current.view.screen === ScreenView.Login) {
          this.act((f) => f.submit_login());
        }
      });
    }
  }

  get savedPassword(): string {
    return this.typedPassword;
  }

  editPassword(value: string): void {
    this.typedPassword = value;
    this.act((f) => f.edit_password(value));
  }

  submitLogin(): void {
    const view = this.current.view;
    if (view.remember_account && view.account.trim() && this.typedPassword) {
      storage.set(ACCOUNT_KEY, view.account.trim());
      storage.set(PASS_KEY, this.typedPassword);
      storage.set(AUTO_KEY, '1');
    } else {
      storage.remove(PASS_KEY);
      storage.remove(AUTO_KEY);
    }
    this.autoEnterPending = false;
    this.act((f) => f.submit_login());
  }

  registerAndLogin(account: string, password: string): void {
    this.typedPassword = password;
    storage.set(ACCOUNT_KEY, account);
    storage.set(PASS_KEY, password);
    storage.set(AUTO_KEY, '1');
    this.autoEnterPending = false;
    this.act((f) => {
      f.edit_account(account);
      f.edit_password(password);
      f.submit_login();
    });
  }

  enterSelectedCharacter(): void {
    const view = this.current.view;
    const chosen = view.characters[view.selected]?.name ?? '';
    if (chosen && storage.get(AUTO_KEY) === '1') {
      this.preferredChar = chosen;
      storage.set(CHAR_KEY, chosen);
    }
    this.autoEnterPending = false;
    this.act((f) => f.enter_game());
  }

  switchCharacter(): void {
    this.autoEnterPending = false;
    this.act((f) => f.back_to_character_select());
  }

  logoutAndClearAuto(): void {
    this.autoLoginPending = false;
    this.autoEnterPending = false;
    this.typedPassword = '';
    storage.remove(PASS_KEY);
    storage.remove(AUTO_KEY);
    this.act((f) => f.logout());
  }

  cancelAutoLogin(): void {
    this.autoLoginPending = false;
    this.autoEnterPending = false;
    storage.remove(AUTO_KEY);
    this.act((f) => f.logout());
  }

  get snapshot(): Snapshot {
    return this.current;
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
    const revision = this.facade.revision();
    if (revision === this.lastRevision) return;
    this.lastRevision = revision;
    this.current = this.snapshotNow();
    this.rememberAccount();
    this.handleAutoEnter();
    this.fetchMapFiles();
    for (const listener of this.listeners) listener();
  }

  private handleAutoEnter(): void {
    const view = this.current.view;
    if (view.screen === ScreenView.Login && view.status && this.autoLoginPending) {
      // Stop auto-retrying if the server rejected saved credentials or disconnected.
      this.autoLoginPending = false;
      this.autoEnterPending = false;
      return;
    }
    if (view.screen === ScreenView.InWorld) {
      this.autoLoginPending = false;
      this.autoEnterPending = false;
      const name = view.sheet?.name ?? '';
      if (name && storage.get(AUTO_KEY) === '1' && name !== this.preferredChar) {
        this.preferredChar = name;
        storage.set(CHAR_KEY, name);
      }
      return;
    }
    if (view.screen === ScreenView.CharacterSelect && this.autoEnterPending) {
      this.autoLoginPending = false;
      this.autoEnterPending = false;
      if (view.characters.length === 0) return;
      const idx = this.preferredChar
        ? Math.max(0, view.characters.findIndex((c) => c.name === this.preferredChar))
        : 0;
      queueMicrotask(() => {
        if (this.current.view.screen !== ScreenView.CharacterSelect) return;
        this.act((f) => {
          f.select_character(idx);
          f.enter_game();
        });
      });
    }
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
      heroNotices: this.readHeroNotices(),
      extras: this.readExtras(),
    };
  }

  private readExtras(): ExtrasData | null {
    const ex = this.facade.extras_view();
    if (!ex) return null;
    const take = <T extends { free: () => void }, R>(list: T[], map: (item: T) => R): R[] => {
      const out = list.map(map);
      for (const item of list) item.free();
      return out;
    };
    try {
      const r = ex.ranking;
      const v = ex.vending;
      const v3 = ex.v3;
      const data: ExtrasData = {
        ranking: {
          open: r.open,
          loading: r.loading,
          category: r.category,
          title: r.title,
          columns: [...r.columns],
          rows: take(r.rows, (row) => ({ c0: row.c0, c1: row.c1, c2: row.c2, c3: row.c3 })),
          error: r.error,
        },
        vending: {
          on_sale: v.on_sale,
          sale_ad: v.sale_ad,
          sale_items: take(v.sale_items, (i) => ({ slot: i.slot, name: i.name, quantity: i.quantity, icon_id: i.icon_id })),
          viewing: v.viewing,
          seller_id: v.seller_id,
          seller_name: v.seller_name,
          advertisement: v.advertisement,
          listings: take(v.listings, (l) => ({ slot: l.slot, name: l.name, quantity: l.quantity, unit_price: l.unit_price, icon_id: l.icon_id })),
          words: take(v.words, (w) => ({ author: w.author, word: w.word })),
        },
        craft_recipes: take(ex.craft_recipes, (c) => ({
          action: c.action,
          operation: c.operation,
          recipe: c.recipe,
          output_name: c.output_name,
          output_qty: c.output_qty,
          required_skill: c.required_skill,
          required_level: c.required_level,
          ingredients: c.ingredients,
          available: c.available,
        })),
        craft_status: ex.craft_status,
        task_extras: take(ex.task_extras, (t) => ({ id: t.id, title: t.title, can_reset: t.can_reset })),
        enemies: take(ex.enemies, (f) => ({ name: f.name, presence: f.presence })),
        blocked: take(ex.blocked, (f) => ({ name: f.name, presence: f.presence })),
        open_panel_request: ex.open_panel_request,
        feedback_answer: ex.feedback_answer,
        char_meta: take(ex.char_meta, (m) => ({ label: m.label, value: m.value })),
        portrait: ex.portrait,
        enhance_prompt: ex.enhance_prompt,
        craft_prompt_active: ex.craft_prompt_active,
        craft_prompt_action: ex.craft_prompt_action,
        craft_prompt_ok: ex.craft_prompt_ok,
        craft_prompt_text: ex.craft_prompt_text,
        resources: take(ex.resources, (n) => ({ id: n.id, name: n.name, kind: n.kind, x: n.x, y: n.y })),
        v3: {
          loaded: v3.loaded,
          message: v3.message,
          open_sheet: v3.open_sheet,
          sky_period: v3.sky_period,
          sky_summary: v3.sky_summary,
          sky_tides: [...v3.sky_tides],
          cp_total: v3.cp_total,
          cp_realm: v3.cp_realm,
          cp_advice: v3.cp_advice,
          cp_breakdown: v3.cp_breakdown,
          realms: take(v3.realms, (o) => ({
            id: o.id,
            label: o.label,
            map_name: o.map_name,
            fee_text: o.fee_text,
            affordable: o.affordable,
            timed_tiers: take(o.timed_tiers, (t) => ({ minutes: t.minutes, fee_text: t.fee_text, label: t.label })),
            active_remaining_secs: o.active_remaining_secs,
          })),
          gacha_tokens: v3.gacha_tokens,
          gacha_mythic_pity: v3.gacha_mythic_pity,
          gacha_rare_pity: v3.gacha_rare_pity,
          gacha_last_reward: v3.gacha_last_reward,
          gacha_last_batch: [...v3.gacha_last_batch],
          tower_ranks: take(v3.tower_ranks, (t) => ({ rank: t.rank, player: t.player, profession: t.profession, floor: t.floor, time_secs: t.time_secs, reward: t.reward })),
          titles: take(v3.titles, (t) => ({ id: t.id, name: t.name, category: t.category, tier: t.tier, condition: t.condition, bonus: t.bonus, owned: t.owned, equipped: t.equipped })),
          equipped_title_id: v3.equipped_title_id,
          equipped_title_name: v3.equipped_title_name,
          title_bonus: v3.title_bonus,
          title_owned: v3.title_owned,
          daily_caps: [...v3.daily_caps],
          map_recs: take(v3.map_recs, (m) => ({ map_name: m.map_name, track_code: m.track_code, tier_label: m.tier_label, status_code: m.status_code, cp_min: m.cp_min, scroll_ok: m.scroll_ok })),
          filter_recipes: take(v3.filter_recipes, (f) => ({ id: f.id, label: f.label, detail: f.detail })),
          alchemy_recipes: take(v3.alchemy_recipes, (a) => ({ id: a.id, label: a.label, detail: a.detail })),
          enchants: take(v3.enchants, (e) => ({ id: e.id, title: e.title, materials: e.materials })),
          active_timed_realm_map: v3.active_timed_realm_map,
          active_timed_realm_remaining_secs: v3.active_timed_realm_remaining_secs,
        },
      };
      r.free();
      v.free();
      v3.free();
      return data;
    } finally {
      ex.free();
    }
  }

  private readHeroNotices(): HeroNotice[] {
    const combat = this.facade.combat_view();
    if (!combat) return [];
    try {
      const items = combat.notices;
      const out = items.map((n) => ({ seq: n.seq, text: n.text }));
      for (const n of items) n.free();
      return out;
    } finally {
      combat.free();
    }
  }

  private rememberAccount(): void {
    const view = this.current.view;
    if (view.remember_account && view.account.trim()) {
      storage.set(ACCOUNT_KEY, view.account.trim());
    } else if (!view.remember_account) {
      storage.remove(ACCOUNT_KEY);
      storage.remove(PASS_KEY);
      storage.remove(AUTO_KEY);
    }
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
    const protocol = this.facade.engine_subprotocol();
    const ws = new WebSocket(this.wsUrl, protocol);
    ws.binaryType = 'arraybuffer';
    this.ws = ws;
    ws.onopen = () => {
      if (this.ws !== ws) return;
      if (ws.protocol !== protocol) {
        ws.close(4002, 'protocol mismatch');
        return;
      }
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
