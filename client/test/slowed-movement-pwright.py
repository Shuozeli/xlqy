"""Run and jump through monsters that cast 减速, with real pointer input.

Regression for the 2026-12-16 report "a slowed hero keeps snapping back". The
hero stands in 试炼幻境, where 紫薇仙子 and others slow on hit. It lets itself
be hit, then clicks the ground and Alt+clicks jumps until well after the slow.
The Rust harness reads the server log and fails when an honest step or jump was
refused; this script fails when the hero was never slowed or never jumped, so
that an empty run cannot pass.
"""

from __future__ import annotations

import argparse
import asyncio
import json
import math
import random
import subprocess
import time
import urllib.request
from pathlib import Path
from urllib.parse import urlencode

import websockets

from gameplay_browser import GameBrowser
from gameplay_browser.driver import E2E_CHROME

R = "JSON.parse(window.xlqy_render())"
NAME = "减速甲"
ALT = 1
# One sample per painted frame. Whether the server pulled the hero back is read
# from its log: the corrections are a few dozen units, too small to tell from
# a late frame here.
RECORD = (
    "(()=>{const s=window.__slowed={slows:0,slowed_frames:0,frames:0,jumps:0};"
    "let air=false,slow=false;"
    "const f=()=>{const r=JSON.parse(window.xlqy_render());s.frames++;"
    "const now=JSON.stringify(r.ui_trace).includes('变速');"
    "if(now){s.slowed_frames++;if(!slow)s.slows++;}slow=now;window.__slow=now;"
    "const jump=r.player.action==='跳跃';if(jump&&!air)s.jumps++;air=jump;"
    "requestAnimationFrame(f);};requestAnimationFrame(f);return true;})()"
)


async def pointer(browser: GameBrowser, clicks) -> None:
    state = json.loads((browser.work_dir / ".pwright/state.json").read_text())
    with urllib.request.urlopen(f"{state['cdp_url'].rstrip('/')}/json") as response:
        target = next(t for t in json.load(response) if t["id"] == state["target_id"])
    async with websockets.connect(target["webSocketDebuggerUrl"], max_size=None) as socket:
        number = 0

        async def call(method: str, params: dict) -> dict:
            nonlocal number
            number += 1
            await socket.send(json.dumps({"id": number, "method": method, "params": params}))
            while (reply := json.loads(await socket.recv())).get("id") != number:
                pass
            assert "error" not in reply, reply
            return reply["result"]

        async def slowed() -> bool:
            result = await call("Runtime.evaluate", {"expression": "window.__slow===true"})
            return result["result"]["value"]

        async for x, y, jump in clicks(slowed):
            modifiers = ALT if jump else 0
            key = {"key": "Alt", "code": "AltLeft", "windowsVirtualKeyCode": 18}
            if jump:
                await call("Input.dispatchKeyEvent", {"type": "rawKeyDown", "modifiers": ALT, **key})
                await asyncio.sleep(0.05)
            point = {"x": x, "y": y, "modifiers": modifiers}
            await call("Input.dispatchMouseEvent", {"type": "mouseMoved", **point})
            press = {"button": "left", "clickCount": 1, **point}
            await call("Input.dispatchMouseEvent", {"type": "mousePressed", "buttons": 1, **press})
            await asyncio.sleep(0.05)
            await call("Input.dispatchMouseEvent", {"type": "mouseReleased", "buttons": 0, **press})
            if jump:
                await call("Input.dispatchKeyEvent", {"type": "keyUp", "modifiers": 0, **key})


def restless(seconds: float, box: list[float]):
    """Wait to be slowed, then five seconds of short walks and jumps, over and over."""
    rng = random.Random(16)
    left, top, scale = box

    async def clicks(slowed):
        until = time.monotonic() + seconds
        next_jump = 0.0
        while time.monotonic() < until:
            # A new place now and then, in case no caster stands here.
            patience = time.monotonic() + 6
            while not await slowed() and time.monotonic() < patience:
                await asyncio.sleep(0.05)
            burst = time.monotonic() + 5
            while time.monotonic() < burst:
                angle = rng.uniform(0, 2 * math.pi)
                jump = time.monotonic() >= next_jump
                reach = 150 if jump else rng.uniform(70, 190)
                yield (
                    left + (400 + reach * math.cos(angle)) * scale,
                    top + (300 + reach * 0.5 * math.sin(angle)) * scale,
                    jump,
                )
                if jump:
                    next_jump = time.monotonic() + 3.5
                await asyncio.sleep(rng.uniform(0.25, 0.7))

    return clicks


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("--base-url", "--backend-url", "--ws-url", "--asset-base"):
        parser.add_argument(name, required=True)
    parser.add_argument("--work-dir", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--seconds", type=float, default=90)
    options = parser.parse_args()
    options.work_dir.mkdir(parents=True, exist_ok=True)
    options.out.mkdir(parents=True, exist_ok=True)
    subprocess.run([E2E_CHROME, "start"], check=True, capture_output=True, text=True)
    browser = GameBrowser(options.work_dir.resolve())
    query = {
        "asset-base": options.asset_base.rstrip("/"), "debug-simulation": "1",
        "ws-url": options.ws_url, "server-http-base": options.backend_url.rstrip("/"),
        "account": "slowed-account", "password": "dev", "char": NAME,
    }
    try:
        browser.pw("open", options.base_url.rstrip("/") + "/?" + urlencode(query))
        browser.wait(
            "(()=>{const s=JSON.parse(window.xlqy_session_state()),r=" + R
            + ";return s.screen==='Game'&&r.map.ready&&r.player.sprite_drawn;})()",
            300000,
        )
        browser.activate()
        browser.ev(RECORD)
        box = browser.ev(
            "(()=>{const c=document.querySelector('#game').getBoundingClientRect(),"
            "s=Math.min(c.width/800,c.height/600);"
            "return [c.left+(c.width-800*s)/2,c.top+(c.height-600*s)/2,s];})()"
        )
        asyncio.run(pointer(browser, restless(options.seconds, box)))
        report = browser.ev("window.__slowed")
        report["player"] = browser.ev(R + ".player")
        report["hud"] = browser.ev(R + ".hud")
        (options.out / "report.json").write_text(
            json.dumps(report, ensure_ascii=False, indent=2) + "\n", encoding="utf-8"
        )
        assert report["slows"] >= 3 and report["jumps"] >= 3, report
    finally:
        try:
            browser.pw("close")
        except RuntimeError:
            pass


if __name__ == "__main__":
    main()
