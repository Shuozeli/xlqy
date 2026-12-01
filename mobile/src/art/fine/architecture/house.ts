// Dwellings (民居 房 屋 茅屋 破房子): one storey on a stone plinth under a
// tiled (or thatched) hip roof with upturned eaves.

import { bayCount, layout, storey } from './body';
import { groundShadow, lantern, plinth } from './parts';
import { hipRoof } from './roofs';
import { clampN, cs, ROOF, STONE, TIMBER, tone, WALL, type Paint, type Rgba } from './style';

export function paintHouse(p: Paint, name: string): void {
  const { rng } = p;
  const thatch = /茅|棚|马厩/.test(name);
  const broken = /破/.test(name);
  const L = layout(p, 0.16);
  const roofK = thatch ? 0.5 : 0.46;
  const eaveY = L.top + L.height * roofK;
  const plinthH = L.height * (thatch ? 0.05 : 0.09);
  const wallTop = eaveY - L.height * 0.04;
  const wallBot = L.ground - plinthH;
  const roofPick = rng.next();
  let roofColor: Rgba = thatch ? ROOF.thatch : roofPick < 0.55 ? ROOF.slate : ROOF.grey;
  if (broken) roofColor = [roofColor[0] * 0.8, roofColor[1] * 0.78, roofColor[2] * 0.75, 1];
  roofColor = tone(p, roofColor, 0.22);
  const woodWall = thatch || rng.next() < 0.3;
  const wallColor = tone(p, woodWall ? (thatch ? [0.62, 0.5, 0.36, 1] : WALL.wood) : WALL.plaster, 0.1);
  const timber = tone(p, rng.next() < 0.5 ? TIMBER.red : TIMBER.brown, 0.08);
  const bays = bayCount(p, L.fx1 - L.fx0, wallBot - wallTop);
  groundShadow(p, L.fx0, L.fx1 + L.depth, L.ground - plinthH * 0.2, Math.max(2, L.height * 0.05));
  if (plinthH > 1) plinth(p, L.fx0 - L.depth * 0.15, L.fx1 + L.depth * 0.15, wallBot, L.ground, L.depth * 0.85, tone(p, STONE, 0.1));
  storey(p, {
    x0: L.fx0,
    x1: L.fx1,
    y0: wallTop,
    y1: wallBot,
    depth: L.depth * 0.8,
    wall: wallColor,
    timber,
    bays,
    doorBay: bays === 2 ? (rng.next() < 0.5 ? 0 : 1) : Math.floor(bays / 2),
    doorColor: woodWall ? TIMBER.dark : timber,
    studs: false,
    pattern: Math.floor(rng.next() * 4),
    glow: rng.next() < 0.25 ? 1 : 0,
    steps: plinthH > 3 ? plinthH * 0.9 : 0,
  });
  hipRoof(p, {
    x0: L.rx0,
    x1: L.rx1,
    eaveY,
    ridgeY: L.top + L.height * 0.07,
    inset: (L.rx1 - L.rx0) * (thatch ? 0.12 : 0.08),
    depth: L.depth,
    lift: thatch ? L.height * 0.015 : clampN(L.height * 0.05, 1, 16),
    color: roofColor,
    thatch,
    ornament: !broken,
  });
  if (broken) holes(p, L.rx0, L.rx1, L.top + L.height * 0.15, eaveY, roofColor);
  if (!thatch && !broken && p.fine && rng.next() < 0.5) {
    const r = clampN(L.height * 0.06, 2, 14);
    lantern(p, L.fx0 + (L.fx1 - L.fx0) * 0.12, wallTop + r * 2.2, r);
    lantern(p, L.fx1 - (L.fx1 - L.fx0) * 0.12, wallTop + r * 2.2, r);
  }
}

/** A few broken patches on a ruined roof. */
function holes(p: Paint, x0: number, x1: number, y0: number, y1: number, color: Rgba): void {
  const { ctx, rng } = p;
  const n = 2 + Math.floor(rng.next() * 3);
  for (let i = 0; i < n; i++) {
    const x = x0 + (x1 - x0) * rng.range(0.2, 0.8);
    const y = y0 + (y1 - y0) * rng.range(0.15, 0.7);
    const r = (x1 - x0) * rng.range(0.03, 0.06);
    ctx.beginPath();
    ctx.moveTo(x - r, y);
    ctx.quadraticCurveTo(x - r * 0.3, y - r * 0.9, x + r, y - r * 0.2);
    ctx.quadraticCurveTo(x + r * 0.4, y + r * 0.8, x - r, y);
    ctx.fillStyle = cs(color, 0.25);
    ctx.fill();
  }
}
