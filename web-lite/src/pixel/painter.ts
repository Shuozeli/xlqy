// Pure 2D flat top-down pixel renderer ("魔塔" / Magic Tower style):
// every 32x32 world tile is one flat 16x16 art-pixel square scaled 2x to 32x32 CSS px
// (40x22.5 squares on 1280x720 desktop = 1:1 original PC field of view!).
// Every hero, NPC, monster, pet, and item drop renders as a crisp <=28x28 outlined
// 魔塔 portrait strictly centered inside its 32x32 CSS px square.

import type { SceneEntityView, SceneMapGridView, SceneMapResourceView, ScenePlayerView } from '../generated/facade/xlqy_web_facade.js';
import type { Burst } from '../world/actors';
import { inView, toScreen, type Camera } from '../world/camera';
import type { Glide } from '../world/motion';
import { actorSprite, flies, heroSprite, mountSprite, otherPlayer, resourceLook, type ResourceLook } from './looks';
import { has, ready } from './sprites';
import { hash } from './tones';
import { CHUNK_TILES, GRID_WORLD_PER_PX, TILE_PX, TILE_WORLD, TowerMap, actorTileIcon, mountedTileIcon, resourceTileIcon } from './tower';

const MALE = 1;
/** What a frame drew, for review & diagnostics. */
export interface FrameStats { tiles: number; tileHits: number; objects: number; objectHits: number; actors: number }
interface Label { x: number; y: number; name: string; hp: number; hpMax: number; tone: string }
interface ActorStamp {
  x: number;
  y: number;
  sprite?: string;
  mount?: string;
  flip: boolean;
  alpha: number;
  drop?: number;
  resource?: { kind: ResourceLook; name: string };
  corners?: string;
  base?: string;
}

export class PixelPainter {
  private readonly ctx: CanvasRenderingContext2D;
  private readonly buffer = document.createElement('canvas');
  private readonly tower = new TowerMap();
  private labels: Label[] = [];
  private actorStamps: ActorStamp[] = [];
  dpr = 1;
  stats: FrameStats = { tiles: 0, tileHits: 0, objects: 0, objectHits: 0, actors: 0 };

  constructor(readonly screen: CanvasRenderingContext2D) {
    this.ctx = this.buffer.getContext('2d', { alpha: false })!;
  }

  /** CSS px per art pixel: zoomed in (~12 tiles tall desktop, ~8.5 tiles wide portrait)
   *  so characters look large and crisp while the world data model stays unchanged. */
  unit(width: number, height: number): number {
    const wanted = height >= width ? width / (8.5 * TILE_PX) : height / (12 * TILE_PX);
    return Math.max(2, Math.round(wanted * this.dpr)) / this.dpr;
  }

  beginFrame(width: number, height: number): void {
    this.stats = { tiles: 0, tileHits: 0, objects: 0, objectHits: 0, actors: 0 };
    this.labels = [];
    this.actorStamps = [];
    const u = this.unit(width, height);
    const w = Math.ceil(width / u) + 1, h = Math.ceil(height / u) + 1;
    if (this.buffer.width !== w || this.buffer.height !== h) {
      this.buffer.width = w;
      this.buffer.height = h;
    }
    this.ctx.imageSmoothingEnabled = false;
  }

  private at(camera: Camera, x: number, y: number): [number, number] {
    const [sx, sy] = toScreen(camera, x, y);
    const k = camera.scale * GRID_WORLD_PER_PX;
    return [Math.round(sx / k), Math.round(sy / k)];
  }

  /** Draw the flat 2D tile-grid map chunks + animated flat portal squares. */
  ground(camera: Camera, map: SceneMapResourceView, grid: SceneMapGridView | null = null, now = 0): void {
    this.tower.use(map, grid);
    const cw = CHUNK_TILES * TILE_WORLD;
    const x0 = Math.floor((camera.cx - camera.halfW) / cw);
    const y0 = Math.floor((camera.cy - camera.halfH) / cw);
    for (let cy = y0; cy * cw < camera.cy + camera.halfH + TILE_WORLD; cy++) {
      for (let cx = x0; cx * cw < camera.cx + camera.halfW + TILE_WORLD; cx++) {
        this.stats.tiles++;
        this.stats.tileHits++;
        const [x, y] = this.at(camera, cx * cw, cy * cw);
        this.ctx.drawImage(this.tower.chunk(cx, cy), x, y);
      }
    }
    for (const p of this.tower.portals) {
      const wx = p.gx * TILE_WORLD, wy = p.gy * TILE_WORLD;
      if (!inView(camera, wx, wy, wx + TILE_WORLD, wy + TILE_WORLD, TILE_WORLD)) continue;
      this.stats.objects++;
      this.stats.objectHits++;
      const [px, py] = this.at(camera, wx, wy);
      this.portalTile(px, py, now);
    }
  }

  hero(camera: Camera, glide: Glide, player: ScenePlayerView, profession: string, attack: number | null, now: number): void {
    const dir = glide.moving && glide.heading >= 0 ? glide.heading : player.direction;
    this.stats.actors++;
    const [cx, cy] = this.at(camera, glide.x, glide.y);
    const sheet = heroSprite(profession, player.gender === MALE);
    const row = dir === 2 || dir === 6 ? 's' : dir >= 3 && dir <= 5 ? 'b' : 'f';
    const flip = dir >= 5;
    let sprite = `${sheet}_${row}0`;
    let dx = 0, dy = 0;
    if (player.dead) {
      sprite = `${sheet}_f0`;
    } else if (attack !== null) {
      sprite = `${sheet}_${row}3`;
      dx = Math.round(Math.sin(attack * Math.PI) * 2) * (dir === 0 || dir === 4 ? 0 : flip ? 1 : -1);
    } else if (player.mounted) {
      dy = Math.round(Math.sin(now / 320));
    } else if (glide.moving) {
      const step = Math.floor(now / 140) % 4;
      sprite = `${sheet}_${row}${[1, 0, 2, 0][step]}`;
      dy = step % 2 ? -1 : 0;
    }
    this.actorStamps.push({
      x: cx + dx,
      y: cy + dy,
      sprite,
      mount: player.mounted && !player.dead ? mountSprite(profession) : undefined,
      flip: player.dead ? false : flip,
      alpha: player.dead ? 0.45 : 1,
      corners: player.mounted && !player.dead ? '#6ee6d4' : '#f6d76b',
    });
  }

  entity(camera: Camera, glide: Glide, e: SceneEntityView, attack: number | null, now: number, selected = false): void {
    const dir = glide.moving && glide.heading >= 0 ? glide.heading : e.direction;
    this.stats.actors++;
    const [cx, cy] = this.at(camera, glide.x, glide.y);
    const dead = e.hp_max > 0 && e.hp <= 0;
    let tone = '#ffe9a8';
    if (e.kind === 'player') {
      const sheet = otherPlayer(e);
      const row = dir === 2 || dir === 6 ? 's' : dir >= 3 && dir <= 5 ? 'b' : 'f';
      const flip = dir >= 5;
      const step = glide.moving ? Math.floor(now / 140) % 4 : 0;
      const frame = attack !== null ? 3 : glide.moving ? [1, 0, 2, 0][step] : 0;
      this.actorStamps.push({
        x: cx,
        y: cy + (glide.moving && step % 2 ? -1 : 0),
        sprite: `${sheet}_${row}${frame}`,
        flip: dead ? false : flip,
        alpha: dead ? 0.45 : 1,
        corners: selected ? '#ff7a5c' : undefined,
        base: '#7cc8f5',
      });
      tone = '#bfe8ff';
    } else if (e.kind === 'drop' || e.kind === 'item') {
      this.actorStamps.push({ x: cx, y: cy, flip: false, alpha: 1, drop: now });
      tone = '#ffffff';
    } else {
      const res = resourceLook(e);
      if (res) {
        const resColor = res === 'stone' || res === 'spring' ? '#5eddf5' : res === 'ore' || res === 'chest' ? '#e8b85c' : '#7ae39a';
        tone = res === 'stone' || res === 'spring' ? '#9ef0ff' : res === 'ore' || res === 'chest' ? '#ffe094' : '#a8f5b8';
        this.actorStamps.push({
          x: cx,
          y: cy,
          flip: false,
          alpha: dead ? 0.45 : 1,
          resource: { kind: res, name: e.name },
          corners: selected ? '#6ee6d4' : undefined,
          base: resColor,
        });
      } else {
        const sprite = actorSprite(e);
        const calm = e.kind === 'npc' || e.kind === 'task';
        if (!calm) tone = e.kind === 'enemy' || e.hp_max > 0 ? '#ffc2b0' : '#c9f2b8';
        if (e.is_boss) tone = '#ff9a5a';
        const right = !calm && dir >= 5;
        const lunge = attack !== null ? Math.round(Math.sin(attack * Math.PI) * 2) * (right ? 1 : -1) : 0;
        const bob = glide.moving ? (Math.floor(now / 140) % 2 ? -1 : 0) : flies(sprite) ? Math.round(Math.sin(now / 260 + cx)) : 0;
        this.actorStamps.push({
          x: cx + lunge,
          y: cy + bob,
          sprite,
          flip: right,
          alpha: dead ? 0.45 : 1,
          corners: selected ? '#ff7a5c' : e.is_boss ? '#ff9a3d' : undefined,
          base: e.is_boss ? undefined : calm ? '#f2d479' : (e.kind === 'enemy' || e.hp_max > 0 ? '#e8685a' : '#8ed98c'),
        });
      }
    }
    const bar = e.kind === 'enemy' || (e.hp_max > 0 && e.hp < e.hp_max);
    this.labels.push({ x: cx, y: cy - 10, name: e.name, hp: bar ? e.hp : 0, hpMax: bar ? e.hp_max : 0, tone });
  }

  private portalTile(px: number, py: number, now: number): void {
    const ctx = this.ctx;
    ctx.fillStyle = '#1b3545';
    ctx.fillRect(px + 1, py + 1, 14, 14);
    ctx.fillStyle = '#3a9fb8';
    ctx.fillRect(px + 2, py + 2, 12, 12);
    ctx.fillStyle = '#1b3545';
    ctx.fillRect(px + 4, py + 4, 8, 8);
    ctx.fillStyle = Math.floor(now / 180) % 2 === 0 ? '#6ee6d4' : '#b8fff3';
    ctx.fillRect(px + 5, py + 5, 6, 6);
    ctx.fillStyle = '#fff5b8';
    ctx.fillRect(px + 7, py + 7, 2, 2);
  }

  burst(camera: Camera, burst: Burst, p: number): void {
    if (!inView(camera, burst.x - 64, burst.y - 64, burst.x + 64, burst.y + 64)) return;
    const [x, y] = this.at(camera, burst.x, burst.y);
    for (let i = 0; i < 12; i++) {
      const a = hash(i, 1) * Math.PI * 2, r = (3 + hash(i, 2) * 10) * Math.sqrt(p);
      const size = p < 0.4 ? 2 : 1;
      this.ctx.fillStyle = ['#fff6d2', '#ffd56a', '#ff9a3d', '#e0523a'][Math.min(3, Math.floor(p * 3 + hash(i, 3)))];
      this.ctx.fillRect(Math.round(x + Math.cos(a) * r), Math.round(y + Math.sin(a) * r), size, size);
    }
  }

  /** Highlight the exact clicked grid square! */
  marker(camera: Camera, wx: number, wy: number, p: number): void {
    const gx = Math.floor(wx / TILE_WORLD) * TILE_WORLD;
    const gy = Math.floor(wy / TILE_WORLD) * TILE_WORLD;
    const [px, py] = this.at(camera, gx, gy);
    const ctx = this.ctx;
    ctx.globalAlpha = Math.max(0.25, 1 - p);
    ctx.fillStyle = '#fff3b0';
    ctx.fillRect(px, py, TILE_PX, 1);
    ctx.fillRect(px, py + TILE_PX - 1, TILE_PX, 1);
    ctx.fillRect(px, py, 1, TILE_PX);
    ctx.fillRect(px + TILE_PX - 1, py, 1, TILE_PX);
    ctx.globalAlpha = 1;
  }

  /** Blow the 16x16 terrain buffer up by `unit`, stamp large crisp actor icons, then names & HP bars. */
  present(width: number, height: number): void {
    const ctx = this.screen;
    const u = this.unit(width, height);
    ctx.imageSmoothingEnabled = false;
    ctx.drawImage(this.buffer, 0, 0, this.buffer.width * u, this.buffer.height * u);

    const tileCss = TILE_PX * u;
    const half = Math.round(tileCss / 2);
    const arm = Math.max(6, Math.round(tileCss * 0.22));
    const thick = Math.max(2, Math.round(u * 0.65));
    const baseW = Math.round(tileCss * 0.62);
    const baseH = Math.max(2, Math.round(u * 0.75));
    for (const a of this.actorStamps) {
      const sx = Math.round(a.x * u);
      const sy = Math.round(a.y * u);
      if (a.corners) {
        const x0 = sx - half + 1, y0 = sy - half + 1, x1 = sx + half - 1, y1 = sy + half - 1;
        ctx.fillStyle = a.corners;
        ctx.fillRect(x0, y0, arm, thick); ctx.fillRect(x0, y0, thick, arm);
        ctx.fillRect(x1 - arm + 1, y0, arm, thick); ctx.fillRect(x1 - thick + 1, y0, thick, arm);
        ctx.fillRect(x0, y1 - thick + 1, arm, thick); ctx.fillRect(x0, y1 - arm + 1, thick, arm);
        ctx.fillRect(x1 - arm + 1, y1 - thick + 1, arm, thick); ctx.fillRect(x1 - thick + 1, y1 - arm + 1, thick, arm);
      }
      if (a.base) {
        ctx.fillStyle = a.base;
        ctx.fillRect(sx - Math.round(baseW / 2), sy + half - baseH - 1, baseW, baseH);
      }
      if (a.mount) {
        const mw = Math.round(tileCss * 0.78);
        const mh = Math.max(3, Math.round(u * 1.1));
        ctx.fillStyle = 'rgba(110, 230, 212, 0.35)';
        ctx.fillRect(sx - Math.round(mw / 2), sy + half - mh - 2, mw, mh);
      }
      if (a.drop !== undefined) {
        const s = Math.max(1, Math.round(u / 2));
        const up = Math.floor(a.drop / 320) % 2 ? 2 * s : 0;
        ctx.fillStyle = 'rgba(24, 18, 28, 0.35)';
        ctx.fillRect(sx - 8 * s, sy + 7 * s, 16 * s, 3 * s);
        ctx.fillStyle = '#3a2430'; ctx.fillRect(sx - 8 * s, sy - 7 * s - up, 16 * s, 14 * s);
        ctx.fillStyle = '#b8783c'; ctx.fillRect(sx - 6 * s, sy - 5 * s - up, 12 * s, 10 * s);
        ctx.fillStyle = '#e2ab5e'; ctx.fillRect(sx - 6 * s, sy - 5 * s - up, 12 * s, 3 * s);
        ctx.fillStyle = '#ffe27a'; ctx.fillRect(sx - 2 * s, sy - 2 * s - up, 4 * s, 5 * s);
        continue;
      }
      if (a.resource) {
        const icon = resourceTileIcon(a.resource.kind, a.resource.name);
        const shW = Math.round(tileCss * 0.62);
        const shH = Math.max(3, Math.round(u));
        ctx.fillStyle = 'rgba(24, 18, 28, 0.35)';
        ctx.fillRect(sx - Math.round(shW / 2), sy + half - shH - 2, shW, shH);
        const size = Math.round(tileCss * 0.92);
        if (a.alpha < 1) ctx.globalAlpha = a.alpha;
        ctx.drawImage(icon, Math.round(sx - size / 2), Math.round(sy + half - size - 2), size, size);
        if (a.alpha < 1) ctx.globalAlpha = 1;
        continue;
      }
      const name = a.sprite;
      if (name && has(name) && ready(name)) {
        const icon = a.mount && has(a.mount) && ready(a.mount)
          ? mountedTileIcon(name, a.mount, a.flip)
          : actorTileIcon(name, a.flip);
        if (icon) {
          const shW = Math.round(tileCss * 0.58);
          const shH = Math.max(3, Math.round(u));
          ctx.fillStyle = 'rgba(24, 18, 28, 0.35)';
          ctx.fillRect(sx - Math.round(shW / 2), sy + half - shH - 2, shW, shH);
          const target = Math.round(tileCss * (a.mount ? 1.06 : 1.02));
          const fit = Math.min(target / icon.width, target / icon.height);
          const dw = Math.round(icon.width * fit);
          const dh = Math.round(icon.height * fit);
          if (a.alpha < 1) ctx.globalAlpha = a.alpha;
          ctx.drawImage(icon, Math.round(sx - dw / 2), Math.round(sy + half - dh - 2), dw, dh);
          if (a.alpha < 1) ctx.globalAlpha = 1;
          continue;
        }
      }
      // Crisp fallback pawn while sprite page loads.
      const s = Math.max(1, Math.round(u / 2));
      ctx.fillStyle = '#241820'; ctx.fillRect(sx - 7 * s, sy - 10 * s, 14 * s, 20 * s);
      ctx.fillStyle = '#f2d9a6'; ctx.fillRect(sx - 5 * s, sy - 8 * s, 10 * s, 7 * s);
      ctx.fillStyle = '#c85b4a'; ctx.fillRect(sx - 5 * s, sy, 10 * s, 8 * s);
    }

    ctx.textAlign = 'center';
    ctx.lineJoin = 'round';
    const fontPx = Math.max(12, Math.min(15, Math.round(tileCss * 0.22)));
    ctx.font = `600 ${fontPx}px "PingFang SC", "Microsoft YaHei", system-ui, sans-serif`;
    const hpW = Math.max(32, Math.round(tileCss * 0.75));
    for (const l of this.labels) {
      const x = l.x * u, y = l.y * u;
      if (l.hpMax > 0) {
        ctx.fillStyle = '#2a1826';
        ctx.fillRect(x - hpW / 2 - 1, y - 5, hpW + 2, 6);
        ctx.fillStyle = '#7a2f3a';
        ctx.fillRect(x - hpW / 2, y - 4, hpW, 4);
        ctx.fillStyle = '#f0584a';
        ctx.fillRect(x - hpW / 2, y - 4, Math.round((hpW * Math.max(0, l.hp)) / l.hpMax), 4);
      }
      if (!l.name) continue;
      const ty = l.hpMax > 0 ? y - 7 : y - 3;
      ctx.lineWidth = 3.5;
      ctx.strokeStyle = '#20141e';
      ctx.strokeText(l.name, x, ty);
      ctx.fillStyle = l.tone;
      ctx.fillText(l.name, x, ty);
    }
  }
}
