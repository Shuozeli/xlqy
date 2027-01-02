// Replace every data file of the built site (map frames, navigation files,
// layout tables) by its gzipped `<name>.gz`; src/app/site_file.ts unpacks them.
import { readFileSync, readdirSync, rmSync, writeFileSync } from 'node:fs';
import path from 'node:path';
import { constants, gzipSync } from 'node:zlib';

const dist = path.resolve(process.argv[2] ?? 'dist');
let count = 0;
let raw = 0;
let packed = 0;
for (const dir of ['art', 'nav', path.join('static', 'maps')]) {
  for (const name of readdirSync(path.join(dist, dir))) {
    if (!/\.(fbs|bin)$/.test(name)) continue;
    const file = path.join(dist, dir, name);
    const bytes = readFileSync(file);
    const zipped = gzipSync(bytes, { level: constants.Z_BEST_COMPRESSION });
    writeFileSync(`${file}.gz`, zipped);
    rmSync(file);
    count += 1;
    raw += bytes.length;
    packed += zipped.length;
  }
}
if (count === 0) throw new Error('[gzip] no data files');
console.log(`[gzip] ${count} data files: ${raw} -> ${packed} bytes`);
