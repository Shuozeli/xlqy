"""Summaries of a CDP network recording (see ``cdp-network-recorder.mjs``).

The recorder writes JSONL: ``start`` lines when a request begins and
``done`` lines when it finishes or fails. A scenario marks phase boundaries
with wall-clock milliseconds; each finished request belongs to the phase in
which it *started*.
"""

from __future__ import annotations

import json
import os
from dataclasses import dataclass
from pathlib import Path
from urllib.parse import unquote, urlparse

ACTOR_ROOTS = ("enemies", "npcs", "pets", "mounts", "player", "summons")


def category(url: str) -> str:
    """The asset family a request belongs to, from its URL path."""
    path = unquote(urlparse(url).path)
    if "/assets/" not in path:
        if path.endswith((".wasm", ".js", ".html")) or path.endswith("/"):
            return "client"
        return "server"
    rest = path.split("/assets/", 1)[1]
    root = rest.split("/", 1)[0]
    if root == "maps":
        return "map"
    if root == "tiles":
        return "tiles"
    if root == "img":
        return "scene"
    if root in ACTOR_ROOTS:
        return "actors"
    if root == "skills":
        return "skills"
    if root == "audio":
        return "audio"
    if root in ("ui", "items", "png", "data", "fonts"):
        return "ui"
    return "other"


def tile_map(url: str) -> str | None:
    """The source map a tile request belongs to (``tiles/<map>/...``)."""
    path = unquote(urlparse(url).path)
    if "/assets/tiles/" not in path:
        return None
    return path.split("/assets/tiles/", 1)[1].split("/", 1)[0]


def read_events(path: Path) -> list[dict]:
    events = []
    for line in path.read_text(encoding="utf-8").splitlines():
        if not line.strip():
            continue
        value = json.loads(line)
        if "kind" in value:
            events.append(value)
    return events


def in_flight(events: list[dict]) -> int:
    # A `blob:` start is the page opening its own worker script (the image
    # decode workers); Chrome reports its end to the worker, not to the page.
    started = {
        event["id"]
        for event in events
        if event["kind"] == "start" and not event.get("url", "").startswith("blob:")
    }
    done = {event["id"] for event in events if event["kind"] == "done"}
    return len(started - done)


def last_activity(events: list[dict]) -> int:
    # HTTP only: the game WebSocket (`ws_in`) never goes quiet (heartbeats).
    return max((event["t"] for event in events if event["kind"] in ("start", "done")), default=0)


@dataclass(frozen=True)
class Phase:
    name: str
    start_ms: int
    end_ms: int


def load_pack_report(path: str | os.PathLike | None) -> dict[str, str]:
    """``packs/<hash>.xpk`` -> owning directory, from the test-only report of
    ``export_web_assets.py --pack --report`` (empty without one)."""
    if not path:
        return {}
    report = json.loads(Path(path).read_text(encoding="utf-8"))
    return {name: info["directory"] for name, info in report["packs"].items()}


def resolve_packs(url: str, packs: dict[str, str]) -> str:
    """A pack URL as a URL inside its directory, so families and tile maps
    stay attributable on a packed origin; other URLs unchanged."""
    parsed = urlparse(url)
    path = unquote(parsed.path)
    if "/assets/packs/" not in path:
        return url
    prefix, name = path.split("/assets/", 1)
    directory = packs.get(name)
    if directory is None:
        return url
    return f"{parsed.scheme}://{parsed.netloc}{prefix}/assets/{directory}/{name}"


def asset_key(url: str) -> str:
    """The file a URL names whatever origin served it: the path from
    ``/assets/`` on, since a mirror may mount the tree elsewhere (such as
    ``/web/assets/``); other URLs unchanged."""
    path = unquote(urlparse(url).path)
    index = path.find("/assets/")
    return path[index:] if index >= 0 else url


def media_switch(event: dict) -> bool:
    """An aborted read of a page-local ``blob:`` URL (a music track change)."""
    return bool(event.get("failed")) and str(event.get("url", "")).startswith("blob:")


def summarize(events: list[dict], phase: Phase, packs: dict[str, str] | None = None) -> dict:
    """Request count, transferred bytes and per-family totals of a phase.
    ``packs`` (see ``load_pack_report``) attributes pack requests to their
    directory; shard requests (``assets/index/``) count as ``other``."""
    packs = packs or {}
    done = [
        {**event, "url": resolve_packs(event["url"], packs), "raw_url": event["url"]}
        for event in events
        if event["kind"] == "done" and phase.start_ms <= event["start"] < phase.end_ms
    ]
    families: dict[str, dict[str, int]] = {}
    for event in done:
        family = families.setdefault(category(event["url"]), {"requests": 0, "bytes": 0})
        family["requests"] += 1
        family["bytes"] += int(event.get("bytes") or 0)
    assets = [event for event in done if "/assets/" in urlparse(event["url"]).path]
    # The client aborts a request that misses its deadline and fetches it
    # again (package_source/fetch.rs); on a local HTTP/1.1 origin a small file
    # can queue behind large packs that long. An aborted request whose file
    # arrived in the same phase is a retry: no failure, no second download.
    # The retry may come from a mirror origin, so files match by asset path.
    succeeded = {
        asset_key(event["url"])
        for event in done
        if not event.get("failed") and 200 <= int(event.get("status") or 0) < 400
    }
    # Media elements stream audio with range requests; every other asset
    # must be downloaded at most once per page.
    fetched = [
        event["url"]
        for event in assets
        if category(event["url"]) != "audio" and not event.get("failed")
    ]
    largest = sorted(done, key=lambda event: -(event.get("bytes") or 0))[:8]
    return {
        "phase": phase.name,
        "start_ms": phase.start_ms,
        "end_ms": phase.end_ms,
        "duration_ms": phase.end_ms - phase.start_ms,
        "requests": len(done),
        "bytes": sum(int(event.get("bytes") or 0) for event in done),
        "asset_requests": len(assets),
        "asset_bytes": sum(int(event.get("bytes") or 0) for event in assets),
        "duplicate_asset_requests": len(fetched) - len(set(fetched)),
        "pack_requests": sum(1 for e in done if "/assets/packs/" in e["raw_url"]),
        "shard_requests": sum(1 for e in done if "/assets/index/" in e["raw_url"]),
        "json_requests": [
            event["url"] for event in done if urlparse(event["url"]).path.lower().endswith(".json")
        ],
        "failed": [
            event["url"]
            for event in done
            if event.get("failed")
            and asset_key(event["url"]) not in succeeded
            and not media_switch(event)
        ],
        # The audio element cancels its read of the in-memory title track
        # when the town music starts (login, relog): a page-local `blob:`
        # read, nothing was downloading.
        "media_switches": [event["url"] for event in done if media_switch(event)],
        "retried": [
            event["url"]
            for event in done
            if event.get("failed") and asset_key(event["url"]) in succeeded
        ],
        "not_ok": [
            [event["url"], event.get("status")]
            for event in done
            if not event.get("failed") and not 200 <= int(event.get("status") or 0) < 400
        ],
        "families": dict(sorted(families.items())),
        "tile_maps": sorted({m for m in (tile_map(e["url"]) for e in done) if m}),
        "largest": [
            [unquote(urlparse(event["url"]).path), int(event.get("bytes") or 0)]
            for event in largest
        ],
    }


def package_totals(assets_dir: Path) -> dict:
    """Files and bytes a full download of ``assets/`` would transfer."""
    files = 0
    size = 0
    for root, _dirs, names in os.walk(assets_dir):
        for name in names:
            if name.endswith(".json"):
                continue  # never served
            files += 1
            size += (Path(root) / name).stat().st_size
    return {"files": files, "bytes": size}
