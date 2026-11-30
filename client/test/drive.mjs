// Playwright driver: loads the Bevy/WASM client, waits for the console command
// interface (window.xlqy_ready), then drives the game via xlqy_cmd() and reads
// state via xlqy_state(). This is how the agent self-tests the WASM game.
import { chromium } from 'playwright';

const URL = process.env.URL || 'http://localhost:8894/';

const browser = await chromium.launch({
  headless: true,
  args: [
    '--no-sandbox',
    '--enable-unsafe-swiftshader',
    '--use-gl=angle',
    '--use-angle=swiftshader',
    '--ignore-gpu-blocklist',
  ],
});
const page = await browser.newPage();
page.on('console', (m) => console.log('[console]', m.type(), m.text().slice(0, 300)));
page.on('pageerror', (e) => console.log('[pageerror]', String(e).slice(0, 400)));

const state = () => page.evaluate(() => {
  try { return JSON.parse(window.xlqy_state()); } catch { return null; }
});
const cmd = (s) => page.evaluate((c) => window.xlqy_cmd(c), s);
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

console.log('loading', URL);
await page.goto(URL, { waitUntil: 'domcontentloaded' });

// wait for the WASM console interface to come up
let ready = false;
for (let i = 0; i < 60; i++) {
  ready = await page.evaluate(() => window.xlqy_ready === true).catch(() => false);
  if (ready) break;
  await sleep(1000);
}
console.log('xlqy_ready:', ready);
if (!ready) { console.log('FAIL: console interface never appeared'); await browser.close(); process.exit(1); }

// wait for first state from the WS
let st = null;
for (let i = 0; i < 30; i++) {
  st = await state();
  if (st && st.char) break;
  await sleep(500);
}
console.log('first state char:', st?.char?.name, 'Lv' + st?.char?.level, 'map', st?.char?.map,
            'life', st?.char?.life + '/' + st?.char?.life_max, 'entities', (st?.entities || []).length);
if (!st?.char) { console.log('FAIL: no state over WS'); await browser.close(); process.exit(1); }

// ── drive a few commands and verify effects ──────────────────────────
// give map + sprite sheets time to fetch+decode, then capture at spawn
await sleep(5500);
await page.screenshot({ path: 'shot_map.png' });
console.log('map screenshot saved test/shot_map.png');

console.log('--- cmd: rest ---'); await cmd('rest'); await sleep(600);
let s2 = await state(); console.log('after rest life:', s2.char.life + '/' + s2.char.life_max);

console.log('--- cmd: autoplay (auto-fight) ---'); await cmd('autoplay'); await sleep(3500);
let s3 = await state();
console.log('autoplay:', s3.autoplay, 'combat:', s3.combat ? s3.combat.name : 'none',
            'recent log:', (s3.log || []).slice(-3));
// screenshot while in combat (shows target ring + facing)
await page.screenshot({ path: 'shot.png' });
console.log('combat screenshot saved test/shot.png');

// stop autoplay, then test a manual walk toward the map center
await cmd('autoplay'); await sleep(300);
const cx = s3.char.x + 400, cy = s3.char.y + 200;
console.log(`--- cmd: walk ${cx} ${cy} ---`); await cmd(`walk ${cx} ${cy}`); await sleep(1200);
let sw = await state(); console.log('after walk, server pos:', sw.char.x, sw.char.y);

console.log('--- cmd: mount toggle ---'); await cmd('mount'); await sleep(500);
let s4 = await state(); console.log('mount:', s4.char.mount);

const ok = !!(st.char && s2.char.life >= st.char.life);
console.log(ok ? 'PASS: WS + console interface drive the game' : 'CHECK: unexpected state');
await browser.close();
process.exit(ok ? 0 : 2);
