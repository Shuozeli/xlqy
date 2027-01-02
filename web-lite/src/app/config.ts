// The game server socket: `?ws-url=` (only in test builds made with
// VITE_XLQY_ALLOW_WS_OVERRIDE=1: on the public page a crafted link must not
// send a player's login to another server), else
// VITE_XLQY_WS_URL at build time, else the page host on VITE_XLQY_WS_PORT.
export function gameServerUrl(): string {
  const override = new URLSearchParams(window.location.search).get('ws-url');
  if (import.meta.env.VITE_XLQY_ALLOW_WS_OVERRIDE === '1' && override && /^wss?:\/\//.test(override)) return override;
  const configured = import.meta.env.VITE_XLQY_WS_URL;
  if (configured && configured.trim()) return configured.trim();
  const proto = window.location.protocol === 'https:' ? 'wss:' : 'ws:';
  const port = (import.meta.env.VITE_XLQY_WS_PORT || '7003').trim();
  return `${proto}//${window.location.hostname}:${port}/ws`;
}
