import { createHash } from 'node:crypto';
import { mkdir, rm, writeFile } from 'node:fs/promises';
import { resolve } from 'node:path';
import { createClock } from '../scenario-review/clock.mjs';
import { launchScenarioPage, readRender, reloadScenarioPage, renderedFrames, sendConsoleCommand } from '../scenario-review/browser.mjs';
import { selectHudCases } from './catalog.mjs';

const reviewUrl = process.env.XLQY_REVIEW_URL;
const serverBase = process.env.XLQY_SERVER_BASE;
if (!reviewUrl) throw new Error('XLQY_REVIEW_URL is required');
if (!serverBase) throw new Error('XLQY_SERVER_BASE is required');
const outputDir = resolve(process.env.XLQY_REVIEW_OUTPUT ?? 'artifacts/hud-timeline/latest');
const stepMs = 20;
const cases = selectHudCases(process.env.XLQY_HUD_CASES);
if (cases.length === 0) throw new Error('XLQY_HUD_CASES selected no known HUD case');
// A pointer event may name its target instead of fixed coordinates: `target`
// is a ui_trace node id (its rect centre), `entity` an actor name resolved from
// the typed render (a point on its body, as the Pwright harnesses use). Both
// resolve against the frame the event fires on, so layout and spawn changes do
// not silently turn a click into a miss.
async function resolvePointer(page, event) {
  if (event.target == null && event.entity == null) return { x: event.x, y: event.y };
  const render = await readRender(page);
  if (event.target != null) {
    const node = render.ui_trace?.nodes?.find((candidate) => candidate.id === event.target);
    if (!node?.rect) throw new Error(`pointer target ${event.target} is not in the ui_trace`);
    return {
      x: Math.round((node.rect.x + node.rect.width / 2) / 100),
      y: Math.round((node.rect.y + node.rect.height / 2) / 100),
    };
  }
  const actor = render.entities?.find((candidate) => candidate.name === event.entity);
  if (!actor) {
    const seen = (render.entities ?? []).map((candidate) => candidate.name).join(',');
    throw new Error(`pointer entity ${event.entity} is not visible (seen: ${seen})`);
  }
  return { x: 400 + actor.screen_x, y: 300 + actor.screen_y - (event.lift ?? 24) };
}

// A placed node's drawn rect back in its source layout (`placement`:
// plane = layout * factor + offset, factor in millionths, offset in centipixels).
export function sourceLayoutNode(node) {
  const placement = node.components?.placement;
  if (!placement || !node.rect) return node;
  const factor = placement.factor_micro / 1_000_000;
  const rect = {
    x: Math.round((node.rect.x - placement.offset_x) / factor),
    y: Math.round((node.rect.y - placement.offset_y) / factor),
    width: Math.round(node.rect.width / factor),
    height: Math.round(node.rect.height / factor),
  };
  return { ...node, rect, drawnRect: node.rect };
}

const escapeHtml = (value) => String(value).replaceAll('&', '&amp;').replaceAll('<', '&lt;')
  .replaceAll('>', '&gt;').replaceAll('"', '&quot;');

await rm(outputDir, { recursive: true, force: true });
await mkdir(outputDir, { recursive: true });
const results = [];

for (const spec of cases) {
  const caseDir = resolve(outputDir, spec.id);
  const frameDir = resolve(caseDir, 'frames');
  await mkdir(frameDir, { recursive: true });
  const { browser, page, cdp, errors, url } = await launchScenarioPage(reviewUrl, `hud-${spec.id}`);
  const clock = createClock(page, serverBase.replace(/\/$/, ''));
  const frames = [];
  const eventByTime = new Map(spec.events.map((entry) => [entry.logicalMs, entry]));
  let baseSeconds = null;
  try {
    if (spec.previewActor) {
      // The debug actor preview is a WebSocket round trip that lands with the
      // next world snapshot, so it is placed before the clock pauses and
      // re-sent until the actor is visible (as boss-candidate-gallery.mjs does).
      let arrived = false;
      for (let attempt = 1; attempt <= 8 && !arrived; attempt += 1) {
        await sendConsoleCommand(page, `previewactor ${spec.previewActor.template}`);
        await renderedFrames(page);
        arrived = await page.waitForFunction((name) => (JSON.parse(window.xlqy_render()).entities ?? [])
          .some((entity) => entity.name === name), spec.previewActor.name, { timeout: 750 })
          .then(() => true, () => false);
      }
      if (!arrived) throw new Error(`preview actor ${spec.previewActor.name} never arrived`);
    }
    await clock.pause();
    if (spec.resetSystemOptions) {
      // 系统设置 persists in the static origin's localStorage, which every
      // harness on this origin shares (aff002bb7): start from the defaults.
      await page.evaluate(() => localStorage.removeItem('xlqy.options'));
      await reloadScenarioPage(page);
      await clock.pauseClient();
    }
    if (spec.fullscreenStandIn) {
      // Since 68dced2d2 (POST-04) 全屏 asks the page Fullscreen API, which an
      // automation browser refuses; the same in-page stand-in system-pwright.py
      // uses keeps the typed Fullscreen/Windowed state testable.
      await page.evaluate(() => {
        let element = null;
        const fire = () => document.dispatchEvent(new Event('fullscreenchange'));
        Object.defineProperty(Document.prototype, 'fullscreenElement', {
          configurable: true, get() { return element; },
        });
        Element.prototype.requestFullscreen = function requestFullscreen() {
          element = this; setTimeout(fire, 0); return Promise.resolve();
        };
        Document.prototype.exitFullscreen = function exitFullscreen() {
          if (!element) return Promise.reject(new TypeError('not fullscreen'));
          element = null; setTimeout(fire, 0); return Promise.resolve();
        };
      });
    }
    if (spec.windowId) {
      await page.evaluate((windowId) => window.xlqy_ui(`open:${windowId}`), spec.windowId);
    }
    await renderedFrames(page);
    for (let logicalMs = 0; logicalMs <= spec.durationMs; logicalMs += stepMs) {
      const event = eventByTime.get(logicalMs) ?? null;
      if (event) {
        if (event.driver === 'console') await sendConsoleCommand(page, event.command);
        else if (event.driver === 'reload') {
          await page.evaluate(() => window.xlqy_disconnect());
          await page.waitForTimeout(100);
          await reloadScenarioPage(page);
          await clock.pauseClient();
        }
        else if (event.driver === 'key') {
          await page.keyboard.press(event.key);
        }
        else if (event.driver === 'pointer') {
          const point = await resolvePointer(page, event);
          if (event.gesture === 'wheel') {
            await page.mouse.move(event.x, event.y);
            await page.mouse.wheel(event.deltaX ?? 0, event.deltaY ?? 0);
          } else if (event.gesture === 'drag') {
            await page.mouse.move(event.from.x, event.from.y);
            await renderedFrames(page);
            await page.mouse.down();
            await renderedFrames(page);
            const steps = event.steps ?? 8;
            for (let step = 1; step <= steps; step += 1) {
              const ratio = step / steps;
              await page.mouse.move(
                event.from.x + (event.to.x - event.from.x) * ratio,
                event.from.y + (event.to.y - event.from.y) * ratio,
              );
              await renderedFrames(page);
            }
            await page.mouse.up();
            await renderedFrames(page);
          } else if (event.gesture === 'click') {
            await page.mouse.click(point.x, point.y, { button: event.button ?? 'left' });
          } else if (event.gesture === 'move') {
            await page.mouse.move(point.x, point.y);
          } else if (event.gesture === 'down') {
            await page.mouse.move(point.x, point.y);
            await page.mouse.down();
          } else if (event.gesture === 'up') {
            await page.mouse.move(point.x, point.y);
            await page.mouse.up();
          } else {
            throw new Error(`unknown pointer gesture: ${event.gesture}`);
          }
        }
        else await page.evaluate((command) => window.xlqy_ui(command), event.command);
      }
      if (logicalMs > 0) await clock.advance(stepMs);
      else await renderedFrames(page);
      const render = await readRender(page);
      const ui = await page.evaluate(() => JSON.parse(window.xlqy_ui_state()));
      if (baseSeconds == null) baseSeconds = render.timeline?.seconds ?? null;
      // Assertions read the source layout (界面缩放 decision 37); pointers
      // above use the drawn rects of the live trace.
      const nodes = (render.ui_trace?.nodes ?? []).filter((node) =>
        spec.prefixes.some((prefix) => node.id === prefix || node.id.startsWith(prefix)))
        .map(sourceLayoutNode);
      const textOverflow = nodes.filter((node) => {
        const size = node.components?.text_layout_size;
        return node.visible && node.components?.text_present && node.rect && size
          && (size[0] > node.rect.width || size[1] > node.rect.height);
      }).map((node) => node.id);
      const capture = await cdp.send('Page.captureScreenshot', {
        format: 'png', fromSurface: true, captureBeyondViewport: false,
        optimizeForSpeed: true, clip: { x: 0, y: 0, width: 800, height: 600, scale: 1 },
      });
      const bytes = Buffer.from(capture.data, 'base64');
      const file = `frame-${String(frames.length).padStart(4, '0')}.png`;
      await writeFile(resolve(frameDir, file), bytes);
      frames.push({
        tick: frames.length, logicalMs, file: `frames/${file}`,
        sha256: createHash('sha256').update(bytes).digest('hex'), event,
        timeline: render.timeline, render, ui, nodes, textOverflow,
      });
    }
  } catch (error) {
    errors.push(`harness: ${error.stack ?? error}`);
  } finally {
    await clock.resume().catch((error) => errors.push(`resume: ${error}`));
    await browser.close();
  }

  const at = (logicalMs) => frames.find((frame) => frame.logicalMs === logicalMs);
  const windowState = (frame, windowId) => frame?.ui.windows.find((window) => window.id === windowId);
  const first = at(0);
  const ids = new Set(first?.nodes.map((node) => node.id) ?? []);
  // A scenario may intentionally open a child window after tick zero. Require
  // every declared node to become visible during its deterministic lifecycle,
  // rather than incorrectly requiring future UI at the initial frame.
  const requiredVisible = spec.requiredIds.every((id) => frames.some((frame) =>
    frame.nodes.some((node) => node.id === id && node.visible
      && node.rect.width > 0 && node.rect.height > 0)));
  const placeholder = first?.nodes.some((node) => node.components?.text_value?.includes('尚无服务端 typed state')) ?? false;
  const clockResetAtMs = spec.clockResetAtMs ?? [];
  const clockSegments = [0, ...clockResetAtMs].map((start, index, starts) => ({
    start,
    end: starts[index + 1] ?? spec.durationMs + stepMs,
  }));
  const clocksLocked = clockSegments.every(({ start, end }) => {
    const segment = frames.filter((frame) => frame.logicalMs >= start && frame.logicalMs < end);
    const anchor = segment[0];
    return typeof anchor?.timeline?.seconds === 'number' && segment.every((frame) =>
      frame.timeline?.paused === true
      && Math.abs((frame.timeline.seconds - anchor.timeline.seconds) * 1_000
        - (frame.logicalMs - anchor.logicalMs)) < 1);
  });
  const commonAssertions = {
    exactTwentyMillisecondTicks: frames.length === spec.durationMs / stepMs + 1
      && frames.every((frame, index) => frame.tick === index && frame.logicalMs === index * stepMs),
    dualClockRemainedLocked: typeof baseSeconds === 'number' && clocksLocked,
    everyTickCaptured: frames.every((frame) => frame.sha256?.length === 64),
    windowRemainedOpen: !spec.windowId
      || frames.every((frame) => windowState(frame, spec.windowId)?.open === true),
    requiredStructureVisible: requiredVisible,
    noDisabledPlaceholder: !placeholder,
    noTextOverflow: frames.every((frame) => frame.textOverflow.length === 0),
    noBrowserErrors: errors.length === 0,
  };
  const scenarioAssertions = first
    ? spec.assert({ at, initial: first, windowState, ids })
    : { scenarioCapturedInitialFrame: false };
  const assertions = {
    ...commonAssertions,
    ...scenarioAssertions,
  };
  const passed = Object.values(assertions).every(Boolean);
  const compactFrames = frames.map((frame) => ({
    tick: frame.tick, logicalMs: frame.logicalMs, file: frame.file, sha256: frame.sha256,
    event: frame.event, timeline: frame.timeline, ui: frame.ui,
    window: frame.render.window, player: frame.render.player, textOverflow: frame.textOverflow,
    hudContract: frame.render.ui_contract_diffs?.hud ?? null,
    nodes: frame.nodes.map((node) => ({ id: node.id, kind: node.kind, visible: node.visible, rect: node.rect,
      text: node.components?.text_value ?? null, imageState: node.components?.image_asset_state ?? null,
      ...(process.env.XLQY_HUD_DEBUG === '1' ? { components: node.components } : {}) })),
    ...(process.env.XLQY_HUD_DEBUG === '1' ? { debugRender: frame.render } : {}),
  }));
  const report = { schemaVersion: 1, id: spec.id, title: spec.title, url, passed, stepMs,
    durationMs: spec.durationMs, frameRate: 50, frameCount: frames.length, assertions,
    requiredIds: spec.requiredIds, events: spec.events, errors: [...new Set(errors)], frames: compactFrames };
  await writeFile(resolve(caseDir, 'report.json'), `${JSON.stringify(report, null, 2)}\n`);
  results.push(report);
}

const summary = {
  schemaVersion: 1, generatedAt: new Date().toISOString(), stepMs, frameRate: 50,
  passed: results.every((result) => result.passed),
  cases: results.map(({ id, title, passed, frameCount, assertions, errors }) =>
    ({ id, title, passed, frameCount, assertions, errors })),
};
await writeFile(resolve(outputDir, 'summary.json'), `${JSON.stringify(summary, null, 2)}\n`);
const cards = results.map((result) => {
  const checks = Object.entries(result.assertions).map(([name, ok]) =>
    `<li class="${ok ? 'pass' : 'fail'}">${ok ? '✓' : '✗'} ${escapeHtml(name)}</li>`).join('');
  return `<article class="${result.passed ? 'pass-card' : 'fail-card'}"><header><h2>${escapeHtml(result.title)}</h2><strong class="result ${result.passed ? 'pass' : 'fail'}">${result.passed ? 'PASS' : 'FAIL'}</strong></header><img src="${result.id}/animation.gif" width="800" height="600" alt="${escapeHtml(result.title)} 20ms tick 动画"><details><summary>检查结果与 typed JSON · ${result.frameCount} 个 20ms tick</summary><ul>${checks}</ul><p><a href="${result.id}/report.json">打开逐 tick typed JSON</a></p></details></article>`;
}).join('\n');
await writeFile(resolve(outputDir, 'index.html'), `<!doctype html><html lang="zh-CN"><head><meta charset="utf-8"><base href="./"><meta name="viewport" content="width=device-width,initial-scale=1"><title>XLQY HUD 20ms Tick Matrix</title><style>:root{color-scheme:dark}body{margin:24px;background:#0d1117;color:#e6edf3;font:14px/1.45 system-ui,sans-serif}.grid{display:grid;grid-template-columns:minmax(0,800px);gap:24px}article{box-sizing:border-box;width:800px;max-width:100%;padding:14px;background:#161b22;border:1px solid #30363d;border-radius:8px}header{display:flex;align-items:center;justify-content:space-between;gap:16px}h2{margin:.25rem 0 .75rem}.result{font-size:16px}.pass{color:#3fb950}.fail{color:#f85149}.pass-card{border-color:#238636}.fail-card{border-color:#da3633}img{display:block;width:800px;max-width:100%;height:auto;image-rendering:pixelated;background:#000}details{margin-top:12px;padding-top:10px;border-top:1px solid #30363d}summary{cursor:pointer}a{color:#58a6ff}</style></head><body><h1>HUD 组件 · 20ms Debug-lock Matrix</h1><p>默认只展示 Mac mini 捕获的原生 800×600 画面；检查项和逐 tick typed JSON 按需展开。</p><div class="grid">${cards}</div></body></html>`);
console.log(JSON.stringify(summary, null, 2));
if (!summary.passed) process.exitCode = 1;
