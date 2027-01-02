// First-play download report (logged): facade WASM, JS+CSS, sprite atlas, art tables
// (.gz files are served as they are).
import { readdirSync, readFileSync, statSync } from 'node:fs';
import path from 'node:path';
import { brotliCompressSync, gzipSync } from 'node:zlib';

const dist = path.resolve(process.argv[2] ?? 'dist');
const rows = [];
function walk(dir) {
  for (const name of readdirSync(dir)) {
    const full = path.join(dir, name);
    if (statSync(full).isDirectory()) {
      if (!['static', 'nav'].includes(name)) walk(full);
    } else if (/\.(js|css|wasm|gz|html|webp)$/.test(name)) {
      const bytes = readFileSync(full);
      rows.push([path.relative(dist, full), bytes.length, name.endsWith('.gz') ? bytes.length : brotliCompressSync(bytes).length, gzipSync(bytes).length]);
    }
  }
}
walk(dist);
let total = 0;
for (const [name, raw, br] of rows) {
  total += br;
  console.log(`[size] ${name}: ${raw} raw, ${br} brotli`);
}
console.log(`[size] first play total: ${total} bytes brotli (+ per-map frame on entry)`);
