// Fast zero-download pixel minimap & interactive full-map renderer built
// directly from the live `SceneMapResourceView` + `SceneMapGridView`.
// Color-codes water/moats, bridges, city walls, buildings, trees, roads, grass,
// portals, NPCs, monsters, and the player's live position.

import { FLOORS, ObjectKind, objectMeta, objectShape, tileColor, type ObjectMeta } from '../art';
import type { PlayView, SceneMapGridView, SceneMapResourceView, SceneView } from '../generated/facade/xlqy_web_facade.js';
import { packagePath, tilePath } from '../world/paths';
import { filled } from './pieces';

export interface MinimapBase {
  map: string;
  canvas: HTMLCanvasElement;
  w: number;
  h: number;
  worldW: number;
  worldH: number;
  portals: { x: number; y: number }[];
}

const cache = new Map<string, MinimapBase>();

function catOf(path: string, meta: ObjectMeta): 'water' | 'bridge' | 'citywall' | 'house' | 'tree' | 'road' | 'grass' | null {
  if (meta.kind === ObjectKind.Floor) {
    const f = FLOORS[meta.look] ?? 'natural';
    if (f === 'water' || /护城河|城里河|水池/.test(path)) return 'water';
    if (f === 'plank') return 'bridge';
    if (f === 'road' || f === 'plaza' || f === 'medallion' || f === 'steps' || f === 'carpet' || f === 'slab' || f === 'green') return 'road';
    if (f === 'grass') return 'grass';
    return null;
  }
  if (/护城河加桥|\/桥\/|桥\d*_|石桥|木桥|吊桥/.test(path)) return 'bridge';
  if (/城墙|城门|南天门|围墙|墙/.test(path)) return 'citywall';
  if (/树|柳|松|柏|竹|林|灌木|荷花/.test(path)) return 'tree';
  if (/屋|房|店|楼|寺|庙|阁|铺|客栈|堂|建筑|民居|水寨|宅|殿|宫|院|塔/.test(path)) return 'house';
  return null;
}

/** Rasterize (and cache) the static terrain + obstacle + landmark overview for one map. */
export function minimapBase(map: SceneMapResourceView, grid: SceneMapGridView | null, maxW = 360): MinimapBase {
  const key = `${map.map}|${grid ? grid.cols : 0}|${maxW}`;
  const hit = cache.get(key);
  if (hit) return hit;

  const worldW = Math.max(1, map.world_w);
  const worldH = Math.max(1, map.world_h);
  const w = Math.min(maxW, Math.max(140, Math.round(maxW)));
  const h = Math.max(100, Math.min(Math.round(maxW * 0.9), Math.round(w * (worldH / worldW))));

  const canvas = document.createElement('canvas');
  canvas.width = w;
  canvas.height = h;
  const ctx = canvas.getContext('2d')!;
  const img = ctx.createImageData(w, h);
  const data = img.data;

  const measured = map.tile_names.map((name) => tileColor(tilePath(map.tile_base, name))?.color ?? ([76, 98, 62] as const));
  const dry = /洞[^庭]|洞$|底|秘道|墓|塔|室内|殿/.test(map.tile_base.replace(/\/$/, ''))
    || (/洞庭湖/.test(map.tile_base) && map.map !== '洞庭湖');

  // 1) Base terrain & obstacle layer per pixel.
  const cw = grid && grid.cell_width > 0 ? grid.cell_width : 64;
  const ch = grid && grid.cell_height > 0 ? grid.cell_height : 32;
  const bits = grid?.blocked_bits ?? null;
  const gCols = grid?.cols ?? 0;
  const gRows = grid?.rows ?? 0;

  const blockedAt = (wx: number, wy: number): boolean => {
    if (!bits || gCols <= 0 || gRows <= 0) return false;
    const c = Math.floor(wx / cw), r = Math.floor(wy / ch);
    if (c < 0 || r < 0 || c >= gCols || r >= gRows) return true;
    const idx = r * gCols + c;
    return ((bits[idx >> 3] >> (idx & 7)) & 1) === 1;
  };

  // Remember which pixels are blocked / water so overlays stay exact.
  const blockedPx = new Uint8Array(w * h);
  const waterPx = new Uint8Array(w * h);

  for (let py = 0; py < h; py++) {
    const wy = ((py + 0.5) / h) * worldH;
    const tr = Math.max(0, Math.min(map.tile_rows - 1, Math.floor((wy / worldH) * map.tile_rows)));
    for (let px = 0; px < w; px++) {
      const wx = ((px + 0.5) / w) * worldW;
      const tc = Math.max(0, Math.min(map.tile_cols - 1, Math.floor((wx / worldW) * map.tile_cols)));
      const c = measured[map.tile_indices[tr * map.tile_cols + tc] - 1] ?? ([76, 98, 62] as const);
      const b = blockedAt(wx, wy);
      const pIdx = py * w + px;
      blockedPx[pIdx] = b ? 1 : 0;
      const light = Math.max(c[0], c[1], c[2]);
      const spread = light - Math.min(c[0], c[1], c[2]);
      const isWater = !dry && c[2] > c[0] + 12 && c[2] >= c[1] - 4 && spread > 24;
      const isSnow = Math.min(c[0], c[1], c[2]) > 155;
      const isGrass = !dry && c[1] > c[0] + 8 && c[1] > c[2] + 12 && light > 60;
      if (isWater) waterPx[pIdx] = 1;

      const i = pIdx * 4;
      if (b) {
        if (isWater) { data[i] = 46; data[i + 1] = 122; data[i + 2] = 160; }
        else if (isSnow) { data[i] = 132; data[i + 1] = 152; data[i + 2] = 172; }
        else { data[i] = 74; data[i + 1] = 79; data[i + 2] = 90; }
      } else {
        if (isWater) { data[i] = 212; data[i + 1] = 168; data[i + 2] = 102; } // walkable over water = bridge!
        else if (isSnow) { data[i] = 218; data[i + 1] = 228; data[i + 2] = 238; }
        else if (isGrass) { data[i] = 122; data[i + 1] = 168; data[i + 2] = 88; }
        else if (dry) { data[i] = 116; data[i + 1] = 112; data[i + 2] = 126; }
        else { data[i] = 168; data[i + 1] = 148; data[i + 2] = 114; }
      }
      data[i + 3] = 255;
    }
  }

  // 2) Paint ground plates (moat/rivers, roads, plazas) & semantic obstacles (walls, houses, trees, bridges).
  const portals: { x: number; y: number }[] = [];
  const all = [...map.ground_objects, ...map.scene_objects];
  const paintObj = (o: { sprite: string; x1: number; y1: number; x2: number; y2: number }, pass: 'floor' | 'solid' | 'bridge') => {
    const path = packagePath(o.sprite);
    const meta = objectMeta(path);
    if (!meta || meta.kind === ObjectKind.Nothing) return;
    if (pass === 'floor' && meta.kind === ObjectKind.Portal) {
      portals.push({ x: (o.x1 + o.x2) / 2, y: (o.y1 + o.y2) / 2 });
      return;
    }
    const cat = catOf(path, meta);
    if (!cat) return;
    if (pass === 'floor' && cat !== 'water' && cat !== 'road' && cat !== 'grass') return;
    if (pass === 'solid' && cat !== 'citywall' && cat !== 'house' && cat !== 'tree') return;
    if (pass === 'bridge' && cat !== 'bridge') return;

    const sx = (o.x2 - o.x1) / meta.w, sy = (o.y2 - o.y1) / meta.h;
    const x0 = o.x1 + meta.x0 * sx, x1 = o.x1 + (meta.x1 + 1) * sx;
    const y0 = o.y1 + meta.y0 * sy, y1 = o.y1 + (meta.y1 + 1) * sy;
    const px0 = Math.max(0, Math.floor((x0 / worldW) * w));
    const px1 = Math.min(w - 1, Math.ceil((x1 / worldW) * w));
    const py0 = Math.max(0, Math.floor((y0 / worldH) * h));
    const py1 = Math.min(h - 1, Math.ceil((y1 / worldH) * h));
    const shape = objectShape(path);

    for (let py = py0; py <= py1; py++) {
      const wy = ((py + 0.5) / h) * worldH;
      const v = (wy - y0) / Math.max(1, y1 - y0);
      if (v < 0 || v > 1) continue;
      for (let px = px0; px <= px1; px++) {
        const wx = ((px + 0.5) / w) * worldW;
        const u = (wx - x0) / Math.max(1, x1 - x0);
        if (u < 0 || u > 1) continue;
        if (shape && !filled(shape, u, v)) continue;
        const pIdx = py * w + px;
        const b = blockedPx[pIdx] === 1;
        const i = pIdx * 4;
        if (pass === 'floor') {
          if (cat === 'water') {
            waterPx[pIdx] = 1;
            if (b) { data[i] = 46; data[i + 1] = 128; data[i + 2] = 168; }
            else { data[i] = 212; data[i + 1] = 168; data[i + 2] = 102; }
          } else if (!b && cat === 'road') {
            data[i] = 222; data[i + 1] = 208; data[i + 2] = 176;
          } else if (!b && cat === 'grass') {
            data[i] = 122; data[i + 1] = 168; data[i + 2] = 88;
          }
        } else if (pass === 'solid') {
          if (!b) continue;
          if (cat === 'citywall') { data[i] = 84; data[i + 1] = 88; data[i + 2] = 98; }
          else if (cat === 'house' && !waterPx[pIdx]) { data[i] = 148; data[i + 1] = 100; data[i + 2] = 74; }
          else if (cat === 'tree' && !waterPx[pIdx]) { data[i] = 56; data[i + 1] = 106; data[i + 2] = 54; }
        } else if (pass === 'bridge') {
          if (!b) { data[i] = 216; data[i + 1] = 166; data[i + 2] = 96; }
        }
      }
    }
  };

  for (const o of all) paintObj(o, 'floor');
  for (const o of all) paintObj(o, 'solid');
  for (const o of all) paintObj(o, 'bridge');

  ctx.putImageData(img, 0, 0);
  const built: MinimapBase = { map: map.map, canvas, w, h, worldW, worldH, portals };
  cache.set(key, built);
  if (cache.size > 12) cache.delete(cache.keys().next().value!);
  return built;
}

/** Paint the cached minimap + live player/NPC/portal/target markers onto `target`. */
export function drawMinimap(
  target: HTMLCanvasElement,
  base: MinimapBase,
  scene: SceneView,
  play: PlayView | undefined,
  opts: { detailed?: boolean; goal?: { x: number; y: number } | null } = {},
): void {
  if (target.width !== base.w || target.height !== base.h) {
    target.width = base.w;
    target.height = base.h;
  }
  const ctx = target.getContext('2d')!;
  ctx.imageSmoothingEnabled = false;
  ctx.drawImage(base.canvas, 0, 0);

  const sx = (wx: number) => (wx / base.worldW) * base.w;
  const sy = (wy: number) => (wy / base.worldH) * base.h;

  // Portals (cyan diamonds + optional names on big map).
  for (const p of base.portals) {
    const x = Math.round(sx(p.x)), y = Math.round(sy(p.y));
    ctx.fillStyle = '#11303d';
    ctx.fillRect(x - 3, y - 3, 7, 7);
    ctx.fillStyle = '#62edd6';
    ctx.fillRect(x - 2, y - 2, 5, 5);
  }
  if (opts.detailed && play) {
    ctx.font = '600 10px "PingFang SC", "Microsoft YaHei", system-ui, sans-serif';
    ctx.textAlign = 'center';
    for (const portal of play.navigation.portals) {
      const m = portal.where_text.match(/(\d+)\s*,\s*(\d+)/);
      if (!m) continue;
      const x = Math.round(sx(Number(m[1]) * 64 + 32));
      const y = Math.round(sy(Number(m[2]) * 32 + 16));
      ctx.fillStyle = '#11303d';
      ctx.fillRect(x - 3, y - 3, 7, 7);
      ctx.fillStyle = '#62edd6';
      ctx.fillRect(x - 2, y - 2, 5, 5);
      const short = portal.name.replace(/^前往/, '').slice(0, 5);
      const lx = Math.max(22, Math.min(base.w - 22, x));
      const ly = Math.max(12, y - 6);
      ctx.lineWidth = 3;
      ctx.strokeStyle = 'rgba(12, 18, 26, 0.9)';
      ctx.strokeText(short, lx, ly);
      ctx.fillStyle = '#8ef5e4';
      ctx.fillText(short, lx, ly);
    }
  }

  // Live visible entities (NPCs gold, enemies red, players blue).
  for (const e of scene.entities) {
    if (e.kind === 'drop' || e.kind === 'item') continue;
    const x = Math.round(sx(e.x)), y = Math.round(sy(e.y));
    ctx.fillStyle = e.kind === 'player' ? '#7fd4ff' : (e.kind === 'npc' || e.kind === 'task') ? '#ffd966' : e.is_boss ? '#ff8b3d' : '#f26557';
    ctx.fillRect(x - 1, y - 1, 3, 3);
  }

  // Clicked goal crosshair.
  if (opts.goal) {
    const gx = Math.round(sx(opts.goal.x)), gy = Math.round(sy(opts.goal.y));
    ctx.strokeStyle = '#fff08a';
    ctx.lineWidth = 1.5;
    ctx.beginPath();
    ctx.arc(gx, gy, 5, 0, Math.PI * 2);
    ctx.stroke();
  }

  // Hero pulsing red-white marker + approximate viewport rectangle.
  const hx = Math.round(sx(scene.player.x)), hy = Math.round(sy(scene.player.y));
  const vw = Math.max(6, Math.round((1280 / base.worldW) * base.w));
  const vh = Math.max(4, Math.round((720 / base.worldH) * base.h));
  ctx.strokeStyle = 'rgba(255, 245, 180, 0.65)';
  ctx.lineWidth = 1;
  ctx.strokeRect(hx - vw / 2, hy - vh / 2, vw, vh);

  ctx.fillStyle = '#ffffff';
  ctx.fillRect(hx - 3, hy - 3, 7, 7);
  ctx.fillStyle = '#ff3b30';
  ctx.fillRect(hx - 2, hy - 2, 5, 5);
}
