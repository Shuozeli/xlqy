// Hold the game page's socket to the bundled server until the server is
// ready, so the window and the page (WASM compile, startup) need not wait for
// the server: offline startup runs both at once instead of one after the other.
//
// Only WebSocket requests to the local server's port are held; page files
// come through the shell's own protocol handler and never wait.
"use strict";

/** The webRequest filter for the local server's game socket. */
function socketFilter(port) {
  return { urls: [`ws://127.0.0.1:${port}/*`] };
}

/**
 * `webRequest` is the session's `webRequest`; `ready` resolves once the
 * server answers (or rejects if it never does: the socket is then cancelled
 * and startup fails as before).
 */
function holdGameSocket(webRequest, port, ready) {
  let settled = null;
  ready.then(
    () => { settled = {}; },
    () => { settled = { cancel: true }; },
  );
  webRequest.onBeforeRequest(socketFilter(port), (_details, callback) => {
    if (settled) {
      callback(settled);
      return;
    }
    ready.then(
      () => callback({}),
      () => callback({ cancel: true }),
    );
  });
}

module.exports = { holdGameSocket, socketFilter };
