// Copy the typed map frames (FlatBuffers S2cMapResource: tile grid, ground
// and scene objects — data, no art) to dist/static/maps/, where the facade's
// `map_fbs_asset` points. The minimap JPEGs next to them are never shipped.
import { copyFileSync, mkdirSync, readdirSync } from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const here = path.dirname(fileURLToPath(import.meta.url));
// XLQY_MAP_FRAMES: a folder of map frames kept outside this checkout.
const source = process.env.XLQY_MAP_FRAMES ?? path.resolve(here, '..', '..', 'assets', 'maps');
const dist = path.resolve(process.argv[2] ?? 'dist');
const target = path.join(dist, 'static', 'maps');
mkdirSync(target, { recursive: true });
let copied = 0;
for (const name of readdirSync(source)) {
  if (!name.endsWith('.fbs')) continue;
  copyFileSync(path.join(source, name), path.join(target, name));
  copied += 1;
}
if (copied === 0) throw new Error('[map-frames] no typed map frames');
console.log(`[map-frames] ${copied} typed map frames -> ${path.relative(process.cwd(), target)}`);
