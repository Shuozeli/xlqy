// M0 renderer spike (docs/mobile-redesign.md §6.2, §8): the WebGL2 batcher
// drawing 杭州城 from the prototype atlas, fed by the real facade over a live
// local server. Measurement hooks live on `window.__m0`; a CDP script logs
// in (resume token) and reads them. No game rules here.

import init, { ScreenView } from '../src/generated/facade/xlqy_web_facade.js';
import { GameDriver, TICK_MS } from '../src/app/driver';
import { gameServerUrl } from '../src/app/config';
import { ArtTable } from '../src/render/art_table';
import { FacadeFrameSource } from '../src/render/facade_source';
import { WorldRenderer } from '../src/render/world_renderer';
import './spike.css';

const params = new URLSearchParams(window.location.search);
const ATLAS = params.get('atlas') || '/atlas';
const MB = 1024 * 1024;

interface Perf {
  frames: number[];
  renderMs: number[];
  long: number[];
  reset(): void;
}

async function start(): Promise<void> {
  const [table] = await Promise.all([ArtTable.load(`${ATLAS}/art.xlart`), init()]);
  const driver = new GameDriver(gameServerUrl());
  window.setInterval(() => driver.tick(), TICK_MS);
  const source = new FacadeFrameSource(
    driver,
    { hasSprite: (k) => table.sprites.has(k), hasComposite: (p) => table.composites.has(`${p}/站立`) },
  );
  const canvas = document.getElementById('world') as HTMLCanvasElement;
  const renderer = new WorldRenderer(canvas, table, source, ATLAS, {
    pageBudget: Number(params.get('budget') || 192) * MB,
    worldScale: Number(params.get('scale') || 0.84),
  });
  const perf: Perf = {
    frames: [],
    renderMs: [],
    long: [],
    reset() {
      this.frames = [];
      this.renderMs = [];
      this.long = [];
    },
  };
  let last = 0;
  renderer.onFrame = (now) => {
    if (last) perf.frames.push(now - last);
    last = now;
    perf.renderMs.push(renderer.counters.renderMs);
  };
  try {
    new PerformanceObserver((list) => {
      for (const e of list.getEntries()) perf.long.push(e.duration);
    }).observe({ type: 'longtask', buffered: true });
  } catch {
    // long tasks unsupported
  }
  renderer.start();

  const hud = document.getElementById('hud')!;
  if (params.get('hud') !== '0') {
    window.setInterval(() => {
      const f = perf.frames.slice(-60);
      const avg = f.length ? f.reduce((a, b) => a + b, 0) / f.length : 0;
      const c = renderer.counters;
      const p = renderer.pages.stats;
      hud.textContent = `${avg ? (1000 / avg).toFixed(0) : '-'} fps  draws ${c.draws}  quads ${c.instances}  actors ${c.actors}  objs ${c.sceneObjects}\n`
        + `pages ${p.resident}/${p.slots} (${(p.bytesResident / MB).toFixed(0)} MB) touched ${c.pagesTouched}  chunks ${renderer.ground.stats.visible}`;
    }, 500);
  }

  /** Resume-token login (test accounts only), then select or create the character. */
  async function enter(stored: string, name: string, profession = 0): Promise<boolean> {
    driver.act((f) => {
      if (!f.restore_login(stored)) throw new Error('restore_login rejected');
    });
    for (let i = 0; i < 200; i += 1) {
      const v = driver.snapshot.view;
      if (v.screen === ScreenView.InWorld && driver.snapshot.scene) return true;
      if (v.screen === ScreenView.CharacterSelect) {
        const idx = v.characters.findIndex((c) => c.name === name);
        if (idx >= 0) driver.act((f) => { f.select_character(idx); f.enter_game(); });
        else driver.act((f) => f.open_character_create());
      } else if (v.screen === ScreenView.CharacterCreate) {
        driver.act((f) => {
          f.edit_character_name(name);
          f.choose_profession(profession);
          f.choose_gender(0);
          f.submit_character_create();
        });
      }
      await new Promise((r) => setTimeout(r, 150));
    }
    return false;
  }

  Object.assign(window, {
    __m0: {
      driver,
      renderer,
      source,
      table,
      perf,
      enter,
      stats: () => ({
        counters: { ...renderer.counters },
        pages: { ...renderer.pages.stats },
        ground: { ...renderer.ground.stats },
        missing: [...source.missing],
        canvas: `${canvas.width}x${canvas.height}`,
      }),
    },
  });
}

void start();
