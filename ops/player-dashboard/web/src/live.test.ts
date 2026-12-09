import { readFileSync } from 'node:fs';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { connectLive, liveUrl, type LiveState } from './live';
import type { ReportModel } from './report';

class FakeSocket {
  static made: FakeSocket[] = [];
  binaryType = '';
  onmessage: ((event: MessageEvent) => void) | null = null;
  onclose: (() => void) | null = null;
  closed = false;
  constructor(readonly url: string) {
    FakeSocket.made.push(this);
  }
  close() {
    this.closed = true;
    this.onclose?.();
  }
  receive(data: unknown) {
    this.onmessage?.({ data } as MessageEvent);
  }
}

const reportBuffer = () => {
  const bytes = readFileSync('src/fixtures/sample-report.bin');
  return bytes.buffer.slice(bytes.byteOffset, bytes.byteOffset + bytes.byteLength);
};

function start() {
  const reports: ReportModel[] = [];
  const states: LiveState[] = [];
  const close = connectLive({
    url: 'ws://ops.example.test/api/live',
    onReport: (r) => reports.push(r),
    onState: (s) => states.push(s),
    createSocket: (url) => new FakeSocket(url) as unknown as WebSocket,
  });
  return { reports, states, close };
}

beforeEach(() => {
  FakeSocket.made = [];
  vi.useFakeTimers();
});
afterEach(() => vi.useRealTimers());

describe('connectLive', () => {
  it('decodes binary frames and ignores text', () => {
    // Arrange
    const { reports, states } = start();
    // Act
    FakeSocket.made[0].receive('{"text":"frame"}');
    FakeSocket.made[0].receive(reportBuffer());
    // Assert
    expect(FakeSocket.made[0].binaryType).toBe('arraybuffer');
    expect(reports).toHaveLength(1);
    expect(reports[0].version).toBe(42);
    expect(states).toEqual(['connecting', 'live']);
  });

  it('reconnects after a growing pause until closed', () => {
    // Arrange
    const { states, close } = start();
    // Act
    FakeSocket.made[0].close();
    vi.advanceTimersByTime(999);
    const beforePause = FakeSocket.made.length;
    vi.advanceTimersByTime(1);
    FakeSocket.made[1].close();
    vi.advanceTimersByTime(1_999);
    const beforeLongerPause = FakeSocket.made.length;
    vi.advanceTimersByTime(1);
    close();
    vi.advanceTimersByTime(60_000);
    // Assert
    expect([beforePause, beforeLongerPause, FakeSocket.made.length]).toEqual([1, 2, 3]);
    expect(states.slice(0, 3)).toEqual(['connecting', 'retrying', 'connecting']);
  });

  it('closes a socket that sends something other than a report', () => {
    // Arrange
    const { states } = start();
    // Act
    FakeSocket.made[0].receive(new Uint8Array([1, 2, 3, 4, 5, 6, 7, 8, 9]).buffer);
    // Assert
    expect(FakeSocket.made[0].closed).toBe(true);
    expect(states[1]).toBe('retrying');
  });
});

describe('liveUrl', () => {
  it('uses the page directory and the matching scheme', () => {
    // Act
    const plain = liveUrl({ protocol: 'http:', host: 'ops.example.test:9993', pathname: '/' });
    const secure = liveUrl({ protocol: 'https:', host: 'ops.example.test', pathname: '/dash/index.html' });
    // Assert
    expect([plain, secure]).toEqual(['ws://ops.example.test:9993/api/live', 'wss://ops.example.test/dash/api/live']);
  });
});
