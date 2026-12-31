"""Ctrl+right-click another player and open 属性 and 装备 from the menu.

Real pointer and key input in two real Chrome tabs. The headless viewport gives
the source plane a fractional scale, so a menu anchored at a rounded plane point
lies up to half a source pixel away from the cursor that opened it.
"""

from __future__ import annotations

import argparse
import asyncio
import json
import os
import subprocess
import sys
import time
import urllib.request
from pathlib import Path
from urllib.parse import urlencode

import websockets

from gameplay_browser import GameBrowser
from gameplay_browser.driver import E2E_CHROME

R = "JSON.parse(window.xlqy_render())"
UI = "JSON.parse(window.xlqy_ui_state())"
HOLD = Path(__file__).with_name("cdp-hold-modifier.py")


async def _cdp(browser: GameBrowser, calls: list[tuple[str, dict]]) -> None:
    state = json.loads((browser.work_dir / ".pwright/state.json").read_text())
    with urllib.request.urlopen(f"{state['cdp_url'].rstrip('/')}/json") as response:
        targets = json.load(response)
    target = next(t for t in targets if t["id"] == state["target_id"])
    async with websockets.connect(target["webSocketDebuggerUrl"], max_size=None) as socket:
        for number, (method, params) in enumerate(calls, 1):
            await socket.send(json.dumps({"id": number, "method": method, "params": params}))
            while (reply := json.loads(await socket.recv())).get("id") != number:
                pass
            assert "error" not in reply, reply
            await asyncio.sleep(0.08)


def mouse(browser: GameBrowser, x: float, y: float, button: str, modifiers: int = 0) -> None:
    point = {"x": x, "y": y, "modifiers": modifiers}
    held = {"left": 1, "right": 2}[button]
    asyncio.run(
        _cdp(
            browser,
            [
                ("Input.dispatchMouseEvent", {"type": "mouseMoved", **point}),
                (
                    "Input.dispatchMouseEvent",
                    {"type": "mousePressed", "button": button, "buttons": held, "clickCount": 1, **point},
                ),
                (
                    "Input.dispatchMouseEvent",
                    {"type": "mouseReleased", "button": button, "buttons": 0, "clickCount": 1, **point},
                ),
            ],
        )
    )


def control(browser: GameBrowser, action: str) -> None:
    subprocess.run([sys.executable, str(HOLD), str(browser.work_dir), action], check=True)


def game_url(options: argparse.Namespace, account: str, character: str) -> str:
    query = {
        "asset-base": os.environ.get("XLQY_STATIC_ASSET_BASE", options.backend_url).rstrip("/"),
        "account": account,
        "password": "dev",
        "char": character,
        "debug-simulation": "1",
        "ws-url": options.ws_url,
        "server-http-base": options.backend_url.rstrip("/"),
    }
    return options.base_url.rstrip("/") + "/?" + urlencode(query)


def wait(browser: GameBrowser, expression: str, seconds: float = 300) -> None:
    """Wait for the page; the first load of the art takes minutes on a busy machine."""
    deadline = time.monotonic() + seconds
    while not browser.ev(expression):
        if time.monotonic() > deadline:
            raise TimeoutError(f"{expression}\n{browser.page_state()}")
        time.sleep(1)


def open_player(browser: GameBrowser, url: str, character: str) -> None:
    browser.pw("open", url)
    browser.wait("window.xlqy_ready===true")
    wait(
        browser,
        f"JSON.parse(window.xlqy_session_state()).screen==='Game'&&{R}.player.name==="
        + json.dumps(character),
    )
    wait(browser, f"(()=>{{const r={R};return r.player.sprite_drawn&&r.map.ready;}})()")


def peer_point(browser: GameBrowser, name: str) -> list[float]:
    """Viewport point on the peer's body, from its place in the zoomed world."""
    return browser.ev(
        "(()=>{const r=" + R + ",e=r.entities.find(e=>e.name===" + json.dumps(name) + ");"
        "const c=document.querySelector('#game').getBoundingClientRect(),"
        "s=Math.min(c.width/800,c.height/600)*r.camera.world_zoom;"
        "return [c.left+c.width/2+e.screen_x*s,c.top+c.height/2+(e.screen_y-30)*s];})()"
    )


def menu_item(browser: GameBrowser, label: str) -> list[float]:
    return browser.ev(
        "(()=>{const n=" + R + ".ui_trace.nodes.find(n=>/^hud\\.player-menu\\.\\d+$/.test(n.id)"
        "&&JSON.stringify(n.paint).includes(" + json.dumps(label, ensure_ascii=False) + "));"
        "if(!n)throw Error('menu item is not drawn');"
        "const c=document.querySelector('#game').getBoundingClientRect(),"
        "s=Math.min(c.width/800,c.height/600);"
        "return [c.left+(c.width-800*s)/2+(n.rect.x+n.rect.width/2)/100*s,"
        "c.top+(c.height-600*s)/2+(n.rect.y+n.rect.height/2)/100*s];})()"
    )


def close_window(browser: GameBrowser) -> None:
    """Click the window's own close button; it may cover the other player."""
    point = browser.ev(
        "(()=>{const n=" + R + ".ui_trace.nodes.find(n=>n.id==='window.UserData.close');"
        "const c=document.querySelector('#game').getBoundingClientRect(),"
        "s=Math.min(c.width/800,c.height/600);"
        "return [c.left+(c.width-800*s)/2+(n.rect.x+n.rect.width/2)/100*s,"
        "c.top+(c.height-600*s)/2+(n.rect.y+n.rect.height/2)/100*s];})()"
    )
    mouse(browser, *point, "left")
    wait(browser, "!" + R + ".window.open.includes('UserData')", 20)


def open_menu(browser: GameBrowser, name: str, jitter: float) -> dict | None:
    x, y = peer_point(browser, name)
    control(browser, "down")
    time.sleep(0.3)
    mouse(browser, x + jitter, y + jitter, "right", modifiers=2)
    # A busy machine draws few frames; the key is held until one took the click.
    deadline = time.monotonic() + 3
    while not browser.ev(UI + ".player_menu") and time.monotonic() < deadline:
        time.sleep(0.1)
    control(browser, "up")
    # It has to stay open, not only to appear.
    time.sleep(0.5)
    return browser.ev(UI + ".player_menu")


def x_outside(browser: GameBrowser) -> float:
    return browser.ev(
        "(()=>{const c=document.querySelector('#game').getBoundingClientRect(),"
        "s=Math.min(c.width/800,c.height/600);return c.left+(c.width-800*s)/2+200*s;})()"
    )


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("base-url", "backend-url", "ws-url"):
        parser.add_argument(f"--{name}", required=True)
    parser.add_argument("--work-dir", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    options = parser.parse_args()
    options.out.mkdir(parents=True, exist_ok=True)
    subprocess.run([E2E_CHROME, "start"], check=True, capture_output=True, text=True)
    browsers = [GameBrowser((options.work_dir / role).resolve()) for role in ("peer", "viewer")]
    for browser in browsers:
        browser.work_dir.mkdir(parents=True, exist_ok=True)
    peer, viewer = browsers
    evidence: dict = {"status": "running", "menu_stays_open": [], "windows": {}}
    try:
        open_player(peer, game_url(options, "appearance-peer-account", "ExprPeer"), "ExprPeer")
        open_player(viewer, game_url(options, "appearance-actor-account", "ExprActor"), "ExprActor")
        viewer.activate()
        wait(viewer, R + ".entities.some(e=>e.name==='ExprPeer'&&e.has_sprite)")
        # One source pixel is 1.2 CSS px here: these offsets cover every rounding.
        for jitter in (0.0, 0.25, 0.5, 0.75, 1.0, 1.25):
            menu = open_menu(viewer, "ExprPeer", jitter)
            evidence["menu_stays_open"].append(bool(menu) and menu["name"] == "ExprPeer")
            # Beside the menu, on the drawn plane.
            mouse(viewer, x_outside(viewer), 250, "right")
            viewer.wait(UI + ".player_menu===null")
        for label, kind in (("属性", "Attributes"), ("装备", "Equipment")):
            open_menu(viewer, "ExprPeer", 0.0)
            mouse(viewer, *menu_item(viewer, label), "left")
            wait(viewer, R + ".window.user_data?.name==='ExprPeer'&&" + R
                 + ".window.user_data.inspection_kind===" + json.dumps(kind), 20)
            evidence["windows"][kind] = viewer.ev(
                "(()=>{const r=" + R + ",u=r.window.user_data;"
                "return {user_data:u||null,open:r.window.open,chat:r.chat.slice(-4),"
                "drawn:r.semantic_ids.filter(i=>i.startsWith('team.inspect-')).length};})()"
            )
            viewer.pw("screenshot", "--filename", str((options.out / f"{kind}.png").resolve()))
            close_window(viewer)
        evidence["status"] = (
            "passed"
            if all(evidence["menu_stays_open"])
            and all(
                (row["user_data"] or {}).get("name") == "ExprPeer"
                and row["user_data"]["inspection_kind"] == kind
                and row["drawn"] > 0
                and (kind != "Equipment" or len([i for i in row["user_data"]["equipment"] if i]) == 2)
                for kind, row in evidence["windows"].items()
            )
            else "failed"
        )
    except Exception as error:
        evidence["canvas"] = viewer.ev(
            "(()=>{const c=document.querySelector('#game').getBoundingClientRect();"
            "return {rect:[c.left,c.top,c.width,c.height],menu:" + UI + ".player_menu,"
            "trace:" + R + ".ui_trace.nodes.filter(n=>n.id.startsWith('hud.player-menu')).map(n=>[n.id,n.rect])};})()"
        )
        evidence.update(status="failed", error=f"{type(error).__name__}: {error}"[:3000])
        raise
    finally:
        (options.out / "report.json").write_text(json.dumps(evidence, ensure_ascii=False, indent=2))
        for browser in browsers:
            try:
                browser.pw("close")
            except RuntimeError:
                pass
    assert evidence["status"] == "passed", evidence


if __name__ == "__main__":
    main()
