#!/usr/bin/env python3
"""Test-only fake GlitchTip/Sentry ingest for the client error-report E2E.

    uv run tools/observe/fake_ingest.py --bind <host> --port <port> --out <dir> \
        --origin <page origin> [--origin ...]

Answers ``POST /api/<project>/envelope/`` like the GlitchTip envelope
endpoint (the only path the Cloudflare edge forwards besides /store/):
records each request body as ``<out>/<n>.envelope`` plus ``<n>.meta`` (path,
query keys, origin) and answers 200 with an empty body and
``Access-Control-Allow-Origin`` for the listed page origins. Everything
else is 404. ``GET /count`` answers the number recorded (text/plain).
Never used in production; the DSN for it is ``http://<key>@<host>:<port>/<project>``.
"""

from __future__ import annotations

import argparse
import re
import threading
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from urllib.parse import parse_qs, urlsplit

ENVELOPE = re.compile(r"^/api/(\d+)/envelope/$")


def handler(out: Path, origins: set[str]):
    lock = threading.Lock()
    count = [len(list(out.glob("*.envelope")))]

    class Ingest(BaseHTTPRequestHandler):
        def cors(self) -> None:
            origin = self.headers.get("Origin")
            if origin in origins:
                self.send_header("Access-Control-Allow-Origin", origin)
                self.send_header("Vary", "Origin")
                self.send_header("Access-Control-Expose-Headers", "x-sentry-rate-limits, retry-after")

        def reply(self, status: int, body: bytes = b"") -> None:
            self.send_response(status)
            self.cors()
            self.send_header("Content-Type", "text/plain; charset=utf-8")
            self.send_header("Content-Length", str(len(body)))
            self.end_headers()
            self.wfile.write(body)

        def do_OPTIONS(self) -> None:  # noqa: N802
            self.send_response(204)
            self.cors()
            self.send_header("Access-Control-Allow-Methods", "POST")
            self.send_header("Access-Control-Allow-Headers", "content-type")
            self.end_headers()

        def do_GET(self) -> None:  # noqa: N802
            if urlsplit(self.path).path == "/count":
                self.reply(200, str(count[0]).encode())
            else:
                self.reply(404)

        def do_POST(self) -> None:  # noqa: N802
            parts = urlsplit(self.path)
            if not ENVELOPE.match(parts.path):
                self.reply(404)
                return
            body = self.rfile.read(int(self.headers.get("Content-Length") or 0))
            with lock:
                count[0] += 1
                number = count[0]
            (out / f"{number:04d}.envelope").write_bytes(body)
            keys = sorted(parse_qs(parts.query))
            meta = f"path={parts.path}\nquery_keys={','.join(keys)}\norigin={self.headers.get('Origin', '')}\n"
            (out / f"{number:04d}.meta").write_text(meta, encoding="utf-8")
            self.reply(200)

        def log_message(self, fmt: str, *args) -> None:
            print(f"[fake-ingest] {self.command} {urlsplit(self.path).path} {fmt % args}", flush=True)

    return Ingest


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--bind", required=True)
    parser.add_argument("--port", type=int, required=True)
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--origin", action="append", default=[])
    options = parser.parse_args()
    options.out.mkdir(parents=True, exist_ok=True)
    server = ThreadingHTTPServer((options.bind, options.port), handler(options.out, set(options.origin)))
    print(f"[fake-ingest] listening on {options.bind}:{options.port} -> {options.out}", flush=True)
    server.serve_forever()


if __name__ == "__main__":
    main()
