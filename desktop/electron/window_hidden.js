// Tells the game page when its window is minimised or hidden, so it stops
// drawing and playing music there (docs/desktop-minimised.md).
//
// The page cannot find this out itself: `backgroundThrottling: false` keeps
// `document.visibilityState` at "visible" on purpose, because the game must
// go on running, and players keep several windows side by side. Only a
// minimised or hidden window counts, never one that merely lost the focus or
// is covered by others.
"use strict";

const HIDDEN_CHANNEL = "xlqy:window-hidden";
// Any of these may change the answer; the state itself is always asked from
// the window. `focus` is a safety net: a focused window is on screen.
const EVENTS = ["minimize", "restore", "hide", "show", "focus"];

/**
 * Whether `window` shows nothing to the player.
 *
 * macOS reports a window that other windows cover as not visible (and emits
 * hide/show for it), so there only the Dock (minimised) and 隐藏 (Cmd+H)
 * count. `neverShown`: XLQY_HIDE_WINDOW=1, an automated check whose window is
 * not shown at all but must keep drawing.
 */
function windowHidden(window, { platform, appHidden = () => false, neverShown = false }) {
  if (window.isMinimized()) return true;
  if (neverShown) return false;
  return platform === "darwin" ? appHidden() : !window.isVisible();
}

/** Report `window`'s state to its page, now (when asked) and on every change. */
function reportWindowHidden(window, ipcMain, options) {
  const { log = () => {} } = options;
  const contents = window.webContents;
  let last = windowHidden(window, options);
  // The shell never mutes the page elsewhere, but a mute found here is kept.
  let mutedBefore = false;
  function mute(hidden) {
    if (hidden) {
      mutedBefore = contents.isAudioMuted();
      contents.setAudioMuted(true);
    } else {
      contents.setAudioMuted(mutedBefore);
    }
  }
  function check() {
    if (window.isDestroyed()) return;
    const hidden = windowHidden(window, options);
    if (hidden === last) return;
    last = hidden;
    log(`window ${hidden ? "hidden: drawing and sound off" : "shown"}`);
    mute(hidden);
    contents.send(HIDDEN_CHANNEL, hidden);
  }
  if (last) mute(true);
  for (const name of EVENTS) window.on(name, check);
  ipcMain.handle(HIDDEN_CHANNEL, (event) => {
    if (event.sender !== contents) return false;
    // The window may have been minimised since without telling (a shortcut
    // that starts the game minimised).
    check();
    return last;
  });
}

module.exports = { EVENTS, HIDDEN_CHANNEL, reportWindowHidden, windowHidden };
