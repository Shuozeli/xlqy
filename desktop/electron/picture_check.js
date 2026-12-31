// Notices a game window that shows one flat colour although the game draws
// (docs/desktop-graphics-recovery.md). Nothing else tells about it: no error,
// no lost context.
//
// The shell looks at what the window really shows, not at the canvas: every
// LOOK_MS two thin strips, one across and one down the middle of the game. The
// graphics process copies them on the side, the page and its frames are not
// involved. A picture of the game always has something on these strips (the
// field, the bars, the login screen, the loading bar). After FLAT_MS without
// anything one look at the whole game decides.
//
// No Electron in here: main.js passes the look and the actions in.
"use strict";

const LOOK_MS = 10 * 1000;
/** Longer than any fade, scene or map change. */
const FLAT_MS = 60 * 1000;
/** A look that does not come back (a covered window may draw nothing). */
const PATIENCE_MS = 5 * 1000;
const STRIP = 8;
/** Colour steps that still count as the same colour. */
const SAME = 3;

/** The game's 4:3 field in a window of `width` x `height` (client/index.html),
 * a little smaller, so that its border never counts. When the 3.0.8 external
 * side chat panel occupies `sideWidth` px on the right, the 4:3 frame stays
 * centered inside the remaining `width - sideWidth`. */
function gameArea({ width, height, sideWidth = 0 }) {
  const usableWidth = Math.max(0, width - Math.max(0, sideWidth || 0));
  const w = Math.min(usableWidth, (height * 4) / 3) * 0.96;
  const h = Math.min(height, (usableWidth * 3) / 4) * 0.96;
  return {
    x: Math.round((usableWidth - w) / 2),
    y: Math.round((height - h) / 2),
    width: Math.floor(w),
    height: Math.floor(h),
  };
}

/** One strip across and one down the middle of `area`. */
function strips(area) {
  const x = area.x + Math.floor((area.width - STRIP) / 2);
  const y = area.y + Math.floor((area.height - STRIP) / 2);
  return [
    { ...area, y, height: STRIP },
    { ...area, x, width: STRIP },
  ];
}

/** The one colour of `pixels` (4 bytes each) as `[blue, green, red]`, or null. */
function flatColour(pixels) {
  if (pixels.length < 4) return null;
  const low = [255, 255, 255];
  const high = [0, 0, 0];
  for (let at = 0; at + 3 < pixels.length; at += 4) {
    for (let channel = 0; channel < 3; channel += 1) {
      const value = pixels[at + channel];
      if (value < low[channel]) low[channel] = value;
      if (value > high[channel]) high[channel] = value;
      if (high[channel] - low[channel] > SAME) return null;
    }
  }
  return low;
}

/** Bounded probe for the 3.0.8 external side chat panel's rendered width (px).
 * Never stalls if the renderer is hung: falls back to the last valid width. */
const SIDE_WIDTH_EXPR =
  "window.xlqySideChat && typeof window.xlqySideChat.panelWidth === 'function' ? window.xlqySideChat.panelWidth() : 0";
const SIDE_WIDTH_TIMEOUT_MS = 250;

function createSideWidthReader(
  evalJs,
  { timeoutMs = SIDE_WIDTH_TIMEOUT_MS, timers = { setTimeout, clearTimeout } } = {},
) {
  let cached = 0;
  return {
    reset() {
      cached = 0;
    },
    async read() {
      let timer = null;
      const late = new Promise((resolve) => {
        timer = timers.setTimeout(() => resolve(cached), timeoutMs);
        if (timer && timer.unref) timer.unref();
      });
      try {
        const value = await Promise.race([
          Promise.resolve().then(() => evalJs(SIDE_WIDTH_EXPR)),
          late,
        ]);
        if (typeof value === "number" && Number.isFinite(value) && value >= 0) {
          cached = Math.round(value);
        }
      } catch {
        // Keep last valid width when the page is loading, navigating, or hung.
      } finally {
        timers.clearTimeout(timer);
      }
      return cached;
    },
  };
}

class PictureCheck {
  /**
   * `size()` is the window's content size, or null while its picture does not
   * count (minimised, locked screen); `look(rect)` resolves to the pixels
   * there. Once per page `found({ colour, seconds })` reports and
   * `ask(signal)` resolves true for "open the game again", which `reopen()`
   * does; the question closes when `signal` aborts.
   */
  constructor({ size, look, found, ask, reopen, now = () => Date.now(), timers = { setTimeout, clearTimeout } }) {
    Object.assign(this, { size, look, found, ask, reopen, now, timers });
    this.page();
  }

  /** A page starts: nothing seen, nothing said. */
  page() {
    this.flatSince = null;
    this.told = false;
    this.close();
  }

  close() {
    if (this.question) this.question.abort();
    this.question = null;
  }

  /** Look now and again; the caller keeps the program alive, not this. */
  start() {
    const timer = this.timers.setTimeout(async () => {
      await this.check().catch(() => {});
      this.start();
    }, LOOK_MS);
    if (timer && timer.unref) timer.unref();
  }

  /** The one colour of `rects`, or null. */
  async colourOf(rects) {
    let first = null;
    for (const rect of rects) {
      const colour = flatColour(await this.lookInTime(rect));
      if (!colour || (first && colour.some((value, at) => Math.abs(value - first[at]) > SAME))) return null;
      first = first || colour;
    }
    return first;
  }

  lookInTime(rect) {
    let timer = null;
    const late = new Promise((_resolve, reject) => {
      timer = this.timers.setTimeout(() => reject(new Error("no picture in time")), PATIENCE_MS);
    });
    return Promise.race([this.look(rect), late]).finally(() => this.timers.clearTimeout(timer));
  }

  async check() {
    if (this.told && !this.question) return;
    const size = await Promise.resolve(this.size()).catch(() => null);
    const area = size && gameArea(size);
    const colour = area && (await this.colourOf(strips(area)).catch(() => null));
    if (!colour) {
      this.flatSince = null;
      this.close();
      return;
    }
    if (this.flatSince === null) this.flatSince = this.now();
    const flatFor = this.now() - this.flatSince;
    if (this.told || flatFor < FLAT_MS) return;
    if (!(await this.colourOf([area]).catch(() => null))) {
      this.flatSince = null;
      return;
    }
    this.told = true;
    this.found({ colour: `rgb(${colour[2]}, ${colour[1]}, ${colour[0]})`, seconds: Math.round(flatFor / 1000) });
    void this.askNow();
  }

  async askNow() {
    const question = new AbortController();
    this.question = question;
    const again = await this.ask(question.signal);
    // The picture came back, or another page started.
    if (this.question !== question) return;
    this.question = null;
    if (again) this.reopen();
  }
}

module.exports = {
  FLAT_MS,
  LOOK_MS,
  SIDE_WIDTH_EXPR,
  PictureCheck,
  createSideWidthReader,
  flatColour,
  gameArea,
  strips,
};
