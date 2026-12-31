// Writes the graphics card that draws the game into the page's log (inlined by
// client/index.html before everything else that draws).
//
// It only looks. The desktop shell chooses the card for the whole program
// (desktop/electron/graphics_card.js). Asking again here with
// `powerPreference: "high-performance"` made the game fail to start much more
// often on a test PC with several adapters: the graphics process went away
// while the game was getting its context.
//
// Log line: `[gpu] card: ANGLE (…)`; `(software)` is added when no real card
// draws the game. The desktop shell keeps it in xlqy.log.
//
// `[gpu] no context` and `[gpu] context lost` say that the game canvas cannot
// draw; the desktop shell acts on these two lines
// (desktop/electron/graphics_recovery.js). `xlqyNoGraphics` tells the loading
// bar (loading.js) the reason of a failed start.
"use strict";

((root) => {
  const isWebGl = (type) => type === "webgl2" || type === "webgl" || type === "experimental-webgl";

  /** The card behind a WebGL context, as the driver names it. */
  function cardOf(gl) {
    const info = gl.getExtension("WEBGL_debug_renderer_info");
    return String(gl.getParameter(info ? info.UNMASKED_RENDERER_WEBGL : gl.RENDERER) || "unknown");
  }

  const isSoftware = (card) => /swiftshader|basic render|llvmpipe|software/i.test(card);

  /**
   * Wrap `Canvas.prototype.getContext`; `log` gets the card of the canvas
   * `gameId` once, and every time that canvas gets no context or loses it.
   */
  function install(Canvas, { gameId = "game", log = console.info, page = root } = {}) {
    const proto = Canvas && Canvas.prototype;
    if (!proto || typeof proto.getContext !== "function" || proto.getContext.xlqyLogsCard) return false;
    const native = proto.getContext;
    let logged = false;
    function getContext(type, ...rest) {
      const context = native.call(this, type, ...rest);
      if (!isWebGl(type) || this.id !== gameId) return context;
      if (!context) {
        page.xlqyNoGraphics = true;
        log("[gpu] no context");
      } else if (!logged) {
        logged = true;
        this.addEventListener("webglcontextlost", () => {
          page.xlqyNoGraphics = true;
          log("[gpu] context lost");
        });
        try {
          const card = cardOf(context);
          log(`[gpu] card: ${card}${isSoftware(card) ? " (software)" : ""}`);
        } catch (error) {
          log(`[gpu] card: unknown (${error && error.message})`);
        }
      }
      return context;
    }
    getContext.xlqyLogsCard = true;
    proto.getContext = getContext;
    return true;
  }

  const api = { cardOf, isSoftware, install };
  if (typeof module !== "undefined" && module.exports) module.exports = api;
  else if (root.HTMLCanvasElement) install(root.HTMLCanvasElement);
})(typeof window !== "undefined" ? window : globalThis);
