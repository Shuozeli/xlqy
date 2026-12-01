// Device tier of the review (docs/mobile-redesign.md §6.7, tier 4): launch
// the E2E APK (scripts/build-e2e-apk.sh) on a phone over adb, pointed at the
// local test server through `adb reverse`, attach to its WebView's DevTools
// socket, and tap with real touches (`adb shell input tap`), which go
// through Android's input pipeline into the WebView like a finger.
import { execFileSync } from 'node:child_process';

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

/**
 * @param {{ serial: string, pkg: string, ws: string, devtoolsPort?: number, adbBin?: string }} opts
 */
export async function openAndroidApp({ serial, pkg, ws, devtoolsPort = 9334, adbBin = process.env.ADB || 'adb' }) {
  const adb = (...args) => execFileSync(adbBin, ['-s', serial, ...args], { encoding: 'utf8' }).trim();
  const wsPort = new URL(ws).port;
  adb('reverse', `tcp:${wsPort}`, `tcp:${wsPort}`);
  adb('shell', 'am', 'force-stop', pkg);
  // A clean start each run (the test server's accounts are new every time):
  // clear the E2E app's own storage, never any other package's.
  if (pkg.endsWith('.v2e2e')) adb('shell', 'pm', 'clear', pkg);
  adb('shell', 'am', 'start', '-W', '-n', `${pkg}/com.xlqy.mobile.MainActivity`, '--es', 'ws', ws);
  let pid = '';
  for (let i = 0; i < 50 && !pid; i++) {
    try { pid = adb('shell', 'pidof', pkg); } catch { await sleep(200); }
  }
  if (!pid) throw new Error(`${pkg} did not start`);
  adb('forward', `tcp:${devtoolsPort}`, `localabstract:webview_devtools_remote_${pid.split(/\s+/)[0]}`);
  let page = null;
  for (let i = 0; i < 100 && !page; i++) {
    try {
      const targets = await (await fetch(`http://127.0.0.1:${devtoolsPort}/json`)).json();
      page = targets.find((t) => t.type === 'page' && t.url.includes('index.html')) ?? null;
    } catch {}
    if (!page) await sleep(200);
  }
  if (!page) throw new Error(`no WebView page on the DevTools socket of ${pkg}`);

  const size = adb('shell', 'wm', 'size').match(/(\d+)x(\d+)/);
  // CSS px -> screen px, fitted by calibrate(); the WebView fills the screen.
  let map = { sx: 1, ox: 0, sy: 1, oy: 0 };
  const tapScreen = (x, y) => adb('shell', 'input', 'tap', String(Math.round(x)), String(Math.round(y)));

  return {
    pageSocket: page.webSocketDebuggerUrl,
    screen: size ? `${size[1]}x${size[2]}` : '?',
    /**
     * Two probe touches near opposite corners, swallowed in the capture phase
     * (the page never acts on them): fits screen = css * s + o on both axes.
     * @param {(expr: string) => Promise<any>} evaluate
     */
    async calibrate(evaluate) {
      await evaluate(`(() => { window.__probe = []; const kinds = ['pointerdown', 'pointerup', 'pointercancel', 'touchstart', 'touchend', 'mousedown', 'mouseup', 'click'];
        const swallow = (e) => { if (e.type === 'pointerdown') window.__probe.push([e.clientX, e.clientY]); e.stopPropagation(); e.preventDefault(); };
        for (const k of kinds) addEventListener(k, swallow, { capture: true, passive: false });
        window.__unprobe = () => { for (const k of kinds) removeEventListener(k, swallow, { capture: true }); }; })()`);
      const w = await evaluate('innerWidth * devicePixelRatio');
      const h = await evaluate('innerHeight * devicePixelRatio');
      const points = [[0.2 * w, 0.25 * h], [0.8 * w, 0.75 * h]];
      for (const [x, y] of points) { tapScreen(x, y); await sleep(400); }
      const seen = await evaluate('window.__probe');
      await sleep(300);
      await evaluate('window.__unprobe()');
      if (!Array.isArray(seen) || seen.length !== 2) throw new Error(`calibration saw ${JSON.stringify(seen)}`);
      const sx = (points[1][0] - points[0][0]) / (seen[1][0] - seen[0][0]);
      const sy = (points[1][1] - points[0][1]) / (seen[1][1] - seen[0][1]);
      map = { sx, ox: points[0][0] - seen[0][0] * sx, sy, oy: points[0][1] - seen[0][1] * sy };
      return map;
    },
    /** A real touch at a CSS point of the page. */
    async tap(x, y) {
      tapScreen(x * map.sx + map.ox, y * map.sy + map.oy);
    },
    /** A real drag between CSS points, held for `ms` (returns when the finger lifts). */
    async drag(x1, y1, x2, y2, ms) {
      const pt = (x, y) => [String(Math.round(x * map.sx + map.ox)), String(Math.round(y * map.sy + map.oy))];
      adb('shell', 'input', 'swipe', ...pt(x1, y1), ...pt(x2, y2), String(ms));
    },
    /** Type ASCII into the focused field through the input pipeline (as the soft keyboard does). */
    typeText(text) {
      if (!/^[A-Za-z0-9._@#-]+$/.test(text)) throw new Error('adb input text takes plain ASCII only');
      adb('shell', 'input', 'text', text);
    },
    /** The real screen (keyboard and system UI included) as PNG bytes. */
    screencap() {
      return execFileSync(adbBin, ['-s', serial, 'exec-out', 'screencap', '-p'], { maxBuffer: 64 * 1024 * 1024 });
    },
    /** The last lines of the phone's log, for a failure report. */
    logcat(lines = 600) {
      return adb('logcat', '-d', '-v', 'time', '-t', String(lines));
    },
    /** A hardware key through the input pipeline, e.g. KEYCODE_BACK, KEYCODE_HOME. */
    key(code) {
      adb('shell', 'input', 'keyevent', code);
    },
    /** Close the soft keyboard if one is up (a back press then reaches only the input method). */
    async hideKeyboard() {
      if (/mInputShown=true/.test(adb('shell', 'dumpsys', 'input_method'))) {
        adb('shell', 'input', 'keyevent', 'KEYCODE_BACK');
        await sleep(400);
      }
    },
    /** Whether the app's activity is the resumed one on screen. */
    foreground() {
      const top = adb('shell', 'dumpsys', 'activity', 'activities')
        .split('\n').filter((l) => /topResumedActivity|mResumedActivity|ResumedActivity:/.test(l)).join('\n');
      return top.includes(`${pkg}/`);
    },
    /** Bring the app back without extras: the shell keeps the page (no reload). */
    relaunch() {
      adb('shell', 'am', 'start', '-W', '-n', `${pkg}/com.xlqy.mobile.MainActivity`);
    },
    close() {
      for (const args of [['forward', '--remove', `tcp:${devtoolsPort}`], ['reverse', '--remove', `tcp:${wsPort}`], ['shell', 'am', 'force-stop', pkg]]) {
        try { adb(...args); } catch {}
      }
    },
  };
}
