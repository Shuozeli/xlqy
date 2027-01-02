// Portrait phone pictures of the pixel look in the running game.
//   XLQY_PHONE_URL=... XLQY_ACCOUNT=... XLQY_PASSWORD=... node test/e2e/pixel_shots.mjs name:x,y ...
import { mkdir } from 'node:fs/promises';
import { chromium } from 'playwright';

const out = 'test-artifacts/pixel';
await mkdir(out, { recursive: true });
const browser = await chromium.launch();
const context = await browser.newContext({ viewport: { width: 390, height: 844 }, deviceScaleFactor: 2, hasTouch: true, isMobile: true });
const page = await context.newPage();
page.on('pageerror', (e) => console.log('ERROR', String(e)));
page.on('console', (m) => m.type() === 'error' && console.log('CONSOLE', m.text()));
await page.goto(process.env.XLQY_PHONE_URL);
await page.fill('input[name=account]', process.env.XLQY_ACCOUNT);
await page.fill('input[name=password]', process.env.XLQY_PASSWORD);
await page.locator('[data-form=login] button[type=submit], [data-action=login]').first().tap();
await page.waitForSelector('[data-screen=character-select]');
await page.locator('[data-action=enter]').first().tap();
await page.waitForFunction(() => window.xlqyPhone.readMapScene() !== null, null, { timeout: 60000 });
await page.waitForTimeout(1500);
const dismiss = page.locator('[data-action=dismiss-notice]');
if (await dismiss.isVisible()) await dismiss.tap();
for (const spec of process.argv.slice(2)) {
  const [name, at] = spec.split(':');
  const [x, y] = at.split(',').map(Number);
  let last = '';
  for (let i = 0; i < 90; i++) {
    const p = await page.evaluate(([x, y]) => {
      const p = window.xlqyPhone.snapshot.scene.player;
      const d = Math.hypot(p.x - x, p.y - y);
      if (d > 90) window.xlqyPhone.act((f) => f.walk_to_pos(x, y));
      return { d, at: `${p.x},${p.y}` };
    }, [x, y]);
    if (p.d <= 90 || (i > 6 && p.at === last)) break;
    last = p.at;
    await page.waitForTimeout(2500);
  }
  await page.waitForTimeout(1200);
  await page.screenshot({ path: `${out}/${name}.png` });
  const hide = (v) => page.evaluate((v) => document.querySelectorAll('.world > *:not(canvas)').forEach((e) => (e.style.visibility = v)), v);
  await hide('hidden');
  await page.waitForTimeout(200);
  await page.screenshot({ path: `${out}/${name}-clean.png` });
  await hide('');
  console.log(name, last, JSON.stringify(await page.evaluate(() => window.xlqyFrameStats)));
}
console.log('frame ms', await page.evaluate(() => new Promise((r) => { let n = 0; const t = performance.now(); const f = () => (++n === 120 ? r(((performance.now() - t) / 120).toFixed(1)) : requestAnimationFrame(f)); requestAnimationFrame(f); })));
await browser.close();
