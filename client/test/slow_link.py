"""A slow network between the page and the game server, on this machine.

Every byte waits `delay` seconds each way, in order. With `trace`, the kind of
every binary WebSocket message is written down with its time, as it leaves the
page (`>`) or the server (`<`): that shows the order in which two commands
reach the other side.
"""

from __future__ import annotations

import queue
import re
import socket
import struct
import threading
import time
from pathlib import Path
from urllib.parse import urlsplit, urlunsplit

SCHEMA = Path(__file__).resolve().parents[2] / "schema/protocol/wrapper.fbs"


def union(name: str) -> list[str]:
    text = re.sub(r"//.*", "", SCHEMA.read_text(encoding="utf-8"))
    body = re.search(rf"union {name}\s*{{([^}}]*)}}", text)
    assert body, name
    return ["NONE", *(member.split(":")[0].strip() for member in body[1].split(",") if member.strip())]


def kind(message: bytes, names: list[str]) -> str:
    """The union member of a wrapper message."""
    root = struct.unpack_from("<I", message)[0]
    table = root - struct.unpack_from("<i", message, root)[0]
    field = struct.unpack_from("<H", message, table + 4)[0]
    return names[message[root + field]]


def kinds(frame: bytes, names: list[str]) -> list[str]:
    """An engine frame: its size, the byte 1 for the game, then the messages of
    one write, each behind its size."""
    if frame[4] != 1:
        return []
    found, at = [], 5
    while at < len(frame):
        size = struct.unpack_from("<I", frame, at)[0]
        found.append(kind(frame[at + 4 : at + 4 + size], names))
        at += 4 + size
    return found


class Frames:
    """Cuts one direction of a WebSocket connection into messages."""

    def __init__(self, names: list[str]) -> None:
        self.names = names
        self.data = b""
        self.head = True

    def feed(self, data: bytes) -> list[str]:
        self.data += data
        if self.head:
            _, end, rest = self.data.partition(b"\r\n\r\n")
            if not end:
                return []
            self.head, self.data = False, rest
        found = []
        while len(self.data) >= 2:
            size, at = self.data[1] & 127, 2
            if size > 125:
                wide = 2 if size == 126 else 8
                if len(self.data) < 2 + wide:
                    break
                size, at = int.from_bytes(self.data[2 : 2 + wide], "big"), 2 + wide
            mask = self.data[at : at + 4] if self.data[1] & 128 else b""
            at += len(mask)
            if len(self.data) < at + size:
                break
            body = self.data[at : at + size]
            if mask:
                body = bytes(byte ^ mask[i % 4] for i, byte in enumerate(body))
            if self.data[0] & 15 == 2 and size >= 8:
                found.extend(kinds(body, self.names))
            self.data = self.data[at + size :]
        return found


class SlowLink:
    def __init__(self, ws_url: str, delay: float, trace: Path | None = None) -> None:
        self.parts = urlsplit(ws_url)
        self.delay = delay
        self.trace = trace
        host, port = self.parts.hostname, self.parts.port
        assert host and port, ws_url
        self.target = (host, port)
        self.server = socket.create_server((socket.gethostbyname(host), 0))
        threading.Thread(target=self.accept, daemon=True).start()

    @property
    def ws_url(self) -> str:
        port = self.server.getsockname()[1]
        return urlunsplit(self.parts._replace(netloc=f"{self.parts.hostname}:{port}"))

    def accept(self) -> None:
        while True:
            page, _ = self.server.accept()
            game = socket.create_connection(self.target)
            for source, sink, mark, names in ((page, game, ">", "AnyC2s"), (game, page, "<", "AnyS2c")):
                source.setsockopt(socket.IPPROTO_TCP, socket.TCP_NODELAY, 1)
                waiting: queue.Queue = queue.Queue()
                frames = Frames(union(names)) if self.trace else None
                threading.Thread(target=self.read, args=(source, waiting, mark, frames), daemon=True).start()
                threading.Thread(target=self.write, args=(sink, waiting), daemon=True).start()

    def read(self, source: socket.socket, waiting: queue.Queue, mark: str, frames: Frames | None) -> None:
        while True:
            try:
                data = source.recv(65536)
            except OSError:
                data = b""
            waiting.put((time.monotonic() + self.delay, data))
            if not data:
                return
            for name in frames.feed(data) if frames else ():
                with self.trace.open("a", encoding="utf-8") as out:
                    out.write(f"{time.time():.3f} {mark} {name}\n")

    @staticmethod
    def write(sink: socket.socket, waiting: queue.Queue) -> None:
        while True:
            due, data = waiting.get()
            time.sleep(max(0.0, due - time.monotonic()))
            try:
                if not data:
                    sink.shutdown(socket.SHUT_WR)
                    return
                sink.sendall(data)
            except OSError:
                return
