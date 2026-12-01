// What the renderer draws, as plain typed data. The renderer never calls the
// facade per frame: a source converts a facade snapshot once per revision
// (and, from M1, reads facade API v2 `render_frame()`), then the renderer
// interpolates.

/** Map frame data, converted once per map. */
export interface MapData {
  readonly map: string;
  readonly worldW: number;
  readonly worldH: number;
  readonly tileCols: number;
  readonly tileRows: number;
  /** `assets/`-relative tile directory, e.g. "tiles/杭州城". */
  readonly tileDir: string;
  readonly tileNames: readonly string[];
  /** One-based indices into `tileNames`; 0 = empty cell. */
  readonly tileIndices: Uint16Array;
  readonly ground: MapObjects;
  readonly scene: MapObjects;
}

/** Struct-of-arrays map objects; `sprite[i]` is an `assets/`-relative path. */
export interface MapObjects {
  readonly count: number;
  readonly x1: Int32Array;
  readonly y1: Int32Array;
  readonly x2: Int32Array;
  readonly y2: Int32Array;
  readonly sortY: Int32Array;
  readonly frames: Uint16Array;
  readonly frameMs: Uint16Array;
  readonly sprite: readonly string[];
}

export const ActorAction = { Stand: 0, Run: 1, Attack: 2, Die: 3 } as const;
export type ActorAction = (typeof ActorAction)[keyof typeof ActorAction];

/** One actor as the renderer sees it. `look` names an atlas sprite or composite. */
export interface Actor {
  id: string;
  /** Atlas key of a single sprite (`enemies/<id>`) or a composite prefix (`player/warrior-male`). */
  look: string;
  composite: boolean;
  mounted: boolean;
  x: number;
  y: number;
  direction: number;
  action: ActorAction;
  /** ms timestamp the current action started (animation clock origin). */
  since: number;
  hpRatio: number;
  /** Shown name (empty: no label). */
  name: string;
  /** Facade entity kind (`npc`, `monster`, `player`, `pet`, `drop`, …); `hero` for the hero. */
  kind: string;
  hp: number;
  hpMax: number;
  /** What a tap does (`attack`, `talk`, `pickup`; empty: nothing). */
  tap: string;
  /** Equipment looks of a player composite (clothes and weapon ids, 1..11). */
  cloth: number;
  weapon: number;
  /** World y of the drawn sprite's top edge, set by the renderer each frame (NaN: not drawn). */
  top: number;
}

export interface FrameSource {
  /** Current map data, or null while it loads. */
  map(): MapData | null;
  /** Hero and visible actors for the render clock `now` (ms). */
  actors(now: number): readonly Actor[];
  /** The hero (also included in `actors`). */
  hero(): Actor | null;
}

/** Map-frame sprite reference -> `assets/`-relative path (tools/mobile_atlas/map_resource.py). */
export function packagePath(reference: string): string {
  let path = reference.replace(/^\/+/, '');
  for (const prefix of ['static/', 'assets/']) {
    if (path.startsWith(prefix)) path = path.slice(prefix.length);
  }
  if (path.startsWith('png/source/tile/')) return `tiles/${path.slice('png/source/tile/'.length)}`;
  if (path.startsWith('png/source/image/')) return `img/${path.slice('png/source/image/'.length)}`;
  return path;
}

/** The atlas key of a map object image: its path without `_fNNN.png`. */
export function objectKey(path: string): string {
  return path.replace(/_f\d{3}\.png$/, '');
}
