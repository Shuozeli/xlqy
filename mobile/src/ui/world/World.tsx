// In-world screen: the WebGL2 world renderer over the mobile atlas, the 2D
// overlay (names, HP bars, target ring), the 过关特效 fireworks layer
// (Fireworks.tsx, between the world and the HUD), the landscape touch HUD (stick,
// 攻击, F1..F10), taps on the world, and the dialogue, shop and revive
// sheets, the menu row and its panels (Panels.tsx). Every action goes
// through facade API v2 (docs/mobile-redesign.md §6.3-§6.4); the page only
// forwards input.
import { useCallback, useEffect, useRef, useState } from 'preact/hooks';
import type { GameDriver } from '../../app/driver';
import { ArtTable } from '../../render/art_table';
import { FacadeFrameSource } from '../../render/facade_source';
import { WorldOverlay, pickActor, type OverlayState } from '../../render/overlay';
import { WorldRenderer } from '../../render/world_renderer';
import { installPerf, type Perf } from '../../app/perf';
import { mark } from '../../app/marks';
import { useSnapshot } from '../useSnapshot';
import { ChatStrip, ReviveSheet } from './HudParts';
import { DialogueSheet } from './Sheets';
import { ShopSheet, Toasts } from './Services';
import { ActionCluster, Buffs, MapPill, QuickItems, StatusCard, Stick, TargetCard, useCombat, useHeroNotices } from './TouchHud';
import { Minimap } from './Minimap';
import { TalkButton, chooseTalkTarget, talkTargets } from './Talk';
import { MenuBar, PanelHost, QuickModes, closeTopSheet, useBackHandler, type PanelKey } from './Panels';
import { Fireworks } from './Fireworks';
import '../hud.css';
import '../touch.css';

/** Where the mobile atlas (art table + pages) is served; build config. */
const ATLAS_URL = (import.meta.env.VITE_XLQY_ATLAS_URL || '/atlas').replace(/\/+$/, '');
/**
 * Atlas page budget (2048² RGBA pages, 16 MiB each) by device memory. The
 * full atlas's working set on the Pixel 10a (8 GB): 22 pages at the 杭州城
 * spawn, 28 with the M0 crowd (20 山鸡, 12 蝙蝠, 4 万年树妖); 24 slots
 * thrashed there (77 evictions in 10 s), 32 did not. `?pages=N` overrides it.
 */
export function pageBudgetBytes(deviceMemoryGb: number | undefined, override: string | null): number {
  const memory = deviceMemoryGb ?? 4;
  const pages = override && Number(override) > 0 ? Number(override) : memory >= 8 ? 32 : memory >= 4 ? 20 : 12;
  return pages * 2048 * 2048 * 4;
}

/** A press that moves less than this (CSS px) and lasts less than TAP_MS is a tap. */
const TAP_SLOP = 14;
const TAP_MS = 600;

export function World({ driver }: { driver: GameDriver }) {
  const { view, scene } = useSnapshot(driver);
  const canvas = useRef<HTMLCanvasElement>(null);
  const overlayCanvas = useRef<HTMLCanvasElement>(null);
  const renderer = useRef<WorldRenderer | null>(null);
  const source = useRef<FacadeFrameSource | null>(null);
  const overlayState = useRef<OverlayState>({ lockedTarget: '', talkTarget: '', marker: null });
  const [talkChoice, setTalkChoice] = useState('');
  const press = useRef<{ id: number; x: number; y: number; t: number } | null>(null);
  const [error, setError] = useState('');
  const [panel, setPanel] = useState<PanelKey | null>(null);
  const perf = useRef<Perf | null>(null);
  const closePanel = useCallback(() => setPanel(null), []);
  const readStatus = useCallback(() => readRendererStatus(renderer.current, perf.current, source.current), []);
  useBackHandler(() => closeTopSheet(driver, panel, closePanel));
  const combat = useCombat(driver);
  useHeroNotices(combat);
  overlayState.current.lockedTarget = combat?.locked_target ?? '';

  useEffect(() => {
    let cancelled = false;
    let world: WorldRenderer | null = null;
    mark('in-world');
    ArtTable.load(`${ATLAS_URL}/art.xlart`)
      .then((table) => {
        mark('art-table');
        if (cancelled || !canvas.current || !overlayCanvas.current) return;
        const frames = new FacadeFrameSource(driver, {
          hasSprite: (k) => table.sprites.has(k),
          hasComposite: (p) => table.composites.has(`${p}/站立`),
        });
        const overlay = new WorldOverlay(overlayCanvas.current);
        const budget = pageBudgetBytes(
          (navigator as Navigator & { deviceMemory?: number }).deviceMemory,
          new URLSearchParams(location.search).get('pages'),
        );
        const created = new WorldRenderer(canvas.current, table, frames, ATLAS_URL, { pageBudget: budget });
        created.onFrame = (now) => {
          overlay.draw(created.camera, frames.actors(now), overlayState.current, now);
          if (created.counters.instances > 0) {
            mark('first-frame');
            // Interactive: the view's ground is fully baked and every visible sprite is drawn.
            const g = created.ground.stats;
            if (g.visible > 0 && g.incomplete === 0 && created.counters.framesMissing === 0) mark('interactive');
          }
        };
        world = created;
        renderer.current = created;
        source.current = frames;
        perf.current = installPerf(driver, created, frames, overlay);
        created.start();
      })
      .catch((e: unknown) => setError(`美术资源未就绪：${e instanceof Error ? e.message : String(e)}`));
    return () => {
      cancelled = true;
      world?.stop();
      renderer.current = null;
      source.current = null;
      perf.current = null;
    };
  }, [driver]);

  const onDown = (e: PointerEvent) => {
    press.current = { id: e.pointerId, x: e.clientX, y: e.clientY, t: performance.now() };
  };
  const onUp = (e: PointerEvent) => {
    const p = press.current;
    press.current = null;
    const world = renderer.current;
    const frames = source.current;
    if (!p || p.id !== e.pointerId || !world || !frames) return;
    if (Math.hypot(e.clientX - p.x, e.clientY - p.y) > TAP_SLOP || performance.now() - p.t > TAP_MS) return;
    const cam = world.camera;
    if (cam.scale <= 0) return;
    const rect = (e.currentTarget as HTMLElement).getBoundingClientRect();
    const wx = cam.x + (e.clientX - rect.left) / cam.scale;
    const wy = cam.y + (e.clientY - rect.top) / cam.scale;
    const hit = pickActor(frames.actors(performance.now()), wx, wy);
    if (hit) {
      if (hit.tap === 'talk') setTalkChoice(hit.id);
      driver.act((f) => f.tap_entity(hit.id));
    } else {
      overlayState.current.marker = { x: wx, y: wy, at: performance.now() };
      driver.act((f) => f.tap_world(wx, wy));
    }
  };

  const play = view.play;
  const sheet = view.sheet;
  const dialogue = play?.dialogue;
  const shop = play?.shop;
  // A dialogue an item or an NPC opens (土地卷轴's destinations) comes to the
  // front: the open panel closes, as the player has to answer it first.
  const talking = Boolean(dialogue);
  const talkable = scene && !scene.player.dead && !dialogue && !shop ? talkTargets(scene) : [];
  const talkTo = chooseTalkTarget(talkable, talkChoice);
  overlayState.current.talkTarget = talkTo;
  useEffect(() => {
    if (talking) setPanel(null);
  }, [talking]);
  return (
    <main class="world" data-screen="world">
      <canvas ref={canvas} data-world-canvas />
      <canvas
        ref={overlayCanvas}
        class="world-overlay"
        data-world-overlay
        onPointerDown={onDown}
        onPointerUp={onUp}
        onPointerCancel={() => { press.current = null; }}
      />
      <Fireworks celebration={play?.celebration} />
      <div class="hud touch">
        {error && <div class="toast" data-hud="art-error">{error}</div>}
        {scene && <StatusCard scene={scene} sheet={sheet} onOpen={() => setPanel('character')} />}
        {scene && <Buffs scene={scene} />}
        {scene && <MapPill scene={scene} sheet={sheet} onOpen={() => setPanel('map')} />}
        {scene && <Minimap scene={scene} onOpen={() => setPanel('map')} />}
        <TargetCard combat={combat} />
        <ChatStrip chat={play?.chat ?? []} onOpen={() => setPanel('social')} />
        <Stick driver={driver} />
        <ActionCluster driver={driver} combat={combat} />
        <TalkButton driver={driver} targets={talkable} chosen={talkTo} onChoose={setTalkChoice} />
        {scene && <QuickItems driver={driver} scene={scene} />}
        <MenuBar onOpen={setPanel} mailbox={play?.mailbox} />
        {scene && (
          <QuickModes
            afkOn={play?.assistant.running ?? false}
            mounted={scene.player.mounted}
            onAfk={() => setPanel('afk')}
            onMount={() => driver.act((f) => f.set_mount(!scene.player.mounted))}
          />
        )}
        <Toasts notices={play?.notices ?? []} chat={play?.chat ?? []} />
        {dialogue && <DialogueSheet driver={driver} dialogue={dialogue} />}
        {!dialogue && shop && play && sheet && <ShopSheet driver={driver} play={play} sheet={sheet} />}
        {scene?.player.dead && <ReviveSheet driver={driver} />}
        <PanelHost driver={driver} open={panel} onClose={closePanel} readStatus={readStatus} />
      </div>
    </main>
  );
}

/** 设置's frame rate (the last second of rAF intervals) and page-cache line. */
function readRendererStatus(world: WorldRenderer | null, perf: Perf | null, frames: FacadeFrameSource | null): { fps: number; status: string } {
  const samples = perf?.frames.slice(-60) ?? [];
  const mean = samples.length ? samples.reduce((a, b) => a + b, 0) / samples.length : 0;
  const fps = mean > 0 ? Math.round(1000 / mean) : 0;
  if (!world) return { fps, status: '' };
  const p = world.pages.stats;
  // What a player can report when something is not drawn: actors with no art
  // in the atlas, actors whose page is still loading, failed page loads.
  const actors = frames?.actors(performance.now()) ?? [];
  const noArt = actors.filter((a) => a.kind !== 'hero' && !a.look).length;
  const waiting = actors.filter((a) => a.look && Number.isNaN(a.top)).length;
  return { fps, status: `图集页 ${p.resident}/${p.slots} · 等贴图 ${waiting} · 无图 ${noArt} · 加载失败 ${p.failures}` };
}
