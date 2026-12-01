// Build the shared game logic (client/crates/web-facade) to WebAssembly and
// generate its typed JS/TS bindings into src/generated/facade/ (gitignored,
// like the Rust crates' OUT_DIR). The .d.ts is the TypeScript contract.
//
//   cargo build --release --target wasm32-unknown-unknown -p xlqy-web-facade
//   wasm-bindgen --target web            (CLI version must match the crate)
//   wasm-opt -Oz                          (optional; skipped when absent)
//   size report                           (logged only; no budget, user 2026-11-19)
// It also copies the facade build's slim per-map navigation files
// (OUT_DIR/nav/<hash>.fbs, FlatBuffers WebMapNavDigest) to src/generated/nav/
// for scripts/copy-maps.mjs.
import { execFileSync } from 'node:child_process';
import { cpSync, existsSync, mkdirSync, readFileSync, rmSync, statSync } from 'node:fs';
import { homedir } from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { gzipSync } from 'node:zlib';

const here = path.dirname(fileURLToPath(import.meta.url));
const web = path.resolve(here, '..');
// XLQY_FACADE_CLIENT selects another client/ tree to build the facade from
// (M0: a tree carrying the scene projection until facade API v2 lands, M1).
const client = process.env.XLQY_FACADE_CLIENT
  ? path.resolve(process.env.XLQY_FACADE_CLIENT)
  : path.resolve(web, '..', 'client');
const outDir = path.join(web, 'src', 'generated', 'facade');
const navDir = path.join(web, 'src', 'generated', 'nav');
// No size budget: the user dropped the WASM size limit on 2026-11-19. The
// size is still printed so growth stays visible in build logs.

function lockedBindgenVersion() {
  const lock = readFileSync(path.join(client, 'Cargo.lock'), 'utf8');
  const match = lock.match(/name = "wasm-bindgen"\nversion = "([^"]+)"/);
  if (!match) throw new Error('wasm-bindgen not found in client/Cargo.lock');
  return match[1];
}

/** First existing candidate: env override, PATH, then trunk's tool cache. */
function tool(name, envVar, cacheDirs) {
  if (process.env[envVar]) return process.env[envVar];
  try {
    return execFileSync('which', [name], { encoding: 'utf8' }).trim();
  } catch {
    const caches = [
      path.join(homedir(), 'Library', 'Caches', 'dev.trunkrs.trunk'),
      path.join(homedir(), '.cache', 'trunk'),
    ];
    for (const cache of caches) {
      for (const dir of cacheDirs) {
        const candidate = path.join(cache, dir, name);
        if (existsSync(candidate)) return candidate;
      }
    }
    return null;
  }
}

// Cargo's build messages (local build tooling output, never served) name the
// facade build script's OUT_DIR, where build.rs wrote the navigation files.
const messages = execFileSync(
  'cargo',
  [
    'build', '--release', '--quiet', '--target', 'wasm32-unknown-unknown', '-p', 'xlqy-web-facade',
    '--message-format=json-render-diagnostics',
  ],
  { cwd: client, stdio: ['ignore', 'pipe', 'inherit'], encoding: 'utf8', maxBuffer: 256 * 1024 * 1024 },
);
const facadeOut = messages
  .split('\n')
  .filter((line) => line.includes('"build-script-executed"') && line.includes('xlqy-web-facade'))
  .map((line) => JSON.parse(line).out_dir)
  .at(-1);
if (!facadeOut || !existsSync(path.join(facadeOut, 'nav'))) {
  throw new Error('[build-wasm] the facade build did not report its navigation files');
}
rmSync(navDir, { recursive: true, force: true });
cpSync(path.join(facadeOut, 'nav'), navDir, { recursive: true });
// Honour CARGO_TARGET_DIR (a shared warm target directory) like cargo does.
const targetDir = process.env.CARGO_TARGET_DIR ? path.resolve(client, process.env.CARGO_TARGET_DIR) : path.join(client, 'target');
const wasm = path.join(targetDir, 'wasm32-unknown-unknown', 'release', 'xlqy_web_facade.wasm');

const version = lockedBindgenVersion();
const bindgen = tool('wasm-bindgen', 'WASM_BINDGEN', [`wasm-bindgen-${version}`]);
if (!bindgen) {
  throw new Error(`wasm-bindgen ${version} not found: cargo install wasm-bindgen-cli --version ${version}`);
}
rmSync(outDir, { recursive: true, force: true });
mkdirSync(outDir, { recursive: true });
execFileSync(bindgen, ['--target', 'web', '--out-dir', outDir, '--out-name', 'xlqy_web_facade', wasm], {
  stdio: 'inherit',
});

const output = path.join(outDir, 'xlqy_web_facade_bg.wasm');
const wasmOpt = tool('wasm-opt', 'WASM_OPT', ['wasm-opt-version_123/bin']);
if (wasmOpt) {
  execFileSync(wasmOpt, ['-Oz', '--enable-bulk-memory', '--enable-nontrapping-float-to-int', '-o', output, output], {
    stdio: 'inherit',
  });
} else {
  console.warn('[build-wasm] wasm-opt not found; size check runs on the unoptimised module');
}

const bytes = statSync(output).size;
const gzip = gzipSync(readFileSync(output)).length;
console.log(`[build-wasm] xlqy_web_facade_bg.wasm: ${bytes} bytes (${gzip} gzip)`);
