// The game server socket: `?ws-url=` (test worlds and review runs), else
// VITE_XLQY_WS_URL at build time, else the page host on VITE_XLQY_WS_PORT.
export function gameServerUrl(): string {
  const override = new URLSearchParams(window.location.search).get('ws-url');
  if (override && /^wss?:\/\//.test(override)) return override;
  const configured = import.meta.env.VITE_XLQY_WS_URL;
  if (configured && configured.trim()) return configured.trim();
  const proto = window.location.protocol === 'https:' ? 'wss:' : 'ws:';
  const port = (import.meta.env.VITE_XLQY_WS_PORT || '7003').trim();
  return `${proto}//${window.location.hostname}:${port}/ws`;
}
