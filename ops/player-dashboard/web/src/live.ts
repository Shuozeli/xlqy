// The `/api/live` WebSocket: the server sends a FlatBuffers Report as one
// binary frame at once and again whenever the history changes. A text frame
// is never expected and is dropped. The socket reconnects after a growing
// pause.
import { decodeReport, type ReportModel } from './report';

export type LiveState = 'connecting' | 'live' | 'retrying';

const RETRY_MIN_MS = 1_000;
const RETRY_MAX_MS = 30_000;

/** `ws(s)://<host><page directory>api/live` for the page at `location`. */
export function liveUrl(location: Pick<Location, 'protocol' | 'host' | 'pathname'>): string {
  const scheme = location.protocol === 'https:' ? 'wss' : 'ws';
  const directory = location.pathname.slice(0, location.pathname.lastIndexOf('/') + 1);
  return `${scheme}://${location.host}${directory}api/live`;
}

export interface LiveOptions {
  url: string;
  onReport: (report: ReportModel) => void;
  onState: (state: LiveState, error?: string) => void;
  /** For tests. */
  createSocket?: (url: string) => WebSocket;
}

/** Opens the live socket; returns a function that closes it for good. */
export function connectLive({ url, onReport, onState, createSocket = (u) => new WebSocket(u) }: LiveOptions): () => void {
  let socket: WebSocket | null = null;
  let retry = RETRY_MIN_MS;
  let timer: ReturnType<typeof setTimeout> | undefined;
  let closed = false;

  const open = () => {
    onState('connecting');
    const ws = createSocket(url);
    ws.binaryType = 'arraybuffer';
    socket = ws;
    ws.onmessage = (event: MessageEvent) => {
      if (!(event.data instanceof ArrayBuffer)) return;
      try {
        onReport(decodeReport(new Uint8Array(event.data)));
        retry = RETRY_MIN_MS;
        onState('live');
      } catch (e) {
        onState('retrying', e instanceof Error ? e.message : String(e));
        ws.close();
      }
    };
    ws.onclose = () => {
      if (closed || socket !== ws) return;
      onState('retrying');
      timer = setTimeout(open, retry);
      retry = Math.min(retry * 2, RETRY_MAX_MS);
    };
  };
  open();
  return () => {
    closed = true;
    clearTimeout(timer);
    socket?.close();
  };
}
