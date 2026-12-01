// Shared plumbing of the mobile reviews (docs/mobile-redesign.md §6.7): one
// page over DevTools, either a fresh tab in a desktop Chrome emulating a
// Pixel 10a (browser tier) or the E2E app's WebView on a phone (device tier,
// XLQY_ANDROID_SERIAL), real taps at element centres, text entry, the check
// list and screenshots.
//
// Text entry: on a phone, a real tap on the field brings up the soft
// keyboard, ASCII goes through `adb shell input text`, other text (Chinese
// names) through DevTools insertion, and back closes the keyboard; in a
// desktop Chrome the field is focused by script and the text inserted.
// Device screenshots are the real screen (`adb screencap`): the WebView's
// own capture waits for a new compositor frame and can wait forever on a
// still screen.
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import path from 'node:path';
import { openAndroidApp } from './android.mjs';

export const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

/** One DevTools socket: `send(method, params, sessionId?)`. */
async function connect(url) {
  const ws = new WebSocket(url);
  await new Promise((resolve, reject) => { ws.onopen = resolve; ws.onerror = reject; });
  let nextId = 1;
  const pending = new Map();
  ws.onmessage = (event) => {
    const msg = JSON.parse(event.data);
    if (msg.id && pending.has(msg.id)) {
      const { resolve, reject } = pending.get(msg.id);
      pending.delete(msg.id);
      if (msg.error) reject(new Error(JSON.stringify(msg.error)));
      else resolve(msg.result);
    }
  };
  ws.onclose = () => {
    for (const { reject } of pending.values()) reject(new Error('DevTools socket closed'));
    pending.clear();
  };
  // A page that stops answering (a stalled renderer) fails the step instead of hanging the review.
  const send = (method, params = {}, sessionId) => new Promise((resolve, reject) => {
    if (ws.readyState !== WebSocket.OPEN) return reject(new Error('DevTools socket closed'));
    const id = nextId++;
    const timer = setTimeout(() => {
      pending.delete(id);
      reject(new Error(`DevTools ${method} got no answer in 20 s (the page stalled)`));
    }, 20_000);
    pending.set(id, {
      resolve: (v) => { clearTimeout(timer); resolve(v); },
      reject: (e) => { clearTimeout(timer); reject(e); },
    });
    ws.send(JSON.stringify({ id, method, params, sessionId }));
  });
  return { send, close: () => ws.close() };
}

/**
 * Open the page under test. Environment: XLQY_PAGE, XLQY_E2E_WS (set by
 * web-companion/test/e2e/facade/run.sh), XLQY_REVIEW_OUT, XLQY_CDP_URL,
 * XLQY_ANDROID_SERIAL, XLQY_ANDROID_PACKAGE.
 */
export async function openReview(defaultOut) {
  const PAGE = process.env.XLQY_PAGE;
  const WS = process.env.XLQY_E2E_WS;
  if (!PAGE || !WS) throw new Error('set XLQY_PAGE; run through web-companion/test/e2e/facade/run.sh');
  const OUT = process.env.XLQY_REVIEW_OUT || defaultOut;
  const CDP = (process.env.XLQY_CDP_URL || 'http://127.0.0.1:9223').replace(/\/$/, '');
  const ANDROID = process.env.XLQY_ANDROID_SERIAL;
  const ANDROID_PACKAGE = process.env.XLQY_ANDROID_PACKAGE || 'com.xlqy.mobile.v2e2e';
  mkdirSync(OUT, { recursive: true });

  let s;
  let device = null;
  let release;
  if (ANDROID) {
    device = await openAndroidApp({ serial: ANDROID, pkg: ANDROID_PACKAGE, ws: WS });
    const socket = await connect(device.pageSocket);
    s = (method, params) => socket.send(method, params);
    release = async () => { socket.close(); device.close(); };
  } else {
    const version = await (await fetch(`${CDP}/json/version`)).json();
    const socket = await connect(version.webSocketDebuggerUrl);
    const { browserContextId } = await socket.send('Target.createBrowserContext', { disposeOnDetach: true });
    const { targetId } = await socket.send('Target.createTarget', { url: 'about:blank', browserContextId });
    const { sessionId } = await socket.send('Target.attachToTarget', { targetId, flatten: true });
    s = (method, params) => socket.send(method, params, sessionId);
    release = async () => {
      try { await socket.send('Target.closeTarget', { targetId }); } catch {}
      try { await socket.send('Target.disposeBrowserContext', { browserContextId }); } catch {}
      socket.close();
    };
  }

  const evaluate = async (expression) => {
    const r = await s('Runtime.evaluate', { expression, awaitPromise: true, returnByValue: true });
    if (r.exceptionDetails) throw new Error(JSON.stringify(r.exceptionDetails).slice(0, 400));
    return r.result.value;
  };
  const until = async (expression, ms, what) => {
    const end = Date.now() + ms;
    while (Date.now() < end) {
      if (await evaluate(expression).catch(() => false)) return;
      await sleep(150);
    }
    throw new Error(`timed out: ${what}`);
  };
  const shot = async (name) => {
    if (device) {
      writeFileSync(path.join(OUT, `${name}.png`), device.screencap());
      return;
    }
    const { data } = await s('Page.captureScreenshot', { format: 'png' });
    writeFileSync(path.join(OUT, `${name}.png`), Buffer.from(data, 'base64'));
  };
  /** A real click (desktop) or touch (device) at a CSS point. */
  const tapPoint = async (x, y) => {
    if (device) {
      await device.tap(x, y);
    } else {
      for (const type of ['mousePressed', 'mouseReleased']) {
        await s('Input.dispatchMouseEvent', { type, x, y, button: 'left', clickCount: 1 });
      }
    }
    await sleep(250);
  };
  /** A real tap at the centre of the element, which must be on top there. */
  const tap = async (selector) => {
    const box = await evaluate(`(() => { const el = document.querySelector(${JSON.stringify(selector)}); if (!el) return null;
      const r = el.getBoundingClientRect(); return { x: r.left + r.width / 2, y: r.top + r.height / 2, w: r.width, h: r.height,
      top: document.elementFromPoint(r.left + r.width / 2, r.top + r.height / 2)?.closest(${JSON.stringify(selector)}) === el }; })()`);
    if (!box) throw new Error(`no element ${selector}`);
    if (!box.top) throw new Error(`${selector} is covered at its centre`);
    await tapPoint(box.x, box.y);
    return box;
  };
  /** Replace a field's text the way a player types it (see the header). */
  const typeInto = async (selector, text) => {
    const field = JSON.stringify(selector);
    if (device) {
      await tap(selector);
      await sleep(600);
    }
    const focused = await evaluate(`(() => { const el = document.querySelector(${field}); if (!el) return false;
      el.focus(); el.select(); return document.activeElement === el; })()`);
    if (!focused) throw new Error(`cannot focus ${selector}`);
    if (device && /^[A-Za-z0-9._@#-]+$/.test(text)) device.typeText(text);
    else await s('Input.insertText', { text });
    await sleep(300);
    if (device) await device.hideKeyboard();
    else await evaluate(`document.querySelector(${field}).blur()`);
    const value = await evaluate(`document.querySelector(${field})?.value ?? ''`);
    if (value !== text) throw new Error(`${selector} holds ${JSON.stringify(value.length > 6 ? `${value.slice(0, 3)}…` : value)} after typing`);
  };

  const checks = [];
  const check = (name, ok, detail = '') => {
    checks.push({ name, ok, detail });
    console.log(`${ok ? 'ok  ' : 'FAIL'} ${name}${detail ? ` — ${detail}` : ''}`);
  };
  /** Run one part; a throw is recorded (with a screenshot and the page's notices) and the review goes on. */
  const part = async (name, fn) => {
    try {
      await fn();
    } catch (error) {
      await shot(`failure-${name}`).catch(() => {});
      if (device) writeFileSync(path.join(OUT, `failure-${name}-logcat.txt`), device.logcat());
      const page = await evaluate(`[...document.querySelectorAll('[data-hud="art-error"], .toast, [role="status"]')].map((e) => e.textContent).join(' | ')`).catch(() => '');
      check(`${name} ran to the end`, false, `${error.message}${page ? ` — page: ${page}` : ''}`);
    }
  };
  /** rAF frame intervals over `ms` in the page (§6.7 gate: p90 <= 20 ms, < 2% over 33 ms). */
  const frames = async (ms) => {
    const t = await evaluate(`new Promise((resolve) => { const out = []; let last = 0; const end = performance.now() + ${ms};
      const step = (now) => { if (last) out.push(now - last); last = now; if (now < end) requestAnimationFrame(step); else resolve(out); };
      requestAnimationFrame(step); })`);
    const f = [...t].sort((a, b) => a - b);
    const total = t.reduce((a, b) => a + b, 0);
    return {
      fps: (1000 * t.length) / total, p50: f[Math.floor(0.5 * f.length)], p90: f[Math.floor(0.9 * f.length)],
      max: f[f.length - 1], over33: (100 * t.filter((x) => x > 33.4).length) / t.length,
    };
  };
  const frameGate = (name, st) => check(`${name}: frame p90 <= 20 ms and < 2% of frames over 33 ms`, st.p90 <= 20 && st.over33 < 2,
    `${st.fps.toFixed(0)} fps, p50 ${st.p50.toFixed(1)} ms, p90 ${st.p90.toFixed(1)} ms, max ${st.max.toFixed(0)} ms, ${st.over33.toFixed(2)}% over 33 ms`);

  /** Load the page (desktop) or wait for the app's (device) and calibrate touches. */
  const boot = async () => {
    await s('Page.enable');
    await s('Runtime.enable');
    if (device) {
      // The shell opened the page with ?ws-url= from the launch intent.
      await until('Boolean(window.xlqyPhone)', 30_000, 'page boot');
      const viewport = await evaluate('`${innerWidth}x${innerHeight} CSS at DPR ${devicePixelRatio}`');
      const map = await device.calibrate(evaluate);
      const fits = Math.abs(map.sx - map.sy) < 0.02 && Math.abs(map.ox) < 3 && Math.abs(map.oy) < 3;
      check('the WebView fills the screen (touches land where the page draws)', fits,
        `${viewport}, screen ${device.screen}, touch scale ${map.sx.toFixed(3)}/${map.sy.toFixed(3)}, offset ${map.ox.toFixed(1)},${map.oy.toFixed(1)}`);
    } else {
      await s('Emulation.setDeviceMetricsOverride', {
        width: 915, height: 412, deviceScaleFactor: 2.625, mobile: true,
        screenOrientation: { type: 'landscapePrimary', angle: 90 },
      });
      await s('Emulation.setTouchEmulationEnabled', { enabled: true, maxTouchPoints: 5 });
      await s('Page.navigate', { url: `${PAGE}/?ws-url=${encodeURIComponent(WS)}` });
      await until('Boolean(window.xlqyPhone)', 30_000, 'page boot');
    }
  };

  /**
   * Enter the world with a seeded resume-token account (XLQY_E2E_TOKENS, first
   * line), selecting `character` or creating it: no password is typed.
   */
  const enterSeeded = async (character) => {
    const tokens = process.env.XLQY_E2E_TOKENS;
    if (!tokens) throw new Error('run through web-companion/test/e2e/facade/run.sh');
    const [account, token] = readFileSync(tokens, 'utf8').split('\n')[0].trim().split(' ');
    const stored = `xlqy-login-v1\n${account}\n${character}\n${token}`;
    await evaluate(`window.xlqyPhone.act((f) => { if (!f.restore_login(${JSON.stringify(stored)})) throw new Error('restore_login'); })`);
    const end = Date.now() + 30_000;
    for (;;) {
      const screen = await evaluate('window.xlqyPhone.snapshot.view.screen');
      if (screen === 4 && (await evaluate('Boolean(window.xlqyPhone.snapshot.scene)'))) break;
      if (screen === 2) {
        await evaluate(`(() => { const d = window.xlqyPhone; const i = d.snapshot.view.characters.findIndex((c) => c.name === ${JSON.stringify(character)});
          d.act((f) => { if (i >= 0) { f.select_character(i); f.enter_game(); } else f.open_character_create(); }); })()`);
      } else if (screen === 5) {
        await evaluate(`window.xlqyPhone.act((f) => { f.edit_character_name(${JSON.stringify(character)}); f.choose_profession(0); f.choose_gender(0); f.submit_character_create(); })`);
      }
      if (Date.now() > end) {
        const why = await evaluate('(() => { const d = window.xlqyPhone; const v = d.snapshot.view; return { screen: v.screen, status: v.status, connected: d.snapshot.connected }; })()');
        throw new Error(`did not enter the world: ${JSON.stringify(why)} (is the page origin in the server's XLQY_WEB_ORIGINS?)`);
      }
      await sleep(300);
    }
    await until('Boolean(window.__xlqy) && window.__xlqy.stats().counters.instances > 0', 30_000, 'first frame');
  };

  /** Write checks.txt, close the page, and exit non-zero on any failure. */
  const finish = async () => {
    writeFileSync(path.join(OUT, 'checks.txt'), checks.map((c) => `${c.ok ? 'ok  ' : 'FAIL'} ${c.name} ${c.detail}`).join('\n') + '\n');
    await release().catch(() => {});
    const failed = checks.filter((c) => !c.ok).length;
    console.log(`${checks.length - failed}/${checks.length} checks passed; screenshots in ${OUT}`);
    process.exit(failed ? 1 : 0);
  };

  return { s, evaluate, until, shot, tap, tapPoint, typeInto, check, checks, part, frames, frameGate, boot, enterSeeded, finish, device, sleep, OUT };
}
