// The world on a full-screen Canvas2D as pixel art: ground, ground
// objects, then one Y-sorted queue of scene objects and actors, then names,
// bars and effects. Input: a tap resolves through the facade's entities.

import type { GameDriver } from '../app/driver';
import type { SceneView } from '../generated/facade/xlqy_web_facade.js';
import { ActorState, HERO_ID } from './actors';
import { inView, pixelCamera, toWorld, type Camera } from './camera';
import { tapAction } from './pick';
import { Pursuit } from './pursuit';
import { GRID_WORLD_PER_PX } from '../pixel/tower';
import { PixelPainter } from '../pixel/painter';
import { buildQueue, type QueueActor } from './queue';

const MAX_DPR = 2;
const MARKER_MS = 500;

export class WorldRenderer {
  private frame = 0;
  private last = 0;
  private camera: Camera | null = null;
  private readonly actors = new ActorState();
  private readonly painter: PixelPainter;
  private marker: { x: number; y: number; at: number } | null = null;
  private down: { x: number; y: number; id: number } | null = null;
  private selectedId = '';
  /** The monster a tap started attacking (追击). */
  readonly pursuit = new Pursuit();

  constructor(
    private readonly canvas: HTMLCanvasElement,
    private readonly driver: GameDriver,
    private readonly onTarget: (id: string) => void,
  ) {
    this.painter = new PixelPainter(canvas.getContext('2d', { alpha: false })!);
  }

  start(): void {
    this.canvas.addEventListener('pointerdown', this.onDown);
    this.canvas.addEventListener('pointerup', this.onUp);
    const loop = (now: number) => {
      this.draw(now);
      this.frame = requestAnimationFrame(loop);
    };
    this.frame = requestAnimationFrame(loop);
  }

  stop(): void {
    cancelAnimationFrame(this.frame);
    this.canvas.removeEventListener('pointerdown', this.onDown);
    this.canvas.removeEventListener('pointerup', this.onUp);
  }

  private onDown = (event: PointerEvent) => {
    this.down = { x: event.clientX, y: event.clientY, id: event.pointerId };
  };

  private onUp = (event: PointerEvent) => {
    const down = this.down;
    this.down = null;
    const scene = this.driver.snapshot.scene;
    if (!down || down.id !== event.pointerId || !this.camera || !scene) return;
    if (Math.hypot(event.clientX - down.x, event.clientY - down.y) > 14) return;
    const rect = this.canvas.getBoundingClientRect();
    const [wx, wy] = toWorld(this.camera, event.clientX - rect.left, event.clientY - rect.top);
    const action = tapAction(scene.entities, wx, wy);
    switch (action.kind) {
      case 'talk':
        this.selectedId = action.id;
        this.onTarget(action.id);
        this.driver.act((f) => f.tap_entity(action.id));
        break;
      case 'attack':
        this.selectedId = action.id;
        this.onTarget(action.id);
        this.pursuit.start(action.id, scene.entities.find((e) => e.id === action.id)?.hp ?? 0, performance.now());
        this.driver.act((f) => f.tap_entity(action.id));
        break;
      case 'pickup':
        this.driver.act((f) => f.tap_entity(action.id));
        break;
      case 'resource':
        this.pursuit.stop();
        this.selectedId = action.id;
        this.onTarget(action.id);
        this.driver.act((f) => f.resource_action(action.id, action.resourceKind));
        break;
      default:
        this.pursuit.stop();
        this.marker = { x: action.x, y: action.y, at: performance.now() };
        this.driver.act((f) => f.walk_to_pos(Math.max(0, action.x), Math.max(0, action.y)));
    }
  };

  private resize(): [number, number] {
    const dpr = Math.min(window.devicePixelRatio || 1, MAX_DPR);
    const width = this.canvas.clientWidth;
    const height = this.canvas.clientHeight;
    const pw = Math.round(width * dpr);
    const ph = Math.round(height * dpr);
    if (this.canvas.width !== pw || this.canvas.height !== ph) {
      this.canvas.width = pw;
      this.canvas.height = ph;
    }
    this.painter.screen.setTransform(dpr, 0, 0, dpr, 0, 0);
    this.painter.dpr = dpr;
    return [width, height];
  }

  private draw(now: number): void {
    const dt = this.last ? now - this.last : 16;
    this.last = now;
    const [width, height] = this.resize();
    const scene = this.driver.snapshot.scene;
    const ctx = this.painter.screen;
    ctx.fillStyle = '#16241a';
    ctx.fillRect(0, 0, width, height);
    if (!scene || width === 0) return;
    this.actors.update(scene, now, dt);
    this.painter.beginFrame(width, height);
    const map = this.driver.readMapScene();
    const grid = this.driver.readMapGrid();
    const hero = this.actors.glide(HERO_ID)!;
    const camera = pixelCamera(width, height, this.painter.unit(width, height), GRID_WORLD_PER_PX, hero.x, hero.y, map?.world_w ?? 0, map?.world_h ?? 0);
    this.camera = camera;
    // Read-only, for review scenarios that tap actors on screen.
    (window as unknown as { xlqyCamera: Camera }).xlqyCamera = camera;
    if (map) {
      this.painter.ground(camera, map, grid, now);
    }
    this.drawActors(camera, scene, now);
    for (const burst of this.actors.bursts) this.painter.burst(camera, burst, this.actors.burstProgress(burst, now));
    (window as unknown as { xlqyFrameStats: unknown }).xlqyFrameStats = this.painter.stats;
    if (this.marker && now - this.marker.at < MARKER_MS) this.painter.marker(camera, this.marker.x, this.marker.y, (now - this.marker.at) / MARKER_MS);
    this.painter.present(width, height);
  }

  private drawActors(camera: Camera, scene: SceneView, now: number): void {
    const actors: QueueActor[] = [{ kind: 'actor', id: HERO_ID, sortY: this.actors.glide(HERO_ID)!.y }];
    for (const e of scene.entities) {
      const glide = this.actors.glide(e.id);
      if (glide && inView(camera, glide.x - 48, glide.y - 48, glide.x + 48, glide.y + 48)) {
        actors.push({ kind: 'actor', id: e.id, sortY: glide.y });
      }
    }
    const entityById = new Map(scene.entities.map((e) => [e.id, e]));
    const sheet = this.driver.snapshot.view.sheet;
    for (const item of buildQueue([], actors)) {
      if (item.kind !== 'actor') continue;
      const glide = this.actors.glide(item.id)!;
      const attack = this.actors.attacking(item.id, now);
      if (item.id === HERO_ID) {
        this.painter.hero(camera, glide, scene.player, sheet?.profession ?? '', attack, now);
      } else {
        this.painter.entity(camera, glide, entityById.get(item.id)!, attack, now, item.id === this.selectedId);
      }
    }
  }
}
