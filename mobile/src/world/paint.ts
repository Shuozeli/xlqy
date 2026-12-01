// Draws world parts with the procedural art: cached ground cells and scene
// objects (byte-budgeted LRU), actors drawn live at their feet.

import {
  SpriteCache,
  actorColor,
  drawBurst,
  drawFigure,
  drawMount,
  frameOf,
  npcLook,
  objectMeta,
  playerLook,
  describedPart,
  materialOf,
  objectShape,
  paintObject,
  seedOf,
  stemOf,
  tileColor,
  type ActorCategory,
  type Ctx2D,
  type PixelCtx,
  type Pose,
} from '../art';
import { drawGroundCell, finePainter, groundCacheKey } from '../art/fine';
import { drawMonster } from '../art/fine/monsters';
import type { GroundCell } from '../art/fine/ground';
import type { Rgb8 } from '../art/color';
import type { SceneEntityView, SceneMapObjectView, SceneMapResourceView, ScenePlayerView } from '../generated/facade/xlqy_web_facade.js';
import type { Burst } from './actors';
import { inView, toScreen, type Camera } from './camera';
import type { Glide } from './motion';
import { actorSheet, animatedFrame, packagePath, tilePath } from './paths';

/** Largest cached side of a scene object (the rect stretches it back). */
/** Largest cached side of one object image, device px. */
const MAX_OBJECT_SIDE = 1400;
const FALLBACK_TILE: readonly [number, number, number] = [70, 96, 62];
/** Source professions (xlqy_core view: 释家 1, 儒家 2, 道家 3) -> figure looks. */
const PROFESSION: Record<string, string> = { 释家: 'warrior', 儒家: 'mage', 道家: 'taoist' };
/** xlqy_core Gender::Male is wire 1. */
const MALE = 1;

/** What the last frame drew from the map data (read by the E2E). */
export interface FrameStats {
  tiles: number;
  tileHits: number;
  objects: number;
  objectHits: number;
  actors: number;
}

export class Painter {
  private readonly cache = new SpriteCache({ budgetBytes: 96 * 1024 * 1024 });
  /** Device pixels per CSS pixel (set by the renderer each frame). */
  dpr = 1;
  stats: FrameStats = { tiles: 0, tileHits: 0, objects: 0, objectHits: 0, actors: 0 };

  beginFrame(): void {
    this.stats = { tiles: 0, tileHits: 0, objects: 0, objectHits: 0, actors: 0 };
  }

  constructor(readonly ctx: CanvasRenderingContext2D) {}

  ground(camera: Camera, map: SceneMapResourceView, now: number): void {
    const cellW = map.world_w / map.tile_cols;
    const cellH = map.world_h / map.tile_rows;
    const c0 = Math.max(0, Math.floor((camera.cx - camera.halfW) / cellW));
    const c1 = Math.min(map.tile_cols - 1, Math.floor((camera.cx + camera.halfW) / cellW));
    const r0 = Math.max(0, Math.floor((camera.cy - camera.halfH) / cellH));
    const r1 = Math.min(map.tile_rows - 1, Math.floor((camera.cy + camera.halfH) / cellH));
    const water = Math.floor(now / 220) % 8;
    const s = camera.scale;
    // Device pixels per cell, quantised so zoom steps reuse cached cells.
    const pw = Math.max(16, Math.round((cellW * s * this.dpr) / 16) * 16);
    const ph = Math.max(8, Math.round((cellH * s * this.dpr) / 8) * 8);
    for (let row = r0; row <= r1; row++) {
      for (let col = c0; col <= c1; col++) {
        const here = this.cellSample(map, col, row);
        if (!here) continue;
        this.stats.tiles++;
        if (here.known) this.stats.tileHits++;
        const at = (dc: number, dr: number) => this.cellSample(map, col + dc, row + dr);
        const cell: GroundCell = {
          color: here.color,
          rough: here.rough,
          neighbours: { n: at(0, -1), s: at(0, 1), e: at(1, 0), w: at(-1, 0), ne: at(1, -1), nw: at(-1, -1), se: at(1, 1), sw: at(-1, 1) },
          seedX: col,
          seedY: row,
        };
        const wet = isWater(here.color) || Object.values(cell.neighbours).some((n) => n && isWater(n.color));
        const frame = wet ? water : 0;
        const key = `g:${groundCacheKey(cell)}:${frame}:${pw}x${ph}`;
        const sprite = this.cache.get(key, pw, ph, (ctx) => drawGroundCell(ctx as unknown as CanvasRenderingContext2D, pw, ph, cell, frame));
        const [x, y] = toScreen(camera, col * cellW, row * cellH);
        // +0.5 px overlap hides hairline seams between cells.
        this.ctx.drawImage(sprite as CanvasImageSource, x, y, cellW * s + 0.5, cellH * s + 0.5);
      }
    }
  }

  /** A map cell's ground colour from the tile table (null outside the map). */
  private cellSample(map: SceneMapResourceView, col: number, row: number): { color: Rgb8; rough: number; known: boolean } | null {
    if (col < 0 || row < 0 || col >= map.tile_cols || row >= map.tile_rows) return null;
    const encoded = map.tile_indices[row * map.tile_cols + col];
    const name = encoded > 0 ? map.tile_names[encoded - 1] : undefined;
    if (!name) return null;
    const meta = tileColor(tilePath(map.tile_base, name));
    return { color: meta?.color ?? FALLBACK_TILE, rough: meta?.rough ?? 20, known: Boolean(meta) };
  }

  object(camera: Camera, object: SceneMapObjectView, now: number): void {
    const frames = Math.max(1, object.frame_count);
    const frame = frames > 1 ? Math.floor(now / Math.max(60, object.frame_interval || 120)) % frames : 0;
    const path = animatedFrame(packagePath(object.sprite), frame);
    const meta = objectMeta(path) ?? objectMeta(packagePath(object.sprite));
    this.stats.objects++;
    if (!meta || meta.x1 <= meta.x0 || meta.y1 <= meta.y0) return;
    this.stats.objectHits++;
    // World px per source-image px (the map rect may stretch the image).
    const sx = (object.x2 - object.x1) / meta.w;
    const sy = (object.y2 - object.y1) / meta.h;
    const bw = meta.x1 - meta.x0;
    const bh = meta.y1 - meta.y0;
    // Draw at screen resolution, quantised so zoom steps reuse the cache.
    const screen = camera.scale * this.dpr * Math.max(sx, sy);
    const k = Math.min(Math.max(0.25, Math.round(screen * 4) / 4), MAX_OBJECT_SIDE / Math.max(bw, bh));
    const cw = Math.max(1, Math.ceil(bw * k));
    const ch = Math.max(1, Math.ceil(bh * k));
    const material = materialOf(path, meta.color, meta.cover);
    const name = describedPart(path);
    const mask = objectShape(path) ?? objectShape(packagePath(object.sprite));
    const seed = seedOf(stemOf(path));
    const sprite = this.cache.get(`o:${path}:${k}`, cw, ch, (ctx) => {
      const painter = finePainter(material, name);
      if (painter) {
        painter(ctx as unknown as CanvasRenderingContext2D, { box: { x0: 0, y0: 0, x1: cw, y1: ch }, color: meta.color, seed, frame: frameOf(path), mask, name });
        return;
      }
      const pixels = ctx as unknown as PixelCtx;
      const image = pixels.createImageData(cw, ch);
      paintObject(image, { material, box: { x0: 0, y0: 0, x1: cw, y1: ch }, mask, color: meta.color, seed, frame: frameOf(path), scale: k });
      pixels.putImageData(image, 0, 0);
    });
    const [x, y] = toScreen(camera, object.x1 + meta.x0 * sx, object.y1 + meta.y0 * sy);
    this.ctx.drawImage(sprite as CanvasImageSource, x, y, bw * sx * camera.scale, bh * sy * camera.scale);
  }

  hero(camera: Camera, glide: Glide, player: ScenePlayerView, profession: string, attack: number | null, now: number, sitting = false): void {
    const variant = `${PROFESSION[profession] ?? 'warrior'}-${player.gender === MALE ? 'male' : 'female'}`;
    const look = playerLook(variant, 0, 1, 84 * camera.scale);
    const dir = glide.moving && glide.heading >= 0 ? glide.heading : player.direction;
    this.stats.actors++;
    this.figure(camera, glide, dir, player.dead ? 'dead' : look, attack, now, player.mounted, sitting);
    this.label(camera, glide, 84, '', 0, 0);
  }

  entity(camera: Camera, glide: Glide, e: SceneEntityView, attack: number | null, now: number): void {
    const dir = glide.moving && glide.heading >= 0 ? glide.heading : e.direction;
    this.stats.actors++;
    const sheet = actorSheet(e.sprite_asset);
    const color = sheet ? actorColor(sheet[0] as ActorCategory, sheet[1]) : undefined;
    const ctx = this.ctx as unknown as Ctx2D;
    const [fx, fy] = toScreen(camera, glide.x, glide.y);
    const phase = (now / (glide.moving ? 700 : 1600)) % 1;
    let height = 84;
    if (e.kind === 'player') {
      const variants = ['warrior-male', 'warrior-female', 'taoist-male', 'taoist-female', 'mage-male', 'mage-female'];
      const look = playerLook(variants[seedOf(e.name) % variants.length], seedOf(e.name) % 7, 1, 84 * camera.scale);
      this.figure(camera, glide, dir, e.hp_max > 0 && e.hp <= 0 ? 'dead' : look, attack, now, false);
    } else if (e.kind === 'npc' || e.kind === 'task') {
      drawFigure(ctx, fx, fy, dir, 'idle', phase, npcLook(sheet?.[1] ?? e.name, color, 80 * camera.scale));
      height = 80;
    } else if (e.kind === 'drop' || e.kind === 'item') {
      drawBurst(ctx, fx, fy - 8 * camera.scale, 12 * camera.scale, 0.35 + 0.1 * Math.sin(now / 200), [230, 200, 90], seedOf(e.id));
      height = 24;
    } else {
      height = e.is_boss ? 96 : 64;
      const dead = e.hp_max > 0 && e.hp <= 0;
      const pose = dead ? 'dead' : attack !== null ? 'attack' : glide.moving ? 'walk' : 'idle';
      drawMonster(this.ctx, {
        feetX: fx,
        feetY: fy,
        height: height * camera.scale,
        dir,
        pose,
        phase: attack !== null ? attack : phase,
        name: e.name,
        boss: e.is_boss,
        color: color ?? undefined,
      });
      if (e.is_boss) height *= 1.5;
    }
    const showBar = e.kind === 'enemy' || (e.hp_max > 0 && e.hp < e.hp_max);
    this.label(camera, glide, height, e.name, showBar ? e.hp : 0, showBar ? e.hp_max : 0);
  }

  burst(camera: Camera, burst: Burst, p: number): void {
    if (!inView(camera, burst.x - 100, burst.y - 100, burst.x + 100, burst.y + 100)) return;
    const [x, y] = toScreen(camera, burst.x, burst.y);
    drawBurst(this.ctx as unknown as Ctx2D, x, y, 60 * camera.scale, p, [255, 200, 120], seedOf(burst.seed));
  }

  marker(camera: Camera, x: number, y: number, p: number): void {
    const [sx, sy] = toScreen(camera, x, y);
    const ctx = this.ctx;
    ctx.strokeStyle = `rgba(120, 240, 200, ${1 - p})`;
    ctx.lineWidth = 2;
    ctx.beginPath();
    ctx.ellipse(sx, sy, (8 + p * 14) * camera.scale, (4 + p * 7) * camera.scale, 0, 0, Math.PI * 2);
    ctx.stroke();
  }

  private figure(camera: Camera, glide: Glide, dir: number, look: ReturnType<typeof playerLook> | 'dead', attack: number | null, now: number, mounted: boolean, sitting = false): void {
    const [fx, fy] = toScreen(camera, glide.x, glide.y);
    const ctx = this.ctx as unknown as Ctx2D;
    if (look === 'dead') {
      drawFigure(ctx, fx, fy, dir, 'dead', 0, playerLook('warrior-male', 0, 0, 84 * camera.scale));
      return;
    }
    if (mounted) {
      drawMount(ctx, fx, fy, dir, glide.moving, (now / 600) % 1, look, 1);
      return;
    }
    const pose: Pose = attack !== null ? 'attack' : glide.moving ? 'walk' : sitting ? 'sit' : 'idle';
    const phase = attack !== null ? attack : (now / (glide.moving ? 640 : 1800)) % 1;
    drawFigure(ctx, fx, fy, dir, pose, phase, look);
  }

  private label(camera: Camera, glide: Glide, height: number, name: string, hp: number, hpMax: number): void {
    const [x, y] = toScreen(camera, glide.x, glide.y - height - 10);
    const ctx = this.ctx;
    if (hpMax > 0) {
      const w = 40;
      ctx.fillStyle = 'rgba(0,0,0,0.55)';
      ctx.fillRect(x - w / 2, y, w, 4);
      ctx.fillStyle = '#e0524a';
      ctx.fillRect(x - w / 2, y, (w * Math.max(0, hp)) / hpMax, 4);
    }
    if (!name) return;
    ctx.font = '12px system-ui, sans-serif';
    ctx.textAlign = 'center';
    ctx.lineWidth = 3;
    ctx.strokeStyle = 'rgba(0,0,0,0.7)';
    ctx.strokeText(name, x, y - 3);
    ctx.fillStyle = '#f4ecd2';
    ctx.fillText(name, x, y - 3);
  }
}

function isWater([r, g, b]: readonly [number, number, number]): boolean {
  return b > r + 12 && b >= g - 4;
}
