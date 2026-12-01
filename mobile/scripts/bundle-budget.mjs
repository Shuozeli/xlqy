// JS+CSS gzip budget for the phone client (no UI framework bloat).
import { readdirSync, readFileSync, statSync } from 'node:fs';
import path from 'node:path';
import { gzipSync } from 'node:zlib';

const dist = path.resolve(process.argv[2] ?? 'dist');
const assetsDir = path.join(dist, 'assets');
const JS_CSS_GZIP_BUDGET = 150_000;

let jsBytes = 0;
let cssBytes = 0;
for (const name of readdirSync(assetsDir)) {
  if (name.startsWith('e2e_harness-')) continue;
  const full = path.join(assetsDir, name);
  if (!statSync(full).isFile()) continue;
  if (name.endsWith('.js')) jsBytes += gzipSync(readFileSync(full)).length;
  else if (name.endsWith('.css')) cssBytes += gzipSync(readFileSync(full)).length;
}
const total = jsBytes + cssBytes;
console.log(
  `[budget] JS ${jsBytes}B + CSS ${cssBytes}B = ${total}B gzip (budget ${JS_CSS_GZIP_BUDGET}B)`,
);
if (total > JS_CSS_GZIP_BUDGET) {
  throw new Error(`[budget] JS+CSS gzip ${total}B exceeds ${JS_CSS_GZIP_BUDGET}B`);
}
