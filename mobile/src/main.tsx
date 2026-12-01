import { render } from 'preact';
import init from './generated/facade/xlqy_web_facade.js';
import { GameDriver, TICK_MS } from './app/driver';
import { gameServerUrl } from './app/config';
import { App } from './ui/App';
import { ArtTables, setTables } from './art';
import './ui/theme.css';
import { mark } from './app/marks';

async function start(): Promise<void> {
  mark('boot');
  const table = (name: string) => fetch(`/art/${name}.bin`).then((r) => (r.ok ? r.arrayBuffer() : null)).catch(() => null);
  const [tiles, objects, actors, shapes] = await Promise.all([table('tiles'), table('objects'), table('actors'), table('shapes'), init()]);
  setTables(new ArtTables({ tiles, objects, actors, shapes }));
  mark('wasm');
  const driver = new GameDriver(gameServerUrl());
  driver.resumeRemembered();
  window.setInterval(() => driver.tick(), TICK_MS);
  (window as unknown as { xlqyPhone: GameDriver }).xlqyPhone = driver;
  render(<App driver={driver} />, document.getElementById('app')!);
}

void start();
