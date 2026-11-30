// Content-Security-Policy for the companion page (docs/web-companion/design.md §7).
const envWs = process.env.VITE_XLQY_WS_URL || process.env.XLQY_GAME_WS_URL;
export const PROD_WS = envWs ? new URL(envWs).origin.replace(/^http/, 'ws') : 'wss://game.example.com';

/**
 * The error-report ingest origin (the DSN host, GlitchTip) when the build
 * has a DSN (VITE_XLQY_SENTRY_DSN, else XLQY_SENTRY_DSN); null otherwise.
 * Never hard-coded: no DSN, no extra connect-src.
 */
export function reportOrigin(dsn = process.env.VITE_XLQY_SENTRY_DSN || process.env.XLQY_SENTRY_DSN) {
  if (!dsn) return null;
  try {
    const url = new URL(dsn);
    return /^https?:$/.test(url.protocol) && url.username ? url.origin : null;
  } catch {
    return null;
  }
}

/** @param {{dev: boolean, wsUrl?: string, sentryDsn?: string}} opts */
export function cspFor({ dev, wsUrl, sentryDsn }) {
  const connect = new Set(["'self'", PROD_WS]);
  if (wsUrl) connect.add(new URL(wsUrl).origin.replace(/^http/, 'ws'));
  const reports = reportOrigin(sentryDsn);
  if (reports) connect.add(reports);
  if (dev) {
    // Dev page talks to the local server on :7003 of whatever host serves it.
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
