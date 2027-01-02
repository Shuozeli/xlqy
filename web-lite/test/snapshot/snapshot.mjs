// Visual snapshot tests: the procedural art (review/gallery.html) and the
// Preact UI screens (review/screens.html).
//
//   node test/snapshot/snapshot.mjs            compare against baseline/
//   node test/snapshot/snapshot.mjs --update   rewrite baseline/
//   SNAPSHOT_SELFTEST=1 node ...               gallery shifts one figure by 2 px;
//                                              the run must FAIL (proves detection)
//
// Starts a local Vite dev server on 127.0.0.1 (test-only), renders the
// pages in headless Chromium at DPR 1, screenshots every [data-snapshot]
// element and diffs it with pixelmatch. Failures write
// test-artifacts/snapshot/<name>.{actual,diff}.png; every run writes
// test-artifacts/snapshot/index.html for human review.

import { mkdirSync, readFileSync, rmSync, writeFileSync, existsSync, copyFileSync } from 'node:fs';
import { createServer as netServer } from 'node:net';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import pixelmatch from 'pixelmatch';
import { chromium } from 'playwright';
import { PNG } from 'pngjs';
import { createServer } from 'vite';
import { writeReport } from './report.mjs';

const HERE = dirname(fileURLToPath(import.meta.url));
const ROOT = resolve(HERE, '../..');
const BASELINE = join(HERE, 'baseline');
const OUT = join(ROOT, 'test-artifacts/snapshot');
const UPDATE = process.argv.includes('--update');
const SELFTEST = process.env.SNAPSHOT_SELFTEST === '1';
/** Per-pixel colour threshold (pixelmatch) and allowed share of differing pixels. */
const PIXEL_THRESHOLD = 0.1;
const MAX_DIFF_RATIO = 0.001;
/**
 * Also fail when one gallery cell (one figure, one tile...) differs in more
 * than this share: a single sprite regressing is a small share of its sheet
 * (a 2 px shift of one figure is ~0.04% of a figures sheet).
 */
const MAX_CELL_RATIO = 0.01;
/** Snapshot pages and their viewports (UI screens at phone size). */
const PAGES = [
  { path: 'review/gallery.html', viewport: { width: 1280, height: 900 } },
  { path: 'review/screens.html', viewport: { width: 390, height: 844 } },
];
/** Freeze anything that could move between runs (UI pages; harmless on canvases). */
const FREEZE = '*,*::before,*::after{animation:none!important;transition:none!important;caret-color:transparent!important}';

function freePort() {
  return new Promise((ok, fail) => {
    const s = netServer();
    s.unref();
    s.on('error', fail);
    s.listen(0, '127.0.0.1', () => {
      const { port } = s.address();
      s.close(() => ok(port));
    });
  });
}

async function startVite() {
  const port = await freePort();
  const server = await createServer({
    root: ROOT,
    logLevel: 'warn',
    clearScreen: false,
    server: { host: '127.0.0.1', port, strictPort: true, hmr: false, watch: null },
  });
  await server.listen();
  return { server, base: `http://127.0.0.1:${port}/` };
}

/** Render every page and return [{ name, cw, ch, png: Buffer }]. */
async function capture(base) {
  const browser = await chromium.launch({ args: ['--force-color-profile=srgb', '--disable-lcd-text', '--font-render-hinting=none'] });
  try {
    const shots = [];
    for (const { path, viewport } of PAGES) {
      const page = await browser.newPage({ viewport, deviceScaleFactor: 1 });
      const errors = [];
      page.on('pageerror', (e) => errors.push(String(e)));
      await page.goto(`${base}${path}${SELFTEST ? '?selftest=1' : ''}`);
      await page.addStyleTag({ content: FREEZE });
      await page.waitForFunction(() => window.galleryReady === true || false, null, { timeout: 120_000 }).catch(() => {
        throw new Error(`${path} did not become ready: ${errors.join('; ') || 'timeout'}`);
      });
      if (errors.length) throw new Error(`${path} page errors: ${errors.join('; ')}`);
      for (const el of await page.locator('[data-snapshot]').all()) {
        const name = await el.getAttribute('data-snapshot');
        const [cw, ch] = ((await el.getAttribute('data-cell')) ?? '0x0').split('x').map(Number);
        shots.push({ name, cw, ch, png: await el.screenshot({ animations: 'disabled', caret: 'hide', scale: 'css', timeout: 60_000 }) });
      }
      await page.close();
    }
    const names = shots.map((s) => s.name);
    const dup = names.find((n, i) => names.indexOf(n) !== i);
    if (dup) throw new Error(`duplicate snapshot name ${dup}`);
    return shots;
  } finally {
    await browser.close();
  }
}

/** The worst cell's share of differing (pure red) pixels in a pixelmatch diff image. */
function worstCell(diff, cw, ch) {
  if (!cw || !ch) return { ratio: 0, at: null };
  let worst = { ratio: 0, at: null };
  for (let y0 = 0; y0 < diff.height; y0 += ch) {
    for (let x0 = 0; x0 < diff.width; x0 += cw) {
      let n = 0;
      let area = 0;
      for (let y = y0; y < Math.min(y0 + ch, diff.height); y++) {
        for (let x = x0; x < Math.min(x0 + cw, diff.width); x++) {
          const i = (y * diff.width + x) * 4;
          area++;
          if (diff.data[i] === 255 && diff.data[i + 1] === 0 && diff.data[i + 2] === 0) n++;
        }
      }
      if (n / area > worst.ratio) worst = { ratio: n / area, at: [x0 / cw, y0 / ch] };
    }
  }
  return worst;
}

function compare(name, actualBuf, cw, ch) {
  const file = join(BASELINE, `${name}.png`);
  if (!existsSync(file)) return { name, status: 'FAIL', reason: 'no baseline (run snapshot:update)', ratio: 1 };
  const base = PNG.sync.read(readFileSync(file));
  const actual = PNG.sync.read(actualBuf);
  if (base.width !== actual.width || base.height !== actual.height) {
    const reason = `size ${actual.width}x${actual.height} != baseline ${base.width}x${base.height}`;
    return { name, status: 'FAIL', reason, ratio: 1 };
  }
  const { width, height } = base;
  const diff = new PNG({ width, height });
  const pixels = pixelmatch(base.data, actual.data, diff.data, width, height, { threshold: PIXEL_THRESHOLD });
  const ratio = pixels / (width * height);
  const cell = pixels > 0 ? worstCell(diff, cw, ch) : { ratio: 0, at: null };
  const status = ratio > MAX_DIFF_RATIO || cell.ratio > MAX_CELL_RATIO ? 'FAIL' : 'PASS';
  const where = cell.at ? `; worst cell col ${cell.at[0]} row ${cell.at[1]} ${(cell.ratio * 100).toFixed(2)}%` : '';
  const reason = `${pixels} px differ (${(ratio * 100).toFixed(3)}%)${where}`;
  return { name, status, pixels, ratio, reason, width, height, diff: pixels > 0 ? PNG.sync.write(diff) : null };
}

async function main() {
  const { server, base } = await startVite();
  let shots;
  try {
    shots = await capture(base);
  } finally {
    await server.close();
  }
  if (shots.length === 0) throw new Error('no [data-snapshot] elements');
  rmSync(OUT, { recursive: true, force: true });
  mkdirSync(OUT, { recursive: true });
  mkdirSync(BASELINE, { recursive: true });

  if (UPDATE) {
    if (SELFTEST) throw new Error('refusing to --update with SNAPSHOT_SELFTEST=1');
    for (const { name, png } of shots) {
      writeFileSync(join(BASELINE, `${name}.png`), png);
      console.log(`UPDATED ${name}`);
    }
    console.log(`\n${shots.length} baselines written to ${BASELINE}`);
    return 0;
  }

  const results = [];
  for (const { name, cw, ch, png } of shots) {
    const r = compare(name, png, cw, ch);
    // Every sheet's actual and baseline go to the review page; diffs when non-zero.
    writeFileSync(join(OUT, `${name}.actual.png`), png);
    if (existsSync(join(BASELINE, `${name}.png`))) copyFileSync(join(BASELINE, `${name}.png`), join(OUT, `${name}.baseline.png`));
    if (r.diff) writeFileSync(join(OUT, `${name}.diff.png`), r.diff);
    results.push(r);
    const detail = r.reason;
    console.log(`${r.status} ${name}: ${detail}`);
  }
  writeReport(join(OUT, 'index.html'), results, { selftest: SELFTEST, maxRatio: MAX_DIFF_RATIO, maxCell: MAX_CELL_RATIO });
  const failed = results.filter((r) => r.status === 'FAIL').length;
  console.log(`\n${results.length - failed}/${results.length} sheets passed. Review: ${join(OUT, 'index.html')}`);
  return failed ? 1 : 0;
}

main().then(
  (code) => process.exit(code),
  (err) => {
    console.error(err);
    process.exit(2);
  },
);
