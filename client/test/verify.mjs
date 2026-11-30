// Declarative verification runner for the Bevy/WASM game.
//
// It loads the client, runs declarative `setup` steps (wait/cmd/wait-until),
// then evaluates a list of declarative `assert`s against the game's own
// introspection APIs — window.xlqy_state() (authoritative game state) and
// window.xlqy_render() (what the renderer actually drew last frame). No
// screenshots, no pixel-peeping: the client reports structured facts and the
// spec declares the expected facts.
//
//   node verify.mjs specs/render.json
//
// Spec shape:
//   { url, setup: [ {wait_ready} | {sleep_ms} | {cmd} | {wait:{get,op,value,timeout_ms}} ],
//     assert: [ {desc, get, op, value} ] }
//   get  = "state.<path>" | "render.<path>"   (dot path into the JSON)
//   op   = eq|ne|gte|lte|gt|lt|exists|truthy|includes
import { chromium } from 'playwright';
import fs from 'fs';

const specPath = process.argv[2] || 'specs/render.json';
const spec = JSON.parse(fs.readFileSync(specPath, 'utf8'));
const URL = process.env.URL || spec.url || 'http://localhost:8894/';

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
// dot-path with array support: "entities[name=毒蜂].frame_url" or "entities[0].hp"
function dig(o, p) {
  if (!p) return o;
  const toks = p.replace(/\[(.+?)\]/g, '.$1').split('.').filter((x) => x !== '');
  let cur = o;
  for (const t of toks) {
    if (cur == null) return undefined;
    if (Array.isArray(cur)) {
      if (/^\d+$/.test(t)) cur = cur[Number(t)];
      else {
        const eq = t.indexOf('=');
        if (eq > 0) { const k = t.slice(0, eq), val = t.slice(eq + 1); cur = cur.find((e) => String(e?.[k]) === val); }
        else return undefined;
      }
    } else cur = cur[t];
  }
  return cur;
}
function cmp(actual, op, expected) {
  switch (op) {
    case 'eq': return actual === expected;
    case 'ne': return actual !== expected;
    case 'gte': return Number(actual) >= Number(expected);
    case 'lte': return Number(actual) <= Number(expected);
    case 'gt': return Number(actual) > Number(expected);
    case 'lt': return Number(actual) < Number(expected);
    case 'exists': return actual !== undefined && actual !== null;
    case 'truthy': return !!actual;
    case 'includes':
      return Array.isArray(actual) ? actual.includes(expected) : String(actual).includes(expected);
    default: throw new Error(`unknown op ${op}`);
  }
}

const browser = await chromium.launch({
  headless: true,
  args: ['--no-sandbox', '--enable-unsafe-swiftshader', '--use-angle=swiftshader', '--ignore-gpu-blocklist'],
});
const page = await browser.newPage();
page.on('pageerror', (e) => console.log('[pageerror]', String(e).slice(0, 300)));

const readRender = () => page.evaluate(() => { try { return JSON.parse(window.xlqy_render()); } catch { return null; } });
const readState = () => page.evaluate(() => { try { return JSON.parse(window.xlqy_state()); } catch { return null; } });
async function value(get) {
  const dot = get.indexOf('.');
  const root = dot < 0 ? get : get.slice(0, dot);
  const path = dot < 0 ? '' : get.slice(dot + 1);
  const obj = root === 'render' ? await readRender() : await readState();
  return dig(obj, path);
}
// an expected value may be a literal, or {"$get": "state.char.gold"} to compare
// a rendered cell against the authoritative state value.
async function expected(v) {
  if (v && typeof v === 'object' && '$get' in v) return await value(v.$get);
  return v;
}

console.log(`▶ verifying ${URL}  (spec: ${specPath})`);
await page.goto(URL, { waitUntil: 'domcontentloaded' });

for (const step of spec.setup || []) {
  if (step.wait_ready) {
    let ok = false;
    for (let i = 0; i < 60 && !ok; i++) { ok = await page.evaluate(() => window.xlqy_ready === true).catch(() => false); if (!ok) await sleep(500); }
    console.log(`  setup: xlqy_ready=${ok}`);
  } else if ('sleep_ms' in step) {
    await sleep(step.sleep_ms);
  } else if (step.cmd) {
    await page.evaluate((c) => window.xlqy_cmd(c), step.cmd);
    console.log(`  setup: cmd "${step.cmd}"`);
  } else if (step.wait) {
    const t0 = Date.now(); const to = step.wait.timeout_ms || 10000; let last;
    while (Date.now() - t0 < to) { last = await value(step.wait.get); if (cmp(last, step.wait.op, step.wait.value)) break; await sleep(300); }
    console.log(`  setup: waited ${step.wait.get} ${step.wait.op} ${JSON.stringify(step.wait.value ?? '')} → ${JSON.stringify(last)}`);
  }
}

let pass = 0, fail = 0;
console.log('\n── assertions ──');
for (const a of spec.assert) {
  let actual, exp, ok;
  try { actual = await value(a.get); exp = await expected(a.value); ok = cmp(actual, a.op, exp); }
  catch (e) { actual = `ERR ${e.message}`; ok = false; }
  const expStr = a.value && typeof a.value === 'object' && '$get' in a.value ? `${a.value.$get}=${JSON.stringify(exp)}` : JSON.stringify(exp);
  console.log(`${ok ? '✓' : '✗'} ${a.desc || a.get}  ·  ${a.get} ${a.op} ${a.value === undefined ? '' : expStr}  ·  actual=${JSON.stringify(actual)}`);
  ok ? pass++ : fail++;
}
console.log(`\n${fail === 0 ? '✅ PASS' : '❌ FAIL'}  ${pass}/${pass + fail} assertions`);
await browser.close();
process.exit(fail === 0 ? 0 : 1);
