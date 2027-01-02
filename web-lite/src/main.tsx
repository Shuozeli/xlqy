import { render } from 'preact';
import init from './generated/facade/xlqy_web_facade.js';
import { GameDriver, TICK_MS } from './app/driver';
import { gameServerUrl } from './app/config';
import { fetchSiteFile } from './app/site_file';
import { App } from './ui/App';
import { ArtTables, setTables } from './art';
import { loadAtlas } from './pixel/sprites';
import './ui/theme.css';

const root = document.getElementById('app')!;

async function start(): Promise<void> {
  render(<main class="screen pregame"><p class="spinner-text" data-screen="loading">正在加载（约 1 MB）…</p></main>, root);
  const table = (name: string) => fetchSiteFile(`art/${name}.bin`).then((bytes) => bytes.buffer);
  const [tiles, objects] = await Promise.all([table('tiles'), table('objects'), init(), loadAtlas()]);
  setTables(new ArtTables({ tiles, objects }));
  const driver = new GameDriver(gameServerUrl());
  window.setInterval(() => driver.tick(), TICK_MS);
  (window as unknown as { xlqyPhone: GameDriver }).xlqyPhone = driver;
  render(<App driver={driver} />, root);
}

start().catch((error: unknown) => {
  console.error(error);
  render(
    <main class="screen pregame">
      <p class="status" role="alert" data-screen="load-failed">加载失败：请检查网络，或换新一点的浏览器再试。</p>
      <button class="primary" onClick={() => window.location.reload()}>重新加载</button>
    </main>,
    root,
  );
});
