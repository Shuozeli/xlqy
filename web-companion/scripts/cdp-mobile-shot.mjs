// Dev tooling: screenshot the dedicated CDP Chrome's page at a phone viewport
// (pwright has no viewport emulation yet). Loopback CDP only (~/AGENTS.md).
//   node scripts/cdp-mobile-shot.mjs <url substring> <out.png> [width] [height] [check expression]
// Sets Emulation.setDeviceMetricsOverride on the first page whose URL contains
// the substring, waits for layout, captures, then clears the override.
import { writeFileSync } from 'node:fs';

const [match, out, width = '375', height = '812', check] = process.argv.slice(2);
if (!match || !out) {
  console.error('usage: cdp-mobile-shot.mjs <url substring> <out.png> [width] [height]');
  process.exit(2);
}
const CDP = process.env.XLQY_CDP_URL ?? 'http://127.0.0.1:9223';
// CDP's own discovery endpoint (local dev tooling, never game data).
const targets = await (await fetch(`${CDP}/json/list`)).json();
const page = targets.find((target) => target.type === 'page' && target.url.includes(match));
if (!page) {
  console.error(`no page matching ${match}`);
  process.exit(1);
}
const socket = new WebSocket(page.webSocketDebuggerUrl);
let id = 0;
const pending = new Map();
socket.onmessage = (event) => {
  const message = JSON.parse(String(event.data));
  const waiter = pending.get(message.id);
  if (!waiter) return;
  pending.delete(message.id);
  if (message.error) waiter.reject(new Error(message.error.message));
  else waiter.resolve(message.result);
};
await new Promise((resolve, reject) => {
  socket.onopen = resolve;
  socket.onerror = reject;
});
const send = (method, params = {}) =>
  new Promise((resolve, reject) => {
    id += 1;
    pending.set(id, { resolve, reject });
    socket.send(JSON.stringify({ id, method, params }));
  });

await send('Emulation.setDeviceMetricsOverride', {
  width: Number(width),
  height: Number(height),
  deviceScaleFactor: 2,
  mobile: true,
});
await new Promise((resolve) => setTimeout(resolve, 900));
if (check) {
  // Layout check at the phone width (e.g. no horizontal page scroll).
  const result = await send('Runtime.evaluate', { expression: check, returnByValue: true });
  console.log(`[check] ${JSON.stringify(result.result.value)}`);
}
const shot = await send('Page.captureScreenshot', { format: 'png' });
writeFileSync(out, Buffer.from(shot.data, 'base64'));
await send('Emulation.clearDeviceMetricsOverride');
socket.close();
console.log(`[shot] ${out} (${width}x${height})`);
