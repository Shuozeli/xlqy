"""A login must not wait for browser storage that never answers.

On an iPad IndexedDB gave neither success nor error, and the game stood at
正在登录服务器 without opening its WebSocket. Here ``indexedDB.open`` never
answers either; the client must still log in and show the map.
"""

from __future__ import annotations

import argparse
import importlib.util
import json
import sys
from pathlib import Path
from urllib.parse import urlencode, urlparse

from gameplay_browser import GameBrowser

_spec = importlib.util.spec_from_file_location(
    "on_demand", Path(__file__).with_name("on-demand-assets-pwright.py")
)
on_demand = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(on_demand)


def main() -> None:
    parser = argparse.ArgumentParser()
    for name in ("--base-url", "--backend-url", "--ws-url", "--asset-base"):
        parser.add_argument(name, required=True)
    parser.add_argument("--work-dir", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    options = parser.parse_args()
    options.out.mkdir(parents=True, exist_ok=True)
    options.work_dir.mkdir(parents=True, exist_ok=True)
    query = {
        "locale": "zh",
        "asset-base": options.asset_base.rstrip("/"),
        "debug-simulation": "1",
        "ws-url": options.ws_url,
        "server-http-base": options.backend_url.rstrip("/"),
        "account": "catalogue-asset",
        "password": "dev",
        "char": "资产登录",
    }
    browser = GameBrowser(str(options.work_dir))
    browser.pw("open", "data:text/html,xlqy-silent-storage-e2e")
    origin = "{0.scheme}://{0.netloc}".format(urlparse(options.base_url))
    recorder = on_demand.Recorder(browser, options.out, origin, "--silent-storage")
    try:
        browser.pw("goto", options.base_url.rstrip("/") + "/?" + urlencode(query))
        on_demand.wait_map(browser, "杭州城")
        report = {"silent_opens": browser.ev("window.xlqySilentOpens||0")}
    finally:
        recorder.stop()
        browser.pw("close")
    # The client did ask the storage, so the login really went on without it.
    report["passed"] = report["silent_opens"] > 0
    (options.out / "report.json").write_text(json.dumps(report) + "\n", encoding="utf-8")
    print(json.dumps(report))
    if not report["passed"]:
        sys.exit("the client never opened IndexedDB")


if __name__ == "__main__":
    main()
