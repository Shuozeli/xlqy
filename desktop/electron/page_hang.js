// Asks the player what to do when the game page does not answer any more
// (docs/desktop-graphics-recovery.md). The picture stands still then, and
// nothing on it says why.
//
// Electron tells after a while that the page is `unresponsive`, and later
// `responsive` when it came back. A short stop (a slow disk, the computer back
// from sleep) ends by itself, so the question comes only after ASK_AFTER_MS
// more, and it goes away when the page answers again.
//
// No Electron in here: main.js passes the question and the action in.
"use strict";

const ASK_AFTER_MS = 20 * 1000;
/** After 「继续等」 the question comes back once more time has gone by. */
const ASK_AGAIN_MS = 60 * 1000;

class HangWatch {
  /**
   * `ask(signal)` resolves true for "open the game again" and closes the
   * question when `signal` aborts; `reopen()` does it.
   */
  constructor({ ask, reopen, log = () => {}, timers = { setTimeout, clearTimeout } }) {
    Object.assign(this, { ask, reopen, log, timers });
    this.timer = null;
    this.question = null;
  }

  unresponsive() {
    if (this.timer === null && this.question === null) this.later(ASK_AFTER_MS);
  }

  /** The page answers again, or it is gone. */
  over() {
    if (this.timer !== null) this.timers.clearTimeout(this.timer);
    this.timer = null;
    if (this.question) this.question.abort();
    this.question = null;
  }

  later(delay) {
    this.timer = this.timers.setTimeout(() => {
      this.timer = null;
      return this.askNow();
    }, delay);
  }

  async askNow() {
    const question = new AbortController();
    this.question = question;
    this.log("page still does not answer; asking the player");
    const again = await this.ask(question.signal);
    // The page came back while the question was open.
    if (this.question !== question) return;
    this.question = null;
    if (again) {
      this.log("page does not answer; the player opens the game again");
      this.reopen();
    } else {
      this.later(ASK_AGAIN_MS);
    }
  }
}

module.exports = { ASK_AFTER_MS, ASK_AGAIN_MS, HangWatch };
