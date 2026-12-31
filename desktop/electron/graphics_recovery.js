// Brings the game back when its picture or its page is gone
// (docs/desktop-graphics-recovery.md). Without this the window stays black or
// frozen and says nothing.
//
// Graphics: the game cannot go on without its WebGL context, and it also stops
// drawing for good when the card has no memory left. The page says so with one
// log line (client/web/graphics_card.js, Bevy's error handler) and this module
// answers with, in turn:
//
//   1. loading the page again, a few times. The graphics process starts again
//      by itself; a page loaded a moment later gets a context. In the game a
//      remembered login (记住登录状态) brings the character back.
//   2. starting the program again with another way to draw (`--xlqy-graphics`):
//      first `plain`, where the graphics card draws the game but not the
//      window around it (nearly full speed), then `software`, without the
//      graphics card (slow, but it needs no driver).
//   3. a message that says what to do. Only the player goes on from there.
//
// Each step is taken once per run, and a program that this module started has
// fewer steps left, so nothing repeats for ever. The way to draw is not kept:
// the next start tries the graphics card again.
//
// Page: its process ended. Another way to draw does not help there: the page
// is loaded again, and then the message comes.
//
// No Electron in here: main.js passes the actions in.
"use strict";

const SWITCH = "xlqy-graphics";
/** The page's lines, whole: a chat line that quotes them does nothing. */
const TROUBLE = { "[gpu] no context": "no context", "[gpu] context lost": "context lost" };
/** Bevy stops drawing for good after this line, without a lost context when
 * the card's memory is full. Whole again, from its first character. */
const DRAWING_STOPPED = /^%cERROR%c \S*error_handler\.rs:\d+%c Quitting the application due to (\w+) RenderError/;
/** Waits before each reload: the graphics process needs a moment to start. */
const NORMAL_WAITS_MS = [500, 3000];
const SAFE_WAITS_MS = [1000];
/** Trouble this long after the last one is a new story with all its reloads. */
const CALM_MS = 10 * 60 * 1000;

/**
 * Ways to draw, from the usual to the safest, with Chromium's switches.
 * Windows draws without a card through its own WARP, more than twice as fast
 * as SwiftShader, which the other systems need.
 */
function drawingLevels(platform) {
  const normal = { name: "normal", switches: {} };
  if (platform === "win32") {
    return [
      normal,
      { name: "plain", switches: { "disable-gpu-compositing": "" } },
      { name: "software", switches: { "disable-gpu": "" } },
    ];
  }
  return [normal, { name: "software", switches: { "use-angle": "swiftshader", "enable-unsafe-swiftshader": "" } }];
}

/** The level this program was started with; an unknown name is the usual one. */
function drawingLevel(commandLine, platform) {
  const levels = drawingLevels(platform);
  const index = Math.max(0, levels.findIndex((level) => level.name === commandLine.getSwitchValue(SWITCH)));
  return { index, ...levels[index], next: levels[index + 1] ? levels[index + 1].name : null };
}

/** Pass the level's switches to Chromium. Only works before Electron's `ready`. */
function applyDrawingLevel(commandLine, level) {
  for (const [name, value] of Object.entries(level.switches)) commandLine.appendSwitch(name, value);
}

/** This program's arguments with another way to draw. */
function argumentsFor(args, name) {
  const rest = args.filter((arg) => arg !== `--${SWITCH}` && !arg.startsWith(`--${SWITCH}=`));
  return name === "normal" ? rest : [...rest, `--${SWITCH}=${name}`];
}

/** What a console line says is wrong with the picture, or null. */
function troubleIn(line) {
  if (Object.hasOwn(TROUBLE, line)) return TROUBLE[line];
  const stopped = DRAWING_STOPPED.exec(line);
  return stopped && `drawing stopped, ${stopped[1]}`;
}

class GraphicsRecovery {
  /**
   * `reload()`, `restart(levelName)` and `giveUp(cause)` act; `level` is
   * drawingLevel's answer.
   */
  constructor({ level, reload, restart, giveUp, log = () => {}, now = () => Date.now(), wait = setTimeout }) {
    Object.assign(this, { level, reload, restart, giveUp, log, now, wait });
    this.waits = level.index === 0 ? NORMAL_WAITS_MS : SAFE_WAITS_MS;
    this.reloads = 0;
    this.lastAt = -Infinity;
    this.busy = false;
  }

  /** A line of the page's console. */
  observe(line) {
    const trouble = troubleIn(line);
    if (trouble) this.recover("graphics", trouble);
  }

  /** The page's process ended for `reason` (Electron's `render-process-gone`). */
  pageGone(reason) {
    // The proper end of a window that closes. A killed page is no proper end:
    // the window stays, black and without a word.
    if (reason !== "clean-exit") this.recover("page", `page process ${reason}`);
  }

  recover(cause, what) {
    // One broken page may complain more than once.
    if (this.busy) return;
    if (this.now() - this.lastAt >= CALM_MS) this.reloads = 0;
    this.lastAt = this.now();
    this.busy = true;
    if (this.reloads < this.waits.length) {
      const delay = this.waits[this.reloads];
      this.reloads += 1;
      this.log(`${cause}: ${what} (${this.level.name}); loading the page again, ${this.reloads} of ${this.waits.length}`, cause);
      this.wait(() => {
        this.busy = false;
        this.reload();
      }, delay);
    } else if (cause === "graphics" && this.level.next) {
      // Stays busy: this program ends here.
      this.log(`${cause}: ${what} (${this.level.name}); starting again with ${this.level.next}`, cause);
      this.restart(this.level.next);
    } else {
      this.log(`${cause}: ${what} (${this.level.name}); giving up`, cause);
      this.giveUp(cause);
    }
  }
}

module.exports = {
  CALM_MS,
  GraphicsRecovery,
  NORMAL_WAITS_MS,
  SAFE_WAITS_MS,
  SWITCH,
  applyDrawingLevel,
  argumentsFor,
  drawingLevel,
  drawingLevels,
};
