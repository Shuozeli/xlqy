// FrameSource over the current web-facade projection (SceneView + the map
// frame view). It converts once per facade revision; per frame it only
// interpolates positions between the last two samples. Facade API v2 (M2)
// replaces the per-revision getter walk with one packed `render_frame()` read.

import type { SceneMapObjectView, SceneMapResourceView, SceneView } from '../generated/facade/xlqy_web_facade.js';
import type { GameDriver } from '../app/driver';
import { ActorAction, type Actor, type FrameSource, type MapData, type MapObjects, packagePath } from './frame_source';

/** Atlas lookups the source needs; implemented by the renderer's ArtTable. */
export interface LookResolver {
  hasSprite(key: string): boolean;
  hasComposite(prefix: string): boolean;
}

const ATTACK_MS = 800;
/** A new sample is eased in over the time since the previous one, within these bounds (ms). */
const LERP_MIN_MS = 40;
const LERP_MAX_MS = 300;
/** A jump this long (world px) is a teleport: no easing. */
const SNAP_PX = 480;

function objects(list: SceneMapObjectView[]): MapObjects {
  const n = list.length;
  const out = {
    count: n,
    x1: new Int32Array(n),
    y1: new Int32Array(n),
    x2: new Int32Array(n),
    y2: new Int32Array(n),
    sortY: new Int32Array(n),
    frames: new Uint16Array(n),
    frameMs: new Uint16Array(n),
    sprite: new Array<string>(n),
  };
  for (let i = 0; i < n; i += 1) {
    const o = list[i];
    out.x1[i] = o.x1;
    out.y1[i] = o.y1;
    out.x2[i] = o.x2;
    out.y2[i] = o.y2;
    out.sortY[i] = o.sort_y;
    out.frames[i] = Math.max(1, o.frame_count);
    // KmObj::NextFrame: advance when the post-incremented 40 ms tick exceeds the interval.
    out.frameMs[i] = 40 * (Math.max(0, o.frame_interval) + 1);
    out.sprite[i] = packagePath(o.sprite);
    o.free();
  }
  return out;
}

export function mapDataOf(view: SceneMapResourceView): MapData {
  const tileDir = packagePath(view.tile_base.replace(/\/+$/, ''));
  return {
    map: view.map,
    worldW: view.world_w,
    worldH: view.world_h,
    tileCols: view.tile_cols,
    tileRows: view.tile_rows,
    tileDir,
    tileNames: view.tile_names,
    tileIndices: Uint16Array.from(view.tile_indices),
    ground: objects(view.ground_objects),
    scene: objects(view.scene_objects),
  };
}

/** 门派 -> body: 释家 warrior, 道家 taoist, 儒家 mage (server snapshot.rs, the atlas manifest). */
const JOBS: readonly [RegExp, string][] = [[/儒|法|mage/, 'mage'], [/道|taoist/, 'taoist'], [/释|武|warrior/, 'warrior']];

/**
 * `player/<variant>` of a player: the facade's own sheet (`orig_sheet`
 * `player/mage-female`, what the desktop draws) when it names one, else the
 * 门派 label (释家/道家/儒家, as the server sends it) and gender (0 男, 1 女).
 */
export function playerVariant(sheet: string, profession: string, gender: number): string {
  const exact = sheet.match(/^player\/((?:warrior|mage|taoist)-(?:male|female))$/);
  if (exact) return `player/${exact[1]}`;
  const p = profession.toLowerCase();
  const job = JOBS.find(([re]) => re.test(p))?.[1] ?? 'warrior';
  return `player/${job}-${gender === 1 ? 'female' : 'male'}`;
}

/**
 * Source facing (0 south, 1 south-west … 6 east, 7 south-east) of a move by
 * (dx, dy): xlqy_core::source_direction_from_vector (KmNpc tangent bands).
 */
export function sourceDirectionFromVector(dx: number, dy: number): number {
  if (Math.abs(dx) <= Number.EPSILON) return dy >= 0 ? 0 : 4;
  if (Math.abs(dy) <= Number.EPSILON) return dx >= 0 ? 6 : 2;
  const tangent = Math.abs((dy * 1000) / dx);
  if (tangent >= 1207) return dy > 0 ? 0 : 4;
  if (tangent >= 207) return dx > 0 ? (dy > 0 ? 7 : 5) : dy > 0 ? 1 : 3;
  return dx > 0 ? 6 : 2;
}

/**
 * Clothes and weapon look ids of a sprite extra (`cloth=2&weapon=7…`), 1..11.
 * As the desktop draws them (frames/player/render.rs): clothes at least 1,
 * weapon 0 is bare hands (no weapon layer).
 */
export function equipmentLooks(extra: string): { cloth: number; weapon: number } {
  const read = (key: string) => {
    const m = extra.match(new RegExp(`(?:^|&)${key}=(\\d+)`));
    const raw = m ? Number(m[1]) & 0xff : 0;
    return raw >= 1 && raw <= 11 ? raw : 0;
  };
  return { cloth: Math.max(1, read('cloth')), weapon: read('weapon') };
}

/** Atlas key of an actor sheet (`static/enemies/sheets/<id>.png` -> `enemies/<id>`). */
export function sheetKey(sheet: string): string {
  const m = sheet.match(/^static\/(enemies|npcs|pets|summons)\/sheets\/([0-9a-f]+)\.png$/);
  return m ? `${m[1]}/${m[2]}` : '';
}

/** Travel (world px) that sets a running actor's facing: positions step on the 64x32 cell grid, so shorter hops would tip it diagonal. */
export const HEADING_PX = 32;

interface Tracked extends Actor {
  /** Facing of the actor's travel (-1: none yet), measured from (hx, hy). */
  heading: number;
  hx: number;
  hy: number;
  /** Easing from (fx, fy) at `t0` to the sample (tx, ty) over `dur` ms. */
  fx: number;
  fy: number;
  tx: number;
  ty: number;
  t0: number;
  dur: number;
  sampledAt: number;
  movedAt: number;
}

type ActorInfo = Pick<Actor, 'look' | 'composite' | 'name' | 'kind' | 'hp' | 'hpMax' | 'tap' | 'cloth' | 'weapon'>;

export class FacadeFrameSource implements FrameSource {
  private mapData: MapData | null = null;
  private mapName = '';
  private revision = -1;
  private readonly tracked = new Map<string, Tracked>();
  private list: Tracked[] = [];
  private heroActor: Tracked | null = null;
  private lastFxSeq = -1;
  /** Atlas keys the session wanted but the atlas does not have. */
  readonly missing = new Set<string>();

  constructor(
    private readonly driver: GameDriver,
    private readonly looks: LookResolver,
  ) {}

  map(): MapData | null {
    const name = this.driver.snapshot.view.sheet?.map ?? '';
    if (name && name !== this.mapName) {
      const view = this.driver.readMapScene();
      if (view) {
        this.mapData = mapDataOf(view);
        this.mapName = name;
      }
    }
    return this.mapName === name ? this.mapData : null;
  }

  hero(): Actor | null {
    return this.heroActor;
  }

  actors(now: number): readonly Actor[] {
    const snap = this.driver.snapshot;
    if (snap.revision !== this.revision && snap.scene) {
      this.revision = snap.revision;
      this.convert(snap.scene, snap.view.sheet?.profession ?? '', now);
    }
    for (const a of this.list) {
      const k = a.dur > 0 ? Math.min(1, (now - a.t0) / a.dur) : 1;
      a.x = a.fx + (a.tx - a.fx) * k;
      a.y = a.fy + (a.ty - a.fy) * k;
    }
    return this.list;
  }

  private actorLook(sheet: string): string {
    const key = sheetKey(sheet);
    if (key && this.looks.hasSprite(key)) return key;
    if (key) this.missing.add(key);
    return '';
  }

  private convert(scene: SceneView, heroProfession: string, now: number): void {
    const attacking = new Set<string>();
    for (const fx of scene.fx) {
      if (fx.seq > this.lastFxSeq) {
        this.lastFxSeq = Math.max(this.lastFxSeq, fx.seq);
        attacking.add(fx.actor_id);
      }
    }
    const seen = new Set<string>();
    const next: Tracked[] = [];
    const p = scene.player;
    const hero = this.upsert('hero', now, p.x, p.y, p.direction, {
      look: playerVariant('', heroProfession, p.gender), composite: true, name: '', kind: 'hero',
      hp: p.life, hpMax: p.life_max, tap: '', ...equipmentLooks(p.sprite_extra),
    }, attacking.has(''), p.moving);
    hero.mounted = p.mounted;
    seen.add('hero');
    next.push(hero);
    this.heroActor = hero;
    for (const e of scene.entities) {
      const isPlayer = /player/i.test(e.kind);
      const look = isPlayer
        ? { look: playerVariant(e.orig_sheet, e.profession, /female|女/.test(e.orig_sheet) ? 1 : 0), composite: true }
        : { look: this.actorLook(e.orig_sheet), composite: false };
      const a = this.upsert(e.id, now, e.x, e.y, e.direction, {
        ...look, name: e.name, kind: e.kind, hp: e.hp, hpMax: e.hp_max, tap: e.tap, ...equipmentLooks(e.sprite_extra),
      }, attacking.has(e.id), null);
      seen.add(e.id);
      next.push(a);
    }
    for (const id of [...this.tracked.keys()]) if (!seen.has(id)) this.tracked.delete(id);
    this.list = next;
  }

  private upsert(id: string, now: number, x: number, y: number, direction: number, info: ActorInfo,
    attacking: boolean, moving: boolean | null): Tracked {
    let a = this.tracked.get(id);
    if (!a) {
      a = { id, ...info, mounted: false, x, y, fx: x, fy: y, tx: x, ty: y, t0: now, dur: 0, direction,
        action: ActorAction.Stand, since: now, hpRatio: 1, top: NaN, sampledAt: now, movedAt: -1e9, heading: -1, hx: x, hy: y };
      this.tracked.set(id, a);
    }
    const moved = Math.abs(x - a.tx) + Math.abs(y - a.ty) > 1;
    if (moved && Math.hypot(x - a.hx, y - a.hy) >= HEADING_PX) {
      a.heading = sourceDirectionFromVector(x - a.hx, y - a.hy);
      a.hx = x;
      a.hy = y;
    }
    if (moved) {
      const jump = Math.hypot(x - a.x, y - a.y);
      a.fx = jump > SNAP_PX ? x : a.x;
      a.fy = jump > SNAP_PX ? y : a.y;
      a.t0 = now;
      a.dur = Math.min(LERP_MAX_MS, Math.max(LERP_MIN_MS, now - a.sampledAt));
      a.movedAt = now;
    }
    a.sampledAt = now;
    const running = moving ?? (moved || (a.action === ActorAction.Run && now - a.movedAt < 400));
    const dead = info.kind !== 'hero' && info.hpMax > 0 && info.hp <= 0;
    const action: ActorAction = dead ? ActorAction.Die
      : attacking ? ActorAction.Attack
      : running ? ActorAction.Run
      : a.action === ActorAction.Attack && now - a.since < ATTACK_MS ? ActorAction.Attack
      : ActorAction.Stand;
    if (action !== a.action) a.since = now;
    a.action = action;
    a.tx = x;
    a.ty = y;
    // While it runs an actor faces where it goes (the desktop's remote
    // presentation; the facade's direction is the last stop's for other
    // actors and for the hero under 前往); standing, the server's facing.
    a.direction = action === ActorAction.Run && a.heading >= 0 ? a.heading : direction;
    if (action !== ActorAction.Run) {
      // A new run measures its own heading from where it starts.
      a.heading = -1;
      a.hx = x;
      a.hy = y;
    }
    a.hpRatio = info.hpMax > 0 ? Math.max(0, info.hp / info.hpMax) : 1;
    Object.assign(a, info);
    return a;
  }
}
