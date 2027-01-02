// The page on a computer: mouse and keyboard only, 1440x900. Register, run
// with WASD, open panels by key, chat, then fight and loot near the hero.
//   XLQY_PHONE_URL=... node test/e2e/desktop.mjs
import { mkdir } from 'node:fs/promises';
import { chromium } from 'playwright';

const out = 'test-artifacts/desktop';
await mkdir(out, { recursive: true });
const wait = (ms) => new Promise((r) => setTimeout(r, ms));
const browser = await chromium.launch();
const page = await browser.newPage({ viewport: { width: 1440, height: 900 } });
const errors = [];
let bad = 0;
const pictures = [];
page.on('pageerror', (e) => errors.push(String(e)));
page.on('request', (r) => ['image', 'media', 'font'].includes(r.resourceType()) && pictures.push(r.url()));
const check = (name, ok, detail = '') => { if (!ok) bad++; console.log(ok ? 'PASS' : 'FAIL', name, JSON.stringify(detail)); };
const read = () => page.evaluate(() => {
  const { scene: s, view: v } = window.xlqyPhone.snapshot;
  return { x: s.player.x, y: s.player.y, map: v.sheet.map, exp: s.player.exp_text, bag: v.sheet.bag.map((i) => `${i.name}×${i.quantity}`), chat: v.play.chat.slice(-3) };
});
const cdp = await page.context().newCDPSession(page);
await cdp.send('Network.enable');
let bytes = 0;
cdp.on('Network.loadingFinished', (e) => (bytes += e.encodedDataLength));

await page.goto(process.env.XLQY_PHONE_URL);
await page.waitForSelector('[data-screen=login]');
check('the login page says what this version is', await page.locator('[data-lite-notice=login]').isVisible());
await page.screenshot({ path: `${out}/01-login.png` });
const account = `pc${Date.now().toString(36).slice(-6)}`;
await page.click('[data-action=register]');
await page.fill('input[name=reg-account]', account);
await page.fill('input[name=reg-password]', `${account}pw`);
await page.fill('input[name=reg-password2]', `${account}pw`);
await page.click('[data-action=register-submit]');
await page.waitForSelector('[data-form=register] [role=alert]');
check('no QQ number: the server refuses and says why', true, await page.locator('[data-form=register] [role=alert]').innerText());
await page.fill('input[name=reg-qq]', '10001');
await page.click('[data-action=register-submit]');
await page.waitForSelector('[data-screen=character-select]');
await page.click('[data-action=create]');
await page.fill('input[name=character-name]', `电${account.slice(-4)}`);
await page.click('[data-action=create-submit]');
await page.waitForSelector('[data-screen=world]', { timeout: 20000 }).catch(() => page.click('[data-action=enter]'));
await page.waitForFunction(() => window.xlqyPhone.readMapScene() !== null, null, { timeout: 30000 });
await wait(1500);
check('bytes until the world stands (uncompressed js/css/wasm on the test host)', true, bytes);
await page.screenshot({ path: `${out}/02-world.png` });
await page.click('[data-action=dismiss-notice]');
check('the notice goes away for good', (await page.locator('[data-lite-notice=world]').count()) === 0);
const frame = await page.evaluate(() => window.xlqyFrameStats);
check('ground, objects and actors are drawn', frame.tiles > 5 && frame.actors > 1, frame);

let moved = 0;
for (const key of ['KeyA', 'KeyD', 'KeyW', 'KeyS']) {
  const from = await read();
  await page.keyboard.down(key);
  await wait(1200);
  await page.keyboard.up(key);
  await wait(700);
  const to = await read();
  if (Math.hypot(to.x - from.x, to.y - from.y) > 40) moved++;
}
check('WASD runs the hero', moved >= 2, { directions: moved });
for (const [key, sheet] of [['KeyB', 'bag'], ['KeyC', 'character'], ['KeyK', 'skills'], ['KeyQ', 'tasks'], ['KeyG', 'afk'], ['KeyM', 'map']]) {
  await page.keyboard.press(key);
  const open = await page.waitForSelector(`[data-sheet=${sheet}]`, { timeout: 3000 }).then(() => true, () => false);
  if (sheet === 'bag') await page.screenshot({ path: `${out}/03-bag.png` });
  await page.keyboard.press('Escape');
  await wait(150);
  check(`${key} opens ${sheet}, Esc closes it`, open && (await page.locator(`[data-sheet=${sheet}]`).count()) === 0);
}
await page.keyboard.press('Enter');
await page.waitForSelector('[data-hud=chat-input] input');
await page.waitForFunction(() => document.activeElement?.tagName === 'INPUT', null, { timeout: 3000 });
await page.keyboard.insertText('电脑版测试 wasd');
await page.waitForTimeout(100);
await page.keyboard.press('Enter');
const chatted = await page.waitForFunction(() => window.xlqyPhone.snapshot.view.play.chat.some((l) => l.includes('电脑版测试')), null, { timeout: 6000 }).then(() => true, () => false);
check('Enter chats', chatted, chatted ? '' : await page.evaluate(() => [window.xlqyPhone.snapshot.view.play.chat.slice(-6), window.xlqyPhone.snapshot.view.play.notices.slice(-3)]));
const layout = await page.evaluate(() => {
  const boxes = ['status', 'map', 'skills', 'items', 'actions', 'menu', 'chat-log', 'tracker'].map((k) => [k, document.querySelector(`[data-hud="${k}"]`)?.getBoundingClientRect()]).filter(([, b]) => b);
  const hit = [];
  for (let i = 0; i < boxes.length; i++) for (let j = i + 1; j < boxes.length; j++) {
    const [a, b] = [boxes[i][1], boxes[j][1]];
    if (a.left < b.right - 1 && b.left < a.right - 1 && a.top < b.bottom - 1 && b.top < a.bottom - 1) hit.push(`${boxes[i][0]}/${boxes[j][0]}`);
  }
  return { hit, stick: getComputedStyle(document.querySelector('[data-hud=stick]')).display };
});
check('HUD pieces do not overlap', layout.hit.length === 0, layout);
check('only sprite pages are pictures, no sound or font', pictures.length > 0 && pictures.every((u) => /\/assets\/[a-z0-9]+-[\w-]+\.webp$/.test(u)), pictures);
check('no page errors', errors.length === 0, errors.slice(0, 3));
await browser.close();
process.exit(bad ? 1 : 0);
