// Any spot of any map with some of its people and monsters, without a server:
// gallery.html?data=3.json&spot=0  (the data files are made outside the repo).
import { ArtTables, setTables } from '../../src/art';
import { GRID_WORLD_PER_PX } from '../../src/pixel/tower';
import { PixelPainter } from '../../src/pixel/painter';
import { loadAtlas } from '../../src/pixel/sprites';
import { pixelCamera } from '../../src/world/camera';
import { buildQueue } from '../../src/world/queue';

const q = new URLSearchParams(location.search);
const table = (name: string) => fetch(`art/${name}.bin`).then((r) => r.arrayBuffer());
const [map, tiles, objects] = await Promise.all([fetch(`data/${q.get('data')}`).then((r) => r.json()), table('tiles'), table('objects'), loadAtlas()]);
setTables(new ArtTables({ tiles, objects }));
const canvas = document.querySelector('canvas')!;
const W = 960, H = 600;
canvas.width = W;
canvas.height = H;
const painter = new PixelPainter(canvas.getContext('2d', { alpha: false })!);
const [x, y] = map.spots[Number(q.get('spot') ?? 0)] ?? [map.world_w / 2, map.world_h / 2];
const from = Number(q.get('from') ?? 0);
const people = map.entities.slice(from, from + 14).map(([name, kind, sprite_asset]: string[], i: number) => ({
  id: `e${i}`, name, kind, sprite_asset, hp: 80, hp_max: kind === 'enemy' ? 100 : 0, direction: 2,
  x: x - 330 + (i % 5) * 165, y: y - 130 + Math.floor(i / 5) * 170,
}));
function draw(now: number): void {
  painter.beginFrame(W, H);
  const camera = pixelCamera(W, H, painter.unit(W, H), GRID_WORLD_PER_PX, x, y, map.world_w, map.world_h);
  painter.ground(camera, map, null, now);
  for (const item of buildQueue([], people.map((p: any) => ({ kind: 'actor' as const, id: p.id, sortY: p.y })))) {
    if (item.kind !== 'actor') continue;
    const e = people.find((p: any) => p.id === item.id);
    painter.entity(camera, { x: e.x, y: e.y, moving: false, heading: -1 } as any, e, null, now);
  }
  painter.present(W, H);
}
const started = performance.now();
let frames = 0;
(function loop(now: number) {
  draw(now);
  if (++frames > 20 && now - started > 700) document.title = `done ${((now - started) / frames).toFixed(1)}`;
  requestAnimationFrame(loop);
})(started);
