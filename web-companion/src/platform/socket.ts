// The browser WebSocket as a dumb byte pipe for the WASM facade. It never
// decodes anything: binary messages go to the facade as bytes; a text frame
// violates the no-JSON contract and closes the socket (1003).

/** The subset of the browser WebSocket used here (fakeable in tests). */
export interface SocketLike {
  binaryType: string;
  readonly readyState: number;
  /** The subprotocol the server agreed to ('' for none). */
  readonly protocol: string;
  send(data: Uint8Array): void;
  close(code?: number, reason?: string): void;
  onopen: ((ev: unknown) => void) | null;
  onclose: ((ev: unknown) => void) | null;
  onmessage: ((ev: { data: unknown }) => void) | null;
  onerror: ((ev: unknown) => void) | null;
}

export interface SocketEvents {
  /** The socket opened; `protocol` is the subprotocol the server agreed to. */
  onOpen(protocol: string): void;
  onBytes(bytes: Uint8Array): void;
  onClose(): void;
}

const OPEN = 1;

export class SocketPipe {
  private socket: SocketLike | null = null;

  constructor(
    private readonly url: string,
    private readonly createSocket: (url: string, protocol?: string) => SocketLike,
    private readonly events: SocketEvents,
    /** Offered when opening (the engine envelope); an older server ignores it. */
    private readonly subprotocol?: string,
  ) {}

  open(): void {
    this.close();
    const socket = this.createSocket(this.url, this.subprotocol);
    socket.binaryType = 'arraybuffer';
    this.socket = socket;
    socket.onopen = () => {
      if (socket !== this.socket) return;
      this.events.onOpen(socket.protocol ?? '');
    };
    socket.onmessage = (ev) => {
      if (socket !== this.socket) return;
      if (!(ev.data instanceof ArrayBuffer)) {
        socket.close(1003, 'binary FlatBuffers only');
        return;
      }
      this.events.onBytes(new Uint8Array(ev.data));
    };
    socket.onerror = () => {
      /* followed by onclose */
    };
    socket.onclose = () => {
      if (socket !== this.socket) return;
      detach(socket);
      this.socket = null;
      this.events.onClose();
    };
  }

  close(): void {
    const socket = this.socket;
    this.socket = null;
    if (socket) {
      detach(socket);
      socket.close(1000, 'bye');
    }
  }

  send(frame: Uint8Array): boolean {
    if (this.socket?.readyState !== OPEN) return false;
    this.socket.send(frame);
    return true;
  }
}

function detach(socket: SocketLike): void {
  socket.onopen = null;
  socket.onmessage = null;
  socket.onerror = null;
  socket.onclose = null;
}
