"""万兽仙坛 in a page that stays open over a server restart (2026-12-28).

Each call makes one single and one ten pull in the page that
`reconnect-pwright.py login` left in the game, and requires both results on
screen. The Rust test restarts the server between two calls; the first one
after it must not show an old result again.
"""

from __future__ import annotations

import argparse
import json
import time
from pathlib import Path

from gameplay_browser import GameBrowser

ALTAR = "hud.v3-shortcuts.altar"
RECONNECTED = "断线重连成功……"
NODES = "(JSON.parse(window.xlqy_render()).ui_trace?.nodes||[])"
SPINNING = "v3.gacha.skip-now"
ONE = "v3.gacha.reveal.close"
TEN = "v3.gacha.ten.close"


def shown(identifier: str) -> str:
    return f"{NODES}.some(n=>n.id==={json.dumps(identifier)}&&n.rect)"


def seen(browser: GameBrowser) -> dict:
    """What a failure needs: the window, the 天兽令 left and the last messages."""
    return browser.ev(
        "(()=>{const r=JSON.parse(window.xlqy_render());return {"
        "nodes:(r.ui_trace?.nodes||[]).map(n=>n.id).filter(i=>i.startsWith('v3.gacha')&&!i.includes('slot')),"
        "tokens:r.inventory_state.bag.filter(i=>i.name==='天兽令'),"
        "chat:(r.chat||[]).slice(-6)};})()"
    )


def pull(browser: GameBrowser, button: str, result: str) -> None:
    """Press a pull button; its result opens and is put away again."""
    browser.click(button)
    browser.wait(shown(result), 20000)
    browser.click(result)
    browser.wait(f"!({shown(result)})", 10000)


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--reconnected", action="store_true", help="the server was restarted")
    parser.add_argument("--work-dir", type=Path, required=True)
    parser.add_argument("--shot", type=Path, required=True)
    options = parser.parse_args()
    browser = GameBrowser(options.work_dir.resolve())
    try:
        if options.reconnected:
            browser.wait(
                "(()=>{const s=JSON.parse(window.xlqy_session_state());"
                f"return s.screen==='Game'&&s.status==={json.dumps(RECONNECTED)};}})()"
            )
            browser.ready()
        browser.click(ALTAR)
        browser.wait(shown("v3.gacha.pull"), 10000)
        time.sleep(1.5)  # an old result would have begun to turn the wheel
        for old in (SPINNING, ONE, TEN):
            assert not browser.ev(shown(old)), f"{old} without a pull"
        pull(browser, "v3.gacha.pull", ONE)
        pull(browser, "v3.gacha.pull10", TEN)
        browser.click("v3.gacha.history")
        browser.wait(shown("v3.gacha.history.close"), 10000)
    except Exception:
        print(json.dumps(seen(browser), ensure_ascii=False))
        raise
    finally:
        browser.pw("screenshot", "--filename", str(options.shot.resolve()))
    browser.click("v3.gacha.history.close")
    # An open window asks for no new state after a reconnect; opening it does.
    browser.click("v3.gacha.close")


if __name__ == "__main__":
    main()
