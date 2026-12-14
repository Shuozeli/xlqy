// When the game's frames run (imported by client/src/runtime/frame_cap.rs and window_idle).
//
// Bevy's event loop asks for one `requestAnimationFrame` callback per frame.
// The wrapper below decides when that callback runs:
//
// - The window is on screen: on every k-th display refresh, with k the whole
//   number of refreshes closest to the 帧率上限 frame time (60 Hz screen, 30
//   cap: every 2nd refresh; 144 Hz, 60 cap: every 2nd). Frames stay on
//   refresh boundaries and evenly spaced. A late frame is never held back.
// - The window is minimised or hidden (desktop shell only, `window.xlqyDesktop`):
//   on a timer, once per 40 ms source tick, and no animation frame is
//   requested, so the browser composes nothing. The client then runs its game
//   logic without drawing (client/src/runtime/window_idle).
//
// A browser tab has no `xlqyDesktop`, so switching tabs changes nothing here.

export const MAX_FPS = 60;
/** The original game's tick (a 40 ms multimedia timer drives everything). */
export const HIDDEN_TICK_MS = 40;

/** Wrap `win`'s animation frames. `win` needs rAF, timers and `performance`. */
export function createFrameDriver(win) {
  const nativeRaf = win.requestAnimationFrame.bind(win);
  const nativeCancel = win.cancelAnimationFrame.bind(win);
  let capMs = 1000 / MAX_FPS;
  let refreshMs = 1000 / 60;
  let lastNative = -1;
  let lastFired = -1;
  let queue = [];
  let nextId = 1;
  let hidden = false;
  let raf = null;
  let timer = null;
  let dueAt = -1;

  function fire(ts) {
    const callbacks = queue;
    queue = [];
    for (const [, callback] of callbacks) callback(ts);
  }

  function refresh(ts) {
    raf = null;
    // The display's refresh interval: the shortest recent native gap.
    if (lastNative >= 0) {
      const gap = ts - lastNative;
      if (gap > 2 && gap < 60) refreshMs = refreshMs * 0.9 + Math.min(gap, refreshMs * 1.5) * 0.1;
    }
    lastNative = ts;
    const every = Math.max(1, Math.round(capMs / refreshMs));
    if (lastFired < 0 || ts - lastFired >= every * refreshMs - refreshMs / 2) {
      lastFired = ts;
      fire(ts);
    }
    schedule();
  }

  function tick() {
    timer = null;
    fire(win.performance.now());
    schedule();
  }

  /** Arm the one wake-up that fits the window's state, if a frame waits. */
  function schedule() {
    if (queue.length === 0) return;
    if (!hidden) {
      if (raf === null) raf = nativeRaf(refresh);
      return;
    }
    if (timer !== null) return;
    // Measured from the last due time, so late timers do not slow the ticks;
    // after a long stall the missed ticks are dropped, not replayed.
    const now = win.performance.now();
    dueAt = dueAt < 0 || now - dueAt > HIDDEN_TICK_MS * 2 ? now + HIDDEN_TICK_MS : dueAt + HIDDEN_TICK_MS;
    timer = win.setTimeout(tick, Math.max(0, dueAt - now));
  }

  win.requestAnimationFrame = (callback) => {
    const id = nextId;
    nextId += 1;
    queue.push([id, callback]);
    schedule();
    // Negative ids are ours; native ids are positive.
    return -id;
  };
  win.cancelAnimationFrame = (id) => {
    if (id < 0) queue = queue.filter(([queued]) => queued !== -id);
    else nativeCancel(id);
  };

  return {
    setFrameCap(fps) {
      capMs = 1000 / (fps > 0 && fps < MAX_FPS ? fps : MAX_FPS);
    },
    setHidden(value) {
      if (hidden === Boolean(value)) return;
      hidden = Boolean(value);
      if (hidden) {
        if (raf !== null) nativeCancel(raf);
        raf = null;
        dueAt = -1;
      } else {
        if (timer !== null) win.clearTimeout(timer);
        timer = null;
        // Draw on the next refresh, whatever the cap.
        lastNative = -1;
        lastFired = -1;
      }
      schedule();
    },
    hidden: () => hidden,
  };
}

let driver = null;

/** Install the wrapper once and follow the desktop shell's window state. */
export function xlqy_frame_driver_install() {
  if (driver || typeof window === "undefined" || !window.requestAnimationFrame) return;
  driver = createFrameDriver(window);
  window.xlqy_frame_cap = (fps) => driver.setFrameCap(fps);
  const shell = window.xlqyDesktop;
  if (shell && typeof shell.onWindowHidden === "function") {
    shell.onWindowHidden((hidden) => driver.setHidden(hidden));
  }
}

export function xlqy_set_frame_cap(fps) {
  xlqy_frame_driver_install();
  if (window.xlqy_frame_cap) window.xlqy_frame_cap(fps);
}

/** Whether the desktop window is minimised or hidden; false in a browser. */
export function xlqy_window_hidden() {
  return driver !== null && driver.hidden();
}
