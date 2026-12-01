// Copy the typed map frames (FlatBuffers S2cMapResource: tile grid, ground
// and scene objects) to dist/static/maps/, where the facade's `map_fbs_asset`
// points, with each map's minimap image beside it (<stem>.jpg, world size
// / 16: the 小地图 of ui/world/Minimap.tsx). Both come from the original
// assets/ and are packed into the APK, never committed.
import { copyFileSync, mkdirSync, readdirSync } from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const here = path.dirname(fileURLToPath(import.meta.url));
const source = path.resolve(here, '..', '..', 'assets', 'maps');
const dist = path.resolve(process.argv[2] ?? 'dist');
const target = path.join(dist, 'static', 'maps');
mkdirSync(target, { recursive: true });
let copied = 0;
for (const name of readdirSync(source)) {
  if (!name.endsWith('.fbs') && !name.endsWith('.jpg')) continue;
  copyFileSync(path.join(source, name), path.join(target, name));
  copied += 1;
}
if (copied === 0) throw new Error('[map-frames] no typed map frames');
console.log(`[map-frames] ${copied} typed map frames and minimap images -> ${path.relative(process.cwd(), target)}`);
