// Regenerate the TypeScript readers of the mobile art table
// (../schema/mobile/art.fbs) into src/render/art_fbs/ with flatc-rs
// (https://github.com/Shuozeli/flatbuffers-rs, the compiler the Rust crates
// use through flatc-rs-build). The output is committed, so a build without
// flatc keeps the checked-in readers; set FLATC=<path to flatc> to regenerate.
import { execFileSync } from 'node:child_process';
import { existsSync, mkdirSync, rmSync } from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const here = path.dirname(fileURLToPath(import.meta.url));
const web = path.resolve(here, '..');
const schema = path.resolve(web, '..', 'schema', 'mobile', 'art.fbs');
const out = path.join(web, 'src', 'render', 'art_fbs');

function flatc() {
  if (process.env.FLATC) return process.env.FLATC;
  try {
    return execFileSync('which', ['flatc'], { encoding: 'utf8' }).trim() || null;
  } catch {
    return null;
  }
}

const bin = flatc();
if (!bin) {
  if (existsSync(path.join(out, 'art.ts'))) {
    console.log('[schema] flatc not found; keeping the committed art table readers');
    process.exit(0);
  }
  throw new Error('[schema] flatc-rs not found: set FLATC to the flatc binary of flatbuffers-rs');
}
rmSync(out, { recursive: true, force: true });
mkdirSync(out, { recursive: true });
execFileSync(bin, ['--ts', '-o', out, schema], { stdio: 'inherit' });
console.log(`[schema] ${path.relative(web, schema)} -> ${path.relative(web, out)}`);
