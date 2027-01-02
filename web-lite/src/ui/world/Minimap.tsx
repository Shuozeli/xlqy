import { useEffect, useRef, useState } from 'preact/hooks';
import type { PlayView, SceneView } from '../../generated/facade/xlqy_web_facade.js';
import type { GameDriver } from '../../app/driver';
import { drawMinimap, minimapBase } from '../../pixel/minimap';
import { localNotice } from './notice';

/** Always-on corner minimap for desktop HUD (click to open full interactive map). */
export function CornerMinimap({
  driver,
  scene,
  play,
  hidden,
  onExpand,
}: {
  driver: GameDriver;
  scene: SceneView;
  play: PlayView | undefined;
  hidden: boolean;
  onExpand: () => void;
}) {
  const [collapsed, setCollapsed] = useState(false);
  const canvasRef = useRef<HTMLCanvasElement>(null);
  const map = driver.readMapScene();
  const grid = driver.readMapGrid();

  useEffect(() => {
    if (hidden || collapsed || !map || !canvasRef.current) return;
    const base = minimapBase(map, grid, 180);
    drawMinimap(canvasRef.current, base, scene, play, { detailed: false });
  }, [hidden, collapsed, map, grid, Math.round(scene.player.x / 16), Math.round(scene.player.y / 16), scene.entities.length]);

  if (hidden || !map) return null;
  if (collapsed) {
    return (
      <button class="minimap-toggle chip" data-hud="minimap-open" onClick={() => setCollapsed(false)}>
        小地图
      </button>
    );
  }
  const p = scene.player;
  return (
    <div class="minimap-card" data-hud="minimap">
      <div class="minimap-head">
        <span>{map.map} ({Math.round(p.x / 64)},{Math.round(p.y / 32)})</span>
        <button class="minimap-btn" title="放大地图 (M)" onClick={onExpand}>⤢</button>
        <button class="minimap-btn" title="收起小地图" onClick={() => setCollapsed(true)}>−</button>
      </div>
      <canvas ref={canvasRef} class="minimap-canvas" onClick={onExpand} />
    </div>
  );
}

/** Interactive full-map overview inside `MapSheet`: click anywhere to walk there! */
export function MapOverview({
  driver,
  scene,
  play,
}: {
  driver: GameDriver;
  scene: SceneView;
  play: PlayView;
}) {
  const canvasRef = useRef<HTMLCanvasElement>(null);
  const [goal, setGoal] = useState<{ x: number; y: number } | null>(null);
  const map = driver.readMapScene();
  const grid = driver.readMapGrid();

  useEffect(() => {
    if (!map || !canvasRef.current) return;
    const base = minimapBase(map, grid, 380);
    drawMinimap(canvasRef.current, base, scene, play, { detailed: true, goal });
  }, [map, grid, Math.round(scene.player.x / 16), Math.round(scene.player.y / 16), scene.entities.length, goal]);

  if (!map) return <p class="meta">地图加载中…</p>;

  const onClick = (event: MouseEvent) => {
    const el = canvasRef.current;
    if (!el) return;
    const rect = el.getBoundingClientRect();
    const u = Math.max(0, Math.min(1, (event.clientX - rect.left) / rect.width));
    const v = Math.max(0, Math.min(1, (event.clientY - rect.top) / rect.height));
    const wx = Math.round(u * map.world_w);
    const wy = Math.round(v * map.world_h);
    setGoal({ x: wx, y: wy });
    driver.act((f) => f.walk_to_pos(wx, wy));
    localNotice(`前往 ${map.map} (${Math.round(wx / 64)},${Math.round(wy / 32)})`);
  };

  return (
    <div data-map-overview>
      <p class="meta" style={{ margin: '0 0 6px' }}>
        点图上任意位置即可前往 · 当前 ({Math.round(scene.player.x / 64)},{Math.round(scene.player.y / 32)})
      </p>
      <canvas ref={canvasRef} class="bigmap-canvas" data-action="map-walk" onClick={onClick} />
      <div class="map-legend">
        <span><i style={{ background: '#ff3b30' }} />你</span>
        <span><i style={{ background: '#62edd6' }} />传送点</span>
        <span><i style={{ background: '#ffd966' }} />NPC</span>
        <span><i style={{ background: '#2e80a8' }} />河/护城河</span>
        <span><i style={{ background: '#d8a660' }} />桥</span>
        <span><i style={{ background: '#545862' }} />城墙</span>
        <span><i style={{ background: '#94644a' }} />建筑</span>
        <span><i style={{ background: '#ded0b0' }} />道路</span>
      </div>
    </div>
  );
}
