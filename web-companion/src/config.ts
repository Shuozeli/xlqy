// Game server WebSocket URL. Configure via VITE_XLQY_WS_URL for production builds.
// Dev/smoke: VITE_XLQY_WS_URL, else the page's own host on port 7003.
export function gameServerUrl(): string {
  const configured = import.meta.env.VITE_XLQY_WS_URL as string | undefined;
  if (configured) return configured;
  if (import.meta.env.PROD) return 'wss://game.example.com/ws';
  const scheme = location.protocol === 'https:' ? 'wss' : 'ws';
  return `${scheme}://${location.hostname}:7003/ws`;
}
