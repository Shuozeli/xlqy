// Real-server E2E of the phone client: an emulated 390x844 phone (DPR 2,
// touch only) against a running game server.
//
//   XLQY_PHONE_URL=http://<host>:<port>/ XLQY_ACCOUNT=... XLQY_PASSWORD=... \
//   XLQY_CHARACTER=... node test/e2e/real-server.mjs
//
// The build bakes the server socket (VITE_XLQY_WS_URL). Checks print as
// PASS/FAIL lines; screenshots go to XLQY_E2E_OUTPUT (default test-artifacts/e2e).
import { mkdir } from 'node:fs/promises';
import { resolve } from 'node:path';
import { chromium } from 'playwright';

const env = (name) => {
  const value = process.env[name];
  if (!value) throw new Error(`${name} is required`);
  return value;
};
const out = resolve(process.env.XLQY_E2E_OUTPUT ?? 'test-artifacts/e2e');
await mkdir(out, { recursive: true });
const results = [];
const check = (name, ok, detail = '') => {
  results.push(ok);
  console.log(`${ok ? 'PASS' : 'FAIL'} ${name}${detail ? ` ${JSON.stringify(detail)}` : ''}`);
};
const wait = (ms) => new Promise((r) => setTimeout(r, ms));

const browser = await chromium.launch({ headless: true, args: ['--no-sandbox'] });
const context = await browser.newContext({ viewport: { width: 390, height: 844 }, deviceScaleFactor: 2, isMobile: true, hasTouch: true });
const page = await context.newPage();
const errors = [];
const requests = [];
page.on('pageerror', (e) => errors.push(String(e)));
page.on('console', (m) => m.type() === 'error' && errors.push(m.text()));
page.on('response', async (r) => {
  const length = Number(r.headers()['content-length'] ?? 0);
  requests.push({ url: new URL(r.url()).pathname, length });
});
const shot = (name) => page.screenshot({ path: `${out}/${name}.png` });
const tap = async (selector) => {
  const box = await page.locator(selector).first().boundingBox();
  if (!box) throw new Error(`no ${selector}`);
  await page.touchscreen.tap(box.x + box.width / 2, box.y + box.height / 2);
};
const hero = () => page.evaluate(() => {
  const p = window.xlqyPhone.snapshot.scene?.player;
  return p ? { x: p.x, y: p.y } : null;
});
const cdp = await context.newCDPSession(page);
const touch = (type, x, y) => cdp.send('Input.dispatchTouchEvent', { type, touchPoints: type === 'touchEnd' ? [] : [{ x, y, id: 1 }] });

// 1. Login and character select, by touch.
await page.goto(env('XLQY_PHONE_URL'), { waitUntil: 'load' });
await page.waitForSelector('[data-screen=login]', { timeout: 30000 });
await tap('input[name=account]');
await page.locator('input[name=account]').fill('');
await page.keyboard.insertText(env('XLQY_ACCOUNT'));
await tap('input[name=password]');
await page.keyboard.insertText(env('XLQY_PASSWORD'));
await shot('01-login');
await tap('[data-action=login]');
const selected = await page.waitForSelector('[data-screen=character-select]', { timeout: 30000 }).then(() => true, () => false);
check('touch login reaches character select', selected);
await shot('02-select');
await tap(`[data-character="${env('XLQY_CHARACTER')}"]`);
await tap('[data-action=enter]');
const inWorld = await page.waitForSelector('[data-screen=world]', { timeout: 60000 }).then(() => true, () => false);
check('entering the game shows the world', inWorld);
const mapReady = await page.waitForFunction(() => window.xlqyPhone.readMapScene() !== null, null, { timeout: 30000 }).then(() => true, () => false);
check('the typed map frame loads (tiles, objects)', mapReady);
await wait(1500);
await shot('03-world');

// 2. The original map data is what is drawn: cells, objects, actors.
const data = await page.evaluate(() => {
  const m = window.xlqyPhone.readMapScene();
  return { ground: m.ground_objects.length, scene: m.scene_objects.length, entities: window.xlqyPhone.snapshot.scene.entities.length, frame: window.xlqyFrameStats };
});
check('the map frame carries original tiles, objects and actors', data.ground > 0 && data.scene > 0 && data.entities > 0, data);
check('the frame draws visible cells and objects from the map data', data.frame.tiles > 20 && data.frame.objects > 0 && data.frame.actors > 1, data.frame);
check('the layout table knows every drawn cell and object', data.frame.tileHits === data.frame.tiles && data.frame.objectHits >= data.frame.objects * 0.95, data.frame);

// 2b. HUD in place, no source art fetched.
const hud = await page.evaluate(() => ['status', 'map', 'skills', 'items', 'stick', 'actions', 'menu'].every((k) => document.querySelector(`[data-hud=${k}]`)));
check('mobile HUD: status, map, skills, items, stick, actions, menu', hud);
// Vite's own bundle lives in /assets/ (js, css, wasm); anything else from a
// source-art folder or any bitmap would be source art.
const art = requests.filter((r) => /\.(png|jpe?g|webp|gif)$/i.test(r.url) || /^\/(static\/(?!maps\/)|tiles|img|enemies|npcs|player|skills|items|ui)\//.test(r.url));
check('no image or source-art request', art.length === 0, art.slice(0, 5));

// 3. Tap-walk: a tap ~100 world px from the hero moves the hero (tries the
// four sides; a wall may block one).
const before = await hero();
let after = before;
const heroScreen = await page.evaluate(() => {
  const c = document.querySelector('[data-world-canvas]').getBoundingClientRect();
  return { x: c.width / 2, y: c.height / 2 };
});
for (const [dx, dy] of [[110, 0], [-110, 0], [0, 110], [0, -110]]) {
  await page.touchscreen.tap(heroScreen.x + dx, heroScreen.y + dy);
  await wait(2200);
  after = await hero();
  if (Math.hypot(after.x - before.x, after.y - before.y) > 40) break;
}
check('tap on the ground walks there', after && before && Math.hypot(after.x - before.x, after.y - before.y) > 40, { before, after });

// 4. Joystick: hold a direction for 1.5 s (up-left, else down-right).
const stick = await page.locator('[data-hud=stick]').boundingBox();
const sx = stick.x + stick.width / 2;
const sy = stick.y + stick.height / 2;
const beforeStick = await hero();
let afterStick = beforeStick;
for (const k of [-1, 1]) {
  await touch('touchStart', sx, sy);
  for (let i = 1; i <= 6; i++) await touch('touchMove', sx + k * i * 8, sy + k * i * 8);
  await wait(1500);
  await touch('touchEnd', sx, sy);
  await wait(800);
  afterStick = await hero();
  if (Math.hypot(afterStick.x - beforeStick.x, afterStick.y - beforeStick.y) > 40) break;
}
check('the joystick runs the hero', afterStick && beforeStick && Math.hypot(afterStick.x - beforeStick.x, afterStick.y - beforeStick.y) > 40, { beforeStick, afterStick });
await shot('04-joystick');

// 5. Panels.
await tap('[data-menu=bag]');
const bag = await page.waitForSelector('[data-sheet=bag]', { timeout: 5000 }).then(() => true, () => false);
check('背包 opens the bag sheet', bag);
await shot('05-bag');
await tap('[data-action=close-sheet]');
await tap('[data-hud=status]');
const sheet = await page.waitForSelector('[data-sheet=character]', { timeout: 5000 }).then(() => true, () => false);
check('the status card opens the character sheet', sheet);
await shot('06-character');
await tap('[data-action=close-sheet]');
await tap('[data-menu=chat]');
const chat = await page.waitForSelector('[data-hud=chat-input] input', { timeout: 5000 }).then(() => true, () => false);
check('聊天 opens the chat input', chat);
await page.keyboard.insertText('手机版测试');
await page.keyboard.press('Enter');
const echoed = await page.waitForFunction(() => (window.xlqyPhone.snapshot.view.play?.chat ?? []).some((l) => l.includes('手机版测试')), null, { timeout: 8000 }).then(() => true, () => false);
check('a chat line reaches the server and comes back', echoed, echoed ? '' : await page.evaluate(() => (window.xlqyPhone.snapshot.view.play?.chat ?? []).slice(-3)));
await shot('07-chat');

// 6. Download weight and errors.
const bytes = requests.reduce((sum, r) => sum + r.length, 0);
console.log(`[e2e] ${requests.length} responses, ${bytes} content-length bytes`);
check('no page errors', errors.length === 0, errors.slice(0, 5));
await browser.close();
const failed = results.filter((ok) => !ok).length;
console.log(`[e2e] ${results.length - failed}/${results.length} passed`);
process.exit(failed ? 1 : 0);
