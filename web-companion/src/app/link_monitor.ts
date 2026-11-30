// Connection indicator for the status bar: socket open/closed and an
// approximate round trip (time from a sent frame to the next received frame,
// smoothed). Transport observation only; it never reads frame contents.

export interface LinkState {
  readonly connected: boolean;
  /** Smoothed response time in ms; null before the first sample. */
  readonly latencyMs: number | null;
}

const SMOOTHING = 0.3;

export class LinkMonitor {
  private current: LinkState = { connected: false, latencyMs: null };
  private sentAt: number | null = null;
  private listeners: Array<(state: LinkState) => void> = [];

  get state(): LinkState {
    return this.current;
  }

  subscribe(listener: (state: LinkState) => void): () => void {
    this.listeners.push(listener);
    return () => {
      this.listeners = this.listeners.filter((other) => other !== listener);
    };
  }

  opened(): void {
    this.publish({ connected: true, latencyMs: this.current.latencyMs });
  }

  closed(): void {
    this.sentAt = null;
    this.publish({ connected: false, latencyMs: null });
  }

  /** A frame left the page at `now` (only the first unanswered one is timed). */
  sent(now: number): void {
    if (this.sentAt === null) this.sentAt = now;
  }

  /** A frame arrived at `now`. */
  received(now: number): void {
    if (this.sentAt === null) return;
    const sample = Math.max(0, now - this.sentAt);
    this.sentAt = null;
    const previous = this.current.latencyMs;
    const latencyMs = previous === null ? sample : Math.round(previous + SMOOTHING * (sample - previous));
    this.publish({ connected: this.current.connected, latencyMs });
  }

  private publish(next: LinkState): void {
    if (next.connected === this.current.connected && next.latencyMs === this.current.latencyMs) return;
    this.current = next;
    for (const listener of this.listeners) listener(next);
  }
}
