// 小地图, as the desktop draws it (client/src/screen_ui/hud/location/
// projection.rs, minimap/mod.rs): the map's own minimap image (world size / 16,
// shipped beside the typed map frame as static/maps/<stem>.jpg), a 160x120
// window of it 1:1 around the hero, clamped at the image edges, with the
// hero (white), NPCs by interaction (talk green, passive blue, active red)
// and other players (yellow). A tap opens the 寻路 map.

import { useEffect, useRef, useState } from 'preact/hooks';
import type { SceneView } from '../../generated/facade/xlqy_web_facade.js';

export const MINIMAP_W = 160;
export const MINIMAP_H = 120;
const DOT: Record<number, string> = { 1: '#3ddc84', 2: '#4aa3ff', 3: '#ff4d4d' };
const PLAYER = '#ffd75e';

/** The minimap image next to a typed map frame (`static/maps/<stem>.fbs`). */
export function minimapImagePath(mapFrameAsset: string): string {
  return mapFrameAsset.endsWith('.fbs') ? `/${mapFrameAsset.replace(/^\/+/, '').replace(/\.fbs$/, '.jpg')}` : '';
}

/**
 * The image window (image px) around the hero: `size` wide, centred on the
 * hero and clamped inside the image; an image narrower than the window is
 * centred in it (negative origin).
 */
export function minimapWindow(hero: number, scale: number, image: number, size: number): number {
  if (image <= size) return (image - size) / 2;
  return Math.min(Math.max(hero * scale - size / 2, 0), image - size);
}

export function Minimap({ scene, onOpen }: { scene: SceneView; onOpen: () => void }) {
  const canvas = useRef<HTMLCanvasElement>(null);
  const src = minimapImagePath(scene.player.map_fbs_asset);
  const [image, setImage] = useState<HTMLImageElement | null>(null);

  useEffect(() => {
    setImage(null);
    if (!src) return;
    const img = new Image();
    let live = true;
    img.onload = () => live && setImage(img);
    img.src = src;
    return () => {
      live = false;
    };
  }, [src]);

  useEffect(() => {
    // Redrawn on every scene revision (a 160x120 canvas is cheap) and once
    // the image has loaded.
    const c = canvas.current;
    if (!c) return;
    const dpr = Math.min(window.devicePixelRatio || 1, 3);
    if (c.width !== MINIMAP_W * dpr) {
      c.width = MINIMAP_W * dpr;
      c.height = MINIMAP_H * dpr;
    }
    const g = c.getContext('2d');
    if (!g) return;
    g.setTransform(dpr, 0, 0, dpr, 0, 0);
    g.fillStyle = '#0b0f14';
    g.fillRect(0, 0, MINIMAP_W, MINIMAP_H);
    const p = scene.player;
    if (!image) return;
    // Every minimap image is the world at 1/16 (all 92 maps); the map size,
    // once the scene has it, gives the exact scale.
    const worldW = p.map_cols * p.cell_width;
    const scale = worldW > 0 ? image.naturalWidth / worldW : 1 / 16;
    const sx = minimapWindow(p.x, scale, image.naturalWidth, MINIMAP_W);
    const sy = minimapWindow(p.y, scale, image.naturalHeight, MINIMAP_H);
    g.drawImage(image, -sx, -sy);
    const dot = (x: number, y: number, color: string, r: number) => {
      const px = x * scale - sx;
      const py = y * scale - sy;
      if (px < -r || py < -r || px > MINIMAP_W + r || py > MINIMAP_H + r) return;
      g.beginPath();
      g.arc(px, py, r, 0, Math.PI * 2);
      g.fillStyle = color;
      g.fill();
    };
    for (const e of scene.entities) {
      if (e.hp_max > 0 && e.hp <= 0) continue;
      if (e.kind === 'player') dot(e.x, e.y, PLAYER, 2);
      else if (DOT[e.interaction]) dot(e.x, e.y, DOT[e.interaction], 2);
    }
    dot(p.x, p.y, '#ffffff', 3);
  });

  return (
    <button type="button" class="t-minimap" data-hud="minimap" aria-label="小地图" onClick={onOpen}>
      <canvas ref={canvas} style={{ width: `${MINIMAP_W}px`, height: `${MINIMAP_H}px` }} />
    </button>
  );
}
