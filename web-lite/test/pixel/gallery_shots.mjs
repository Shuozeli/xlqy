// node test/pixel/gallery_shots.mjs <folder: built gallery + art + data> <out> [map numbers...]
import { mkdir, readFile } from 'node:fs/promises';
import path from 'node:path';
import { chromium } from 'playwright';

const [dir, out, ...only] = process.argv.slice(2);
await mkdir(out, { recursive: true });
const index = JSON.parse(await readFile(path.join(dir, 'data/index.json'), 'utf8'));
const browser = await chromium.launch();
const page = await browser.newPage({ viewport: { width: 960, height: 600 } });
page.on('pageerror', (e) => console.log('ERROR', String(e)));
const TYPE = { '.html': 'text/html', '.js': 'text/javascript', '.webp': 'image/webp', '.json': 'application/json' };
await page.route('http://gallery.test/**', async (route) => {
  const file = path.join(dir, decodeURIComponent(new URL(route.request().url()).pathname));
  try { await route.fulfill({ body: await readFile(file), contentType: TYPE[path.extname(file)] ?? 'application/octet-stream' }); } catch { await route.fulfill({ status: 404 }); }
});
for (const n of only.length ? only.map(Number) : index.keys()) {
  for (let s = 0; s < Math.max(1, index[n][2].length); s++) {
    await page.goto(`http://gallery.test/gallery.html?data=${n}.json&spot=${s}&from=${s * 14}`);
    await page.waitForFunction(() => document.title.startsWith('done'), null, { timeout: 60000 });
    await page.screenshot({ path: `${out}/${String(n).padStart(2, '0')}_${s}.jpg`, type: 'jpeg', quality: 85 });
    console.log(n, s, index[n][0], await page.title());
  }
}
await browser.close();
