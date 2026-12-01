// Gateways: 牌坊 (pillars, beams, a blank plaque and small roofs on top) and
// city gates (城门 大门): a brick wall with an arched passage and a gate tower.

import { layout, storey } from './body';
import { beam, groundShadow, plaque, post } from './parts';
import { hipRoof } from './roofs';
import { box, clampN, cs, dshade, grad, INK, lerp, ROOF, STONE, TIMBER, tone, WALL, type Paint } from './style';
import { baseShadow, bricks, merlons } from './wall';

export function paintArchway(p: Paint): void {
  const { rng } = p;
  const L = layout(p, 0);
  const s = p.sil;
  const W = s.x1 - s.x0;
  const H = L.height;
  const stone = rng.next() < 0.55;
  const pillar = tone(p, stone ? STONE : TIMBER.red, 0.12);
  // Stone gateways carry carved stone roofs; timber ones glazed tiles.
  const roofColor = tone(p, stone ? [0.6, 0.59, 0.56, 1] : rng.next() < 0.5 ? ROOF.slate : ROOF.green, 0.15);
  const bays = W > H * 0.9 ? 3 : 1;
  const x0 = s.x0 + W * 0.08;
  const x1 = s.x1 - W * 0.08;
  const pw = clampN(W * (bays === 3 ? 0.05 : 0.08), 2, 26);
  const beamY = L.top + H * 0.34;
  const bh = clampN(H * 0.06, 1.5, 22);
  groundShadow(p, x0, x1, L.ground, Math.max(2, H * 0.03));
  const xs = bays === 3 ? [0, 0.3, 0.7, 1] : [0, 1];
  for (const t of xs) {
    const x = lerp(x0 + pw / 2, x1 - pw / 2, t);
    post(p, x, beamY, L.ground, pw, pillar);
    // Clamping stones (夹杆石) at the foot.
    box(p, x - pw * 1.1, L.ground - H * 0.14, x + pw * 1.1, L.ground, dshade(p.ctx, STONE, x - pw, L.ground - H * 0.14, x + pw, L.ground, 1.1, 0.55));
  }
  // Upper and lower beams with the plaque between them.
  beam(p, x0 - pw * 0.4, x1 + pw * 0.4, beamY, bh, pillar, stone ? undefined : [0.18, 0.42, 0.44, 1]);
  const lowY = beamY + H * 0.16;
  beam(p, lerp(x0, x1, bays === 3 ? 0.27 : 0), lerp(x0, x1, bays === 3 ? 0.73 : 1), lowY, bh * 0.8, pillar);
  const cx = (x0 + x1) / 2;
  const plW = (x1 - x0) * (bays === 3 ? 0.22 : 0.46);
  plaque(p, cx - plW / 2, beamY + bh, cx + plW / 2, lowY);
  // Small roofs: the centre one higher and wider.
  const lift = clampN(H * 0.03, 1, 12);
  if (bays === 3) {
    for (const [a, b] of [[0, 0.32], [0.68, 1]] as const) {
      hipRoof(p, { x0: lerp(x0, x1, a) - pw, x1: lerp(x0, x1, b) + pw * 0.5, eaveY: beamY + bh * 0.1, ridgeY: beamY - H * 0.1, inset: W * 0.03, depth: 0, lift, color: roofColor });
    }
  }
  hipRoof(p, { x0: lerp(x0, x1, bays === 3 ? 0.24 : 0) - pw, x1: lerp(x0, x1, bays === 3 ? 0.76 : 1) + pw, eaveY: beamY - H * 0.03, ridgeY: L.top + H * 0.07, inset: W * 0.05, depth: 0, lift: lift * 1.2, color: roofColor });
}

export function paintCityGate(p: Paint): void {
  const { ctx, rng } = p;
  const L = layout(p, 0.08);
  const s = p.sil;
  const W = s.x1 - s.x0;
  const H = L.height;
  const stone = tone(p, WALL.brick, 0.25);
  const wallTop = L.top + H * 0.42;
  const m = clampN(H * 0.05, 2, 16);
  const wx0 = s.x0;
  const wx1 = s.x1 - L.depth;
  const flatTop = () => wallTop;
  const ground = () => L.ground;
  // Right return of the wall.
  ctx.beginPath();
  ctx.moveTo(wx1, wallTop);
  ctx.lineTo(s.x1, wallTop - L.depth * 0.45);
  ctx.lineTo(s.x1, L.ground - L.depth * 0.45);
  ctx.lineTo(wx1, L.ground);
  ctx.closePath();
  ctx.fillStyle = cs(stone, 0.6);
  ctx.fill();
  ctx.strokeStyle = INK;
  ctx.lineWidth = p.lw;
  ctx.stroke();
  box(p, wx0, wallTop + m * 0.6, wx1, L.ground, grad(ctx, wx0, wallTop, wx1, L.ground, [[0, cs(stone, 1.15)], [0.6, cs(stone, 0.95)], [1, cs(stone, 0.7)]]));
  bricks(p, wx0, wx1, () => wallTop + m, ground, stone, clampN(H / 22, 4, 8));
  merlons(p, wx0, wx1, flatTop, m, stone, [0.72, 0.68, 0.6, 1]);
  // Arched passage with half-open doors.
  const cx = (wx0 + wx1) / 2;
  const aw = Math.min(W * 0.26, (L.ground - wallTop) * 0.7);
  const ay = wallTop + (L.ground - wallTop) * 0.3;
  ctx.beginPath();
  ctx.moveTo(cx - aw / 2, L.ground);
  ctx.lineTo(cx - aw / 2, ay + aw / 2);
  ctx.arc(cx, ay + aw / 2, aw / 2, Math.PI, 0);
  ctx.lineTo(cx + aw / 2, L.ground);
  ctx.closePath();
  ctx.fillStyle = grad(ctx, cx, ay, cx, L.ground, [[0, 'rgba(14,10,10,1)'], [1, 'rgba(54,40,30,1)']]);
  ctx.fill();
  ctx.strokeStyle = cs(STONE, 1.3);
  ctx.lineWidth = Math.max(1.2, aw * 0.06);
  ctx.stroke();
  const leaf = aw * 0.2;
  for (const [x, d] of [[cx - aw / 2, 1], [cx + aw / 2, -1]] as const) {
    box(p, Math.min(x, x + d * leaf), ay + aw * 0.5, Math.max(x, x + d * leaf), L.ground, cs(TIMBER.red, d > 0 ? 0.9 : 0.6));
  }
  baseShadow(p, wx0, s.x1, ground, clampN(H * 0.06, 2, 14));
  // Gate tower on the wall.
  const tx0 = lerp(wx0, wx1, 0.2);
  const tx1 = lerp(wx0, wx1, 0.8);
  const tEave = L.top + H * 0.2;
  storey(p, { x0: tx0, x1: tx1, y0: tEave - H * 0.01, y1: wallTop + m * 0.2, depth: L.depth * 0.7, wall: tone(p, WALL.plaster, 0.1), timber: TIMBER.red, bays: W > H ? 5 : 3, doorBay: -1, doorColor: TIMBER.red, studs: false, pattern: Math.floor(rng.next() * 4), glow: 0, steps: 0 });
  hipRoof(p, { x0: tx0 - W * 0.07, x1: tx1 + W * 0.04, eaveY: tEave, ridgeY: L.top + H * 0.04, inset: W * 0.08, depth: L.depth * 0.8, lift: clampN(H * 0.035, 1, 16), color: tone(p, ROOF.slate, 0.15) });
}
