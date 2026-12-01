// Build gate: the page's JS and CSS stay small for mobile data (gzip sizes of
// dist/assets/*.js and *.css; the facade .wasm has its own budget in
// build-wasm.mjs, item icons load lazily). Raise a budget only with a reason.
import { readdirSync, readFileSync } from 'node:fs';
import path from 'node:path';
import { gzipSync } from 'node:zlib';

// 176_000 (2026-11-20): the branch already measured 175.1 kB before the
// 切磋/仇杀 PK panel and exit countdown on 人物 (about 0.3 kB more).
// 183_000 (2026-11-30): the shared facade now also exports the mobile
// client's API (stick/tap/press, scene projection, equipment windows, quick
// items); its wasm-bindgen glue in the page chunk measured 181.0 kB.
export const JS_GZIP_BUDGET = 183_000;
export const CSS_GZIP_BUDGET = 20_000;
// The error-report SDK chunks (vite.config.ts `sentry` group and the
// lazily imported error_reports_sdk): built only with a DSN and loaded after
// start-up, so they are kept out of the page budget and get their own.
export const REPORT_JS_GZIP_BUDGET = 40_000;
const REPORT_CHUNK = /^(sentry|error_reports_sdk)-/;
// A reporting build's page also carries the 发送错误报告 switch and the
// chunk's lazy-load glue (measured 1.1 KiB gzip, 2026-11-23); builds without a
// DSN keep the plain JS budget.
export const REPORT_PAGE_OVERHEAD = 1_200;

const assets = path.resolve(process.argv[2] ?? 'dist', 'assets');
const totals = { js: { raw: 0, gzip: 0 }, css: { raw: 0, gzip: 0 }, report: { raw: 0, gzip: 0 } };
for (const name of readdirSync(assets).sort()) {
  const kind = name.endsWith('.js') ? (REPORT_CHUNK.test(name) ? 'report' : 'js') : name.endsWith('.css') ? 'css' : null;
  if (!kind) continue;
  const bytes = readFileSync(path.join(assets, name));
  const gzip = gzipSync(bytes, { level: 9 }).length;
  totals[kind].raw += bytes.length;
  totals[kind].gzip += gzip;
  console.log(`[bundle] ${name}: ${bytes.length} bytes (${gzip} gzip)`);
}
const jsBudget = JS_GZIP_BUDGET + (totals.report.gzip > 0 ? REPORT_PAGE_OVERHEAD : 0);
const kb = (value) => `${(value / 1024).toFixed(1)} KiB`;
console.log(
  `[bundle] JS ${kb(totals.js.gzip)} gzip (budget ${kb(jsBudget)}), CSS ${kb(totals.css.gzip)} gzip (budget ${kb(CSS_GZIP_BUDGET)}), ` +
    `error reports ${kb(totals.report.gzip)} gzip (budget ${kb(REPORT_JS_GZIP_BUDGET)})`,
);
if (totals.js.gzip > jsBudget || totals.css.gzip > CSS_GZIP_BUDGET || totals.report.gzip > REPORT_JS_GZIP_BUDGET) {
  console.error('[bundle] over budget');
  process.exit(1);
}
