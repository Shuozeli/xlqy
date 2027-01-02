// Content-Security-Policy for the companion page (docs/web-companion/design.md §7).
const envWs = process.env.VITE_XLQY_WS_URL || process.env.XLQY_GAME_WS_URL;
export const PROD_WS = envWs ? new URL(envWs).origin.replace(/^http/, 'ws') : 'wss://game.example.com';

/** @param {{dev: boolean, wsUrl?: string}} opts */
export function cspFor({ dev, wsUrl }) {
  // The account service (注册) answers on the same host as the game socket.
  const account = (ws) => ws.replace(/^ws/, 'http');
  const connect = new Set(["'self'", PROD_WS, account(PROD_WS)]);
  if (wsUrl) {
    const ws = new URL(wsUrl).origin.replace(/^http/, 'ws');
    connect.add(ws);
    connect.add(account(ws));
  }
  if (dev || process.env.XLQY_ALLOW_LOCAL_WS === '1') {
    connect.add('ws:');
    connect.add('wss:');
  }
  return [
    "default-src 'self'",
    `connect-src ${[...connect].join(' ')}`,
    "img-src 'self'",
    // The shared game logic is WebAssembly (client/crates/web-facade).
    "script-src 'self' 'wasm-unsafe-eval'",
    dev ? "style-src 'self' 'unsafe-inline'" : "style-src 'self'",
    "font-src 'self'",
    "object-src 'none'",
    "base-uri 'none'",
    "form-action 'none'",
    // frame-ancestors is ignored in <meta>; Pages `_headers` sets it (P1).
  ].join('; ');
}
