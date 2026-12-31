"""The static login catalogue comes from the asset origin, not the socket.

Through the real browser client (CDP Network events of the task-owned tab,
HTTP cache disabled, the origin's persistent asset store cleared first):

1. first login  - a fresh account logs in and enters 杭州城: the client
                  fetches ``catalogue/<locale>.fbs`` over HTTP, and the game
                  WebSocket carries no ~1.9 MB ``S2cCatalogue`` frame;
2. second login - the page is reloaded and logs in again: the catalogue
                  comes from the persistent asset store (no HTTP request
                  for it) and the WebSocket again carries no catalogue.

A web build of an older release has an older catalogue. Its first login gets
the server's own one over the socket, once; the second login gets none.

Both logins must reach the game (map ready, player sprite drawn). The report
lists per phase the catalogue requests, the WebSocket inbound bytes, frames
and largest frame.
"""

from __future__ import annotations

import argparse
import importlib.util
import json
import sys
from pathlib import Path
from urllib.parse import urlencode, urlparse
from urllib.request import urlopen

from gameplay_browser import GameBrowser
from gameplay_browser.asset_traffic import Phase

_spec = importlib.util.spec_from_file_location(
    "on_demand", Path(__file__).with_name("on-demand-assets-pwright.py")
)
on_demand = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(on_demand)

PASSWORD = "dev"
ACCOUNT = "catalogue-asset"
CHARACTER = "资产登录"
CITY = "杭州城"
# The in-band catalogue is ~1.9 MB; every other entry frame is under 20 KB.
MAX_WS_FRAME_BYTES = 100_000
MAX_WS_ENTRY_BYTES = 200_000
# One whole catalogue on the socket (about 540 KB compressed): what a client of
# an older release gets once, because its asset is not this program's.
MAX_WS_ENTRY_BYTES_WITH_CATALOGUE = 750_000


def page_url(options: argparse.Namespace) -> str:
    query = {
        "locale": options.locale,
        "asset-base": options.asset_base.rstrip("/"),
        "debug-simulation": "1",
        "ws-url": options.ws_url,
        "server-http-base": options.backend_url.rstrip("/"),
        "account": ACCOUNT,
        "password": PASSWORD,
        "char": CHARACTER,
    }
    return options.base_url.rstrip("/") + "/?" + urlencode(query)


def summarize(events: list[dict], phase: Phase, catalogue_path: str) -> dict:
    inside = [event for event in events if phase.start_ms <= event["t"] < phase.end_ms]
    http = [event for event in inside if event["kind"] == "done"]
    ws = [event for event in inside if event["kind"] == "ws_in"]
    catalogue = [event for event in http if catalogue_path in event["url"]]
    return {
        "catalogue_requests": [
            {"url": event["url"], "status": event["status"], "bytes": event["bytes"]}
            for event in catalogue
        ],
        "http_requests": len(http),
        "ws_frames": len(ws),
        "ws_bytes": sum(event["bytes"] for event in ws),
        "ws_largest_frame": max((event["bytes"] for event in ws), default=0),
    }


def run(options: argparse.Namespace, browser: GameBrowser, report: dict) -> None:
    origin = "{0.scheme}://{0.netloc}".format(urlparse(options.base_url))
    browser.pw("open", "data:text/html,xlqy-catalogue-e2e")
    recorder = on_demand.Recorder(browser, options.out, origin)
    phases: list[Phase] = []
    try:
        for name in ("first_login", "second_login"):
            started = on_demand.now_ms()
            browser.pw("goto", page_url(options))
            on_demand.wait_map(browser, CITY)
            browser.activate()
            ended = recorder.wait_quiet()
            phases.append(Phase(name, started, ended))
            report.setdefault("renders", {})[name] = on_demand.render_evidence(browser)
            browser.pw("screenshot", "--filename", str(options.out / f"{name}.png"))
    finally:
        recorder.stop()
    events = recorder.events()
    path = "catalogue/zh-cn.fbs" if options.locale == "zh" else "catalogue/en.fbs"
    report["phases"] = {phase.name: summarize(events, phase, path) for phase in phases}
    with urlopen(f"{options.asset_base.rstrip('/')}/assets/{path}", timeout=30) as served:
        report["asset_is_current"] = served.read() == options.current_catalogue.read_bytes()


def assess(report: dict) -> dict:
    first, second = report["phases"]["first_login"], report["phases"]["second_login"]
    most = MAX_WS_ENTRY_BYTES if report["asset_is_current"] else MAX_WS_ENTRY_BYTES_WITH_CATALOGUE
    checks = {
        "first_login_fetched_the_asset": any(
            request["status"] == 200 for request in first["catalogue_requests"]
        ),
        "second_login_used_the_store": not second["catalogue_requests"],
        "no_in_band_catalogue": all(
            phase["ws_largest_frame"] < MAX_WS_FRAME_BYTES for phase in (first, second)
        ),
        "small_entry": first["ws_bytes"] < most and second["ws_bytes"] < MAX_WS_ENTRY_BYTES,
        "entered_and_drawn": all(
            render["player"]["sprite_drawn"] for render in report["renders"].values()
        ),
    }
    checks["passed"] = all(checks.values())
    return checks


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--base-url", required=True)
    parser.add_argument("--backend-url", required=True)
    parser.add_argument("--ws-url", required=True)
    parser.add_argument("--asset-base", required=True)
    parser.add_argument("--current-catalogue", type=Path, required=True)
    parser.add_argument("--work-dir", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--locale", choices=["zh", "en"], default="zh")
    options = parser.parse_args()
    options.out.mkdir(parents=True, exist_ok=True)
    options.work_dir.mkdir(parents=True, exist_ok=True)
    browser = GameBrowser(str(options.work_dir))
    report: dict = {"scenario": "catalogue-asset-pwright", "status": "running"}
    try:
        run(options, browser, report)
        report["checks"] = assess(report)
        report["status"] = "passed" if report["checks"]["passed"] else "failed"
    except Exception as error:  # noqa: BLE001 - recorded, then re-raised
        report.update(status="failed", error=repr(error))
        raise
    finally:
        (options.out / "report.json").write_text(
            json.dumps(report, ensure_ascii=False, indent=2) + "\n", encoding="utf-8"
        )
        try:
            browser.pw("close")
        except RuntimeError:
            pass
    print(json.dumps(report, ensure_ascii=False, indent=2))
    if report["status"] != "passed":
        sys.exit(f"checks failed: {json.dumps(report['checks'])}")


if __name__ == "__main__":
    main()
