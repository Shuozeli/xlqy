import { mkdir, writeFile } from 'node:fs/promises';
import { resolve } from 'node:path';
import { chromium } from 'playwright';

const clientUrl = new URL(process.env.XLQY_REVIEW_URL ?? 'http://127.0.0.1:8894/');
const serverBase = (process.env.XLQY_SERVER_BASE ?? 'http://127.0.0.1:7003').replace(/\/$/, '');
const outputDir = resolve(process.env.XLQY_REVIEW_OUTPUT ?? 'artifacts/timeline-review/latest');
const action = process.env.XLQY_TIMELINE_ACTION ?? 'cast 道家/符术/001';
const stepMs = Number.parseInt(process.env.XLQY_TIMELINE_STEP_MS ?? '', 10);
const durationMs = Number.parseInt(process.env.XLQY_TIMELINE_DURATION_MS ?? '', 10);
const deltas = Number.isFinite(stepMs) && stepMs > 0 && Number.isFinite(durationMs) && durationMs >= 0
  ? [0, ...Array.from({ length: Math.floor(durationMs / stepMs) }, () => stepMs)]
  : (process.env.XLQY_TIMELINE_DELTAS ?? '0,80,80,80,120,160,240')
    .split(',')
    .map((value) => Number.parseInt(value, 10))
    .filter((value) => Number.isFinite(value) && value >= 0);
const imageFormat = 'png';
const imageExtension = 'png';
const captureMode = ['canvas', 'cdp'].includes(process.env.XLQY_TIMELINE_CAPTURE)
  ? process.env.XLQY_TIMELINE_CAPTURE
  : 'page';
const viewport = {
  width: Number.parseInt(process.env.XLQY_TIMELINE_WIDTH ?? '1280', 10),
  height: Number.parseInt(process.env.XLQY_TIMELINE_HEIGHT ?? '800', 10),
};

const escapeHtml = (value) => String(value)
  .replaceAll('&', '&amp;')
  .replaceAll('<', '&lt;')
  .replaceAll('>', '&gt;')
  .replaceAll('"', '&quot;');

await mkdir(outputDir, { recursive: true });
const browser = await chromium.launch({
  headless: true,
  args: ['--no-sandbox', '--enable-unsafe-swiftshader', '--use-angle=swiftshader'],
});
const page = await browser.newPage({ viewport });
const cdp = captureMode === 'cdp' ? await page.context().newCDPSession(page) : null;
const errors = [];
page.on('console', (message) => {
  if (message.type() === 'error') errors.push(message.text());
});
page.on('pageerror', (error) => errors.push(`pageerror: ${error}`));

const serverCommand = async (command, milliseconds = 0) => {
  const suffix = command === 'advance' ? `/advance/${milliseconds}` : `/${command}`;
  const response = await fetch(`${serverBase}/debug/simulation${suffix}`, { method: 'POST' });
  if (!response.ok) throw new Error(`server clock ${command} failed: ${response.status} ${await response.text()}`);
};
const clientCommand = (command, milliseconds = 0) => page.evaluate(
  ({ command: name, milliseconds: delta }) => window.xlqy_time?.(name, delta),
  { command, milliseconds },
);
const renderedFrames = () => page.evaluate(() => new Promise((resolveFrame) => {
  requestAnimationFrame(() => requestAnimationFrame(resolveFrame));
}));
const controlBoth = async (command, milliseconds = 0) => {
  await serverCommand(command, milliseconds);
  await clientCommand(command, milliseconds);
  await renderedFrames();
};
const renderState = () => page.evaluate(() => JSON.parse(window.xlqy_render()));
const gameState = () => page.evaluate(() => JSON.parse(window.xlqy_state()));

clientUrl.searchParams.set('debug-simulation', '1');
clientUrl.searchParams.set('timeline-review', String(Date.now()));
await page.goto(clientUrl.toString(), { waitUntil: 'domcontentloaded', timeout: 60_000 });
await page.waitForFunction(() => window.xlqy_ready === true, null, { timeout: 90_000 });
await page.waitForFunction(() => {
  try { return JSON.parse(window.xlqy_render()).frame_rendered === true; }
  catch { return false; }
}, null, { timeout: 90_000 });
await page.waitForFunction(
  () => document.getElementById('boot') === null,
  null,
  { timeout: 15_000 },
);

const frames = [];
let logicalMs = 0;
try {
  await controlBoth('pause');
  await page.evaluate((value) => window.xlqy_cmd(value), action);
  await renderedFrames();

  for (const delta of deltas) {
    if (delta > 0) {
      await controlBoth('advance', delta);
      logicalMs += delta;
    }
    const file = `frame-${String(logicalMs).padStart(5, '0')}ms.${imageExtension}`;
    const render = await renderState();
    const state = await gameState();
    const outputPath = resolve(outputDir, file);
    if (captureMode === 'canvas') {
      const dataUrl = await page.evaluate(({ format, quality }) => {
        const canvas = document.querySelector('#game');
        if (!(canvas instanceof HTMLCanvasElement)) throw new Error('game canvas not found');
        return canvas.toDataURL(`image/${format}`, quality);
      }, { format: imageFormat });
      await writeFile(outputPath, Buffer.from(dataUrl.slice(dataUrl.indexOf(',') + 1), 'base64'));
    } else if (captureMode === 'cdp') {
      const capture = await cdp.send('Page.captureScreenshot', {
        format: imageFormat,
        fromSurface: true,
        captureBeyondViewport: false,
        optimizeForSpeed: true,
      });
      await writeFile(outputPath, Buffer.from(capture.data, 'base64'));
    } else {
      await page.screenshot({
        path: outputPath,
        fullPage: false,
        type: imageFormat,
      });
    }
    frames.push({
      logicalMs,
      file,
      timeline: render.timeline ?? null,
      player: render.player ?? null,
      vfxActive: render.vfx_active ?? null,
      character: state.char ? {
        x: state.char.x,
        y: state.char.y,
        life: state.char.life,
        mana: state.char.mana,
      } : null,
    });
  }
} finally {
  await controlBoth('resume').catch((error) => errors.push(`resume: ${error}`));
  await browser.close();
}

const cards = frames.map((frame) => `<article>
  <h2>t=${frame.logicalMs} ms</h2>
  <p>VFX=${escapeHtml(frame.vfxActive)} · paused=${escapeHtml(frame.timeline?.paused)}</p>
  <img src="${escapeHtml(frame.file)}" alt="t=${frame.logicalMs} ms">
</article>`).join('\n');
const generatedAt = new Date().toISOString();
const baseSeconds = frames[0]?.timeline?.seconds;
const clockInvariant = frames.length === deltas.length
  && typeof baseSeconds === 'number'
  && frames.every((frame) => frame.timeline?.paused === true
    && Math.abs((frame.timeline.seconds - baseSeconds) * 1000 - frame.logicalMs) < 1);
const html = `<!doctype html><html lang="zh-CN"><meta charset="utf-8">
<title>XLQY 逻辑时间连续截图</title><style>
body{margin:24px;background:#11151b;color:#e9edf5;font:14px/1.5 system-ui,sans-serif}
h1{margin:0 0 4px}.meta{color:#9ba7b8;margin:0 0 20px}main{display:grid;grid-template-columns:repeat(2,minmax(0,1fr));gap:18px}
article{padding:12px;border:1px solid #303845;border-radius:10px;background:#181e27}h2{margin:0;font-size:17px}p{margin:2px 0 10px;color:#9ba7b8}img{display:block;width:100%;background:#000}
</style><h1>XLQY 逻辑时间连续截图</h1>
<p class="meta">${escapeHtml(generatedAt)} · action=${escapeHtml(action)}</p><main>${cards}</main></html>`;
await writeFile(resolve(outputDir, 'index.html'), html);
await writeFile(resolve(outputDir, 'report.json'), `${JSON.stringify({
  generatedAt,
  clientUrl: clientUrl.toString(),
  serverBase,
  action,
  frames,
  clockInvariant,
  errors: [...new Set(errors)],
}, null, 2)}\n`);
console.log(`timeline report: ${resolve(outputDir, 'index.html')} (${frames.length} frames)`);
if (!clockInvariant || errors.length > 0) process.exitCode = 2;
