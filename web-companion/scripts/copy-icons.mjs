// Copy the original item icons into dist/icons/i/<16hex>.png (immutable,
// public by icon id; design "Icons"). Only content-id PNGs from the
// committed assets/items/ are copied; ids on the alpha-fix skip list are not.
import { copyFileSync, existsSync, mkdirSync, readFileSync, readdirSync } from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const here = path.dirname(fileURLToPath(import.meta.url));
const repo = path.resolve(here, '..', '..');
const dist = path.resolve(process.argv[2] ?? 'dist');
const source = path.join(repo, 'assets', 'items');
const skipFile = path.join(repo, 'tools', 'fix_actor_alpha_skip.txt');
const skip = existsSync(skipFile) ? readFileSync(skipFile, 'utf8') : '';
const target = path.join(dist, 'icons', 'i');
mkdirSync(target, { recursive: true });
if (!existsSync(source)) {
  console.log('[icons] assets/items/ not present; skipping optional item icon copy');
  process.exit(0);
}
let copied = 0;
for (const name of readdirSync(source)) {
  const id = name.match(/^([0-9a-f]{16})\.png$/)?.[1];
  if (!id || skip.includes(id)) continue;
  copyFileSync(path.join(source, name), path.join(target, name));
  copied += 1;
}
console.log(`[icons] ${copied} item icons -> ${path.relative(process.cwd(), target)}`);
