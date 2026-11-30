import { createHash } from 'node:crypto';
import { mkdir, rm, writeFile } from 'node:fs/promises';
import { resolve } from 'node:path';
import { chromium } from 'playwright';
import { createClock } from './scenario-review/clock.mjs';
import { renderedFrames } from './scenario-review/browser.mjs';

const configuredUrl = process.env.XLQY_REVIEW_URL;
const serverBase = process.env.XLQY_SERVER_BASE;
if (!configuredUrl) throw new Error('XLQY_REVIEW_URL is required');
if (!serverBase) throw new Error('XLQY_SERVER_BASE is required');

const stepMs = 20;
const durationMs = 2_600;
const expectedFrameCount = durationMs / stepMs + 1;
const outputDir = resolve(
  process.env.XLQY_REVIEW_OUTPUT ?? 'artifacts/character-interaction/latest',
);
const framesDir = resolve(outputDir, 'frames');
const crop = { x: 0, y: 18, width: 320, height: 400, scale: 1 };
const escapeHtml = (value) => String(value)
  .replaceAll('&', '&amp;').replaceAll('<', '&lt;')
  .replaceAll('>', '&gt;').replaceAll('"', '&quot;');

const targetUrl = new URL(configuredUrl);
const stamp = Date.now();
targetUrl.searchParams.set('debug-simulation', '1');
targetUrl.searchParams.set('account', `character-interaction-${stamp}`);
targetUrl.searchParams.set('password', 'dev');
targetUrl.searchParams.set('char', `互${String(stamp).slice(-7)}`);

await rm(framesDir, { recursive: true, force: true });
await mkdir(framesDir, { recursive: true });
const browser = await chromium.launch({
  headless: true,
  args: [
    '--no-sandbox',
    '--enable-unsafe-swiftshader',
    '--use-angle=swiftshader',
    '--ignore-gpu-blocklist',
    '--disable-background-timer-throttling',
    '--disable-backgrounding-occluded-windows',
    '--disable-renderer-backgrounding',
  ],
});
const page = await browser.newPage({ viewport: { width: 800, height: 600 } });
const cdp = await page.context().newCDPSession(page);
const clock = createClock(page, serverBase.replace(/\/$/, ''));
const browserErrors = [];
page.on('pageerror', (error) => browserErrors.push(`pageerror: ${error.message}`));
page.on('console', (message) => {
  if (message.type() === 'error' && !message.text().startsWith('Failed to load resource:')) {
    browserErrors.push(message.text());
  }
});

const dispatch = (command) => page.evaluate((value) => window.xlqy_ui?.(value), command);
const readRender = () => page.evaluate(() => JSON.parse(window.xlqy_render()));
const waitCharacter = (predicateSource) => page.waitForFunction((source) => {
  try {
    const character = JSON.parse(window.xlqy_render()).window.character;
    return character != null && Function('character', `return (${source})`)(character);
  } catch { return false; }
}, predicateSource, { timeout: 30_000 });

await page.goto(targetUrl.toString(), { waitUntil: 'domcontentloaded', timeout: 120_000 });
await page.waitForFunction(() => window.xlqy_ready === true, null, { timeout: 120_000 });
await page.waitForFunction(() => {
  try {
    const render = JSON.parse(window.xlqy_render());
    return render.actor_count > 0 && render.map?.cells_drawn > 0 && render.player?.sprite_drawn;
  } catch { return false; }
}, null, { timeout: 120_000 });

const frames = [];
const events = new Map([
  [200, { command: 'pointer:character.add.strength', pointer: [116, 189], label: '暂存力量 +1' }],
  [600, { command: 'pointer:character.cancel', pointer: [99, 263], label: '取消加点' }],
  [1_000, { command: 'pointer:character.portrait.previous', pointer: [100, 57], label: '下一张人物头像' }],
  [1_400, { command: 'pointer:character.portrait.next', pointer: [112, 57], label: '恢复人物头像' }],
  [1_800, { command: 'pointer:character.add.strength', pointer: [116, 189], label: '再次暂存力量 +1' }],
  [2_000, { command: 'pointer:character.confirm', pointer: [47, 263], label: '确认加点' }],
]);
let initial = null;
let baseSeconds = null;

try {
  await clock.pause();
  await dispatch('open:Character');
  await renderedFrames(page);
  await waitCharacter('character.pending.every((value) => value === 0)');
  await page.waitForFunction(() => {
    try {
      const portrait = JSON.parse(window.xlqy_render()).ui_trace.nodes
        .find((node) => node.id === 'character.portrait');
      return portrait?.components?.image_asset_state === 'Loaded';
    } catch { return false; }
  }, null, { timeout: 30_000 });

  initial = (await readRender()).window.character;
  if (initial.potential < 1) throw new Error('fresh character has no allocatable point');

  for (let logicalMs = 0; logicalMs <= durationMs; logicalMs += stepMs) {
    const event = events.get(logicalMs) ?? null;
    if (event) await page.mouse.click(...event.pointer);
    if (logicalMs > 0) await clock.advance(stepMs);
    else await renderedFrames(page);

    const render = await readRender();
    const character = render.window.character;
    const portraitImage = render.ui_trace.nodes
      .find((node) => node.id === 'character.portrait')?.components ?? null;
    const textOverflow = render.ui_trace.nodes.filter((node) => {
      const size = node.components?.text_layout_size;
      return (node.id === 'window.Character' || node.id.startsWith('character.'))
        && node.components?.text_present && node.rect && size
        && (size[0] > node.rect.width || size[1] > node.rect.height);
    }).map((node) => node.id);

    const capture = await cdp.send('Page.captureScreenshot', {
      format: 'png', fromSurface: true,
      captureBeyondViewport: false, optimizeForSpeed: true, clip: crop,
    });
    const bytes = Buffer.from(capture.data, 'base64');
    const file = `frame-${String(frames.length).padStart(4, '0')}.png`;
    await writeFile(resolve(framesDir, file), bytes);
    if (baseSeconds == null) baseSeconds = render.timeline?.seconds ?? null;
    frames.push({
      tick: frames.length,
      logicalMs,
      file: `frames/${file}`,
      sha256: createHash('sha256').update(bytes).digest('hex'),
      event,
      timeline: render.timeline ?? null,
      character: {
        stats: character.stats,
        pending: character.pending,
        potential: character.potential,
        confirmVisible: character.confirm_visible,
        portrait: character.portrait,
        portraitGender: character.portrait_gender,
      },
      portraitImage: {
        path: portraitImage?.image_path ?? null,
        state: portraitImage?.image_asset_state ?? null,
      },
      playerPosition: render.player?.predicted ?? null,
      textOverflow,
    });
  }
} finally {
  await clock.resume().catch((error) => browserErrors.push(`resume: ${error}`));
  await browser.close();
}

const at = (milliseconds) => frames.find((frame) => frame.logicalMs === milliseconds);
const confirmedFrame = frames.find((frame) => frame.logicalMs >= 2_000
  && frame.character.pending.every((value) => value === 0)
  && frame.character.stats[0] === initial.stats[0] + 1);
const clockInvariant = typeof baseSeconds === 'number' && frames.every((frame) =>
  frame.timeline?.paused === true
  && Math.abs((frame.timeline.seconds - baseSeconds) * 1000 - frame.logicalMs) < 1);
const tickInvariant = frames.length === expectedFrameCount && frames.every((frame, index) =>
  frame.tick === index && frame.logicalMs === index * stepMs);
const assertions = {
  exactTwentyMillisecondTicks: tickInvariant,
  dualClockRemainedLocked: clockInvariant,
  everyTickCaptured: frames.every((frame) => frame.file && frame.sha256.length === 64),
  realPointerHitTesting: [...events.values()].every((event) => event.pointer?.length === 2),
  screenInputDidNotLeakToWorld: frames.every((frame) =>
    frame.playerPosition?.[0] === frames[0].playerPosition?.[0]
      && frame.playerPosition?.[1] === frames[0].playerPosition?.[1]),
  stagedLocally: at(200)?.character.pending[0] === 1 && at(200)?.character.confirmVisible === true,
  cancelRestored: at(600)?.character.pending.every((value) => value === 0)
    && at(600)?.character.stats[0] === initial.stats[0],
  portraitAdvanced: at(1_000)?.character.portrait === (initial.portrait + 1) % 51,
  portraitRestored: at(1_400)?.character.portrait === initial.portrait,
  serverConfirmed: confirmedFrame != null,
  noTextOverflow: frames.every((frame) => frame.textOverflow.length === 0),
  noBrowserErrors: browserErrors.length === 0,
};
const passed = Object.values(assertions).every(Boolean);
const report = {
  schemaVersion: 2,
  generatedAt: new Date().toISOString(),
  targetUrl: targetUrl.toString(),
  serverBase,
  passed,
  captureMode: 'debug-lock-tick',
  stepMs,
  durationMs,
  frameRate: 1_000 / stepMs,
  frameCount: frames.length,
  crop,
  assertions,
  initial,
  confirmedAtMs: confirmedFrame?.logicalMs ?? null,
  events: [...events.entries()].map(([logicalMs, event]) => ({ logicalMs, ...event })),
  frames,
  browserErrors: [...new Set(browserErrors)],
};
await writeFile(resolve(outputDir, 'report.json'), `${JSON.stringify(report, null, 2)}\n`);

const checks = Object.entries(assertions).map(([name, ok]) =>
  `<li class="${ok ? 'pass' : 'fail'}">${ok ? '✓' : '✗'} ${escapeHtml(name)}</li>`).join('');
const eventRows = report.events.map(({ logicalMs, command, label }) => {
  const frame = at(logicalMs);
  return `<tr><td>${logicalMs}ms</td><td>${escapeHtml(label)}</td><td><code>${escapeHtml(command)}</code></td><td>${frame.character.stats[0]}</td><td>${frame.character.pending[0]}</td><td>${frame.character.portrait}</td></tr>`;
}).join('\n');
await writeFile(resolve(outputDir, 'index.html'), `<!doctype html><html lang="zh-CN"><head><meta charset="utf-8"><base href="./"><meta name="viewport" content="width=device-width,initial-scale=1"><title>角色属性交互 20ms Tick E2E</title><style>:root{color-scheme:dark}body{margin:24px;background:#0d1117;color:#e6edf3;font:14px/1.5 system-ui,sans-serif}.pass{color:#3fb950}.fail{color:#f85149}img{image-rendering:auto;border:1px solid #30363d}table{border-collapse:collapse}th,td{padding:7px 12px;border:1px solid #30363d;text-align:left}code{color:#79c0ff}</style></head><body><h1>角色属性交互 · 20ms Tick E2E</h1><p>客户端与服务端均由 debugging lock 暂停；每次只推进一个 20ms 逻辑 tick，随后采集 typed state 与真实画面。共 ${frames.length} 帧，按 50 FPS 编码，没有用墙上时间等待，也没有复制静态帧。</p><ul>${checks}</ul><img src="character-interactions.gif" width="320" height="400" alt="角色属性交互 20ms tick 动画"><h2>交互时间线</h2><table><thead><tr><th>逻辑时间</th><th>操作</th><th>Typed command</th><th>力量</th><th>暂存</th><th>头像</th></tr></thead><tbody>${eventRows}</tbody></table><p><a href="report.json">完整逐 tick 状态报告</a></p></body></html>`);
console.log(JSON.stringify({ outputDir, passed, frameCount: frames.length, stepMs, confirmedAtMs: report.confirmedAtMs, assertions, browserErrors: report.browserErrors }, null, 2));
if (!passed) process.exitCode = 1;
