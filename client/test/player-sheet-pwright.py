"""Every way to another player's data, with two characters in two Chrome tabs.

Ctrl + right click and 附近 → 属性 / 装备 / 资料 / 帮派, the team window, the
friend list, two quick clicks, and somebody who has left. Real pointer and key
input; a step passes when the page of the right player is drawn, or the text
that says why there is none. All steps run, so the report shows every button
that does nothing.
"""

from __future__ import annotations

import argparse
import importlib.util
import json
import subprocess
import time
from pathlib import Path

from gameplay_browser import GameBrowser
from gameplay_browser.driver import E2E_CHROME

_spec = importlib.util.spec_from_file_location(
    "player_menu_pwright", Path(__file__).with_name("player-menu-pwright.py")
)
menu = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(menu)
R, UI = menu.R, menu.UI
ME, PEER = "ExprActor", "ExprPeer"
# The buttons of the nearby window, from the top.
NEARBY = {"组队": 0, "好友": 2, "资料": 4, "属性": 6, "装备": 7, "帮派": 8}
TEAM = {"查看属性": 5, "查看座标": 6, "查看装备": 7}


def key(browser: GameBrowser, letter: str) -> None:
    code = {"code": f"Key{letter}", "key": letter.lower(), "windowsVirtualKeyCode": ord(letter)}
    menu.asyncio.run(
        menu._cdp(
            browser,
            [
                ("Input.dispatchKeyEvent", {"type": "keyDown", **code}),
                ("Input.dispatchKeyEvent", {"type": "keyUp", **code}),
            ],
        )
    )


def click(browser: GameBrowser, node: str) -> None:
    point = browser.ev(
        "(()=>{const n=" + R + ".ui_trace.nodes.find(n=>n.id===" + json.dumps(node) + ");"
        "if(!n)throw Error('not drawn: '+" + json.dumps(node) + ");"
        "const c=document.querySelector('#game').getBoundingClientRect(),"
        "s=Math.min(c.width/800,c.height/600);"
        "return [c.left+(c.width-800*s)/2+(n.rect.x+n.rect.width/2)/100*s,"
        "c.top+(c.height-600*s)/2+(n.rect.y+n.rect.height/2)/100*s];})()"
    )
    menu.mouse(browser, *point, "left")


def ui(browser: GameBrowser, *commands: str) -> None:
    for command in commands:
        browser.ev(f"(window.xlqy_ui({json.dumps(command, ensure_ascii=False)}),true)")
        time.sleep(0.3)


def open_window(browser: GameBrowser, window: str, letter: str) -> None:
    if window not in browser.ev(R + ".window.open"):
        key(browser, letter)
    menu.wait(browser, R + f".window.open.includes('{window}')", 20)


def shown(browser: GameBrowser) -> dict:
    return browser.ev(
        "(()=>{const r=" + R + ",u=r.window.user_data;return {open:r.window.open.includes('UserData'),"
        "name:u?.name??null,kind:u?.inspection_kind??null,notice:u?.notice??null,"
        "drawn:r.semantic_ids.filter(i=>i.startsWith('team.inspect-')||i.startsWith('userdata.')).length,"
        "guild:r.semantic_ids.includes('window.SeeGroup'),"
        "chat:r.chat.slice(-3).map(l=>l.text??JSON.stringify(l))};})()"
    )


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("base-url", "backend-url", "ws-url"):
        parser.add_argument(f"--{name}", required=True)
    parser.add_argument("--work-dir", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--guild", action="store_true", help="the other character has a guild")
    options = parser.parse_args()
    options.out.mkdir(parents=True, exist_ok=True)
    subprocess.run([E2E_CHROME, "start"], check=True, capture_output=True, text=True)
    peer, viewer = (GameBrowser((options.work_dir / role).resolve()) for role in ("peer", "viewer"))
    for browser in (peer, viewer):
        browser.work_dir.mkdir(parents=True, exist_ok=True)
    steps: dict[str, dict] = {}

    def step(label: str, press, passed, seconds: float = 8) -> None:
        """One button; `passed` looks at what the player sees."""
        state: dict = {}
        try:
            press()
            deadline = time.monotonic() + seconds
            while True:
                state = shown(viewer)
                if passed(state) or time.monotonic() > deadline:
                    break
                time.sleep(0.25)
            steps[label] = {"passed": bool(passed(state)), **state}
        except (AssertionError, RuntimeError, TimeoutError, subprocess.SubprocessError) as error:
            steps[label] = {"passed": False, "error": str(error)[:400], **state}
        name = f"{len(steps):02}.png"
        viewer.pw("screenshot", "--filename", str((options.out / name).resolve()))
        # Close it at once: the next window may cover its close button.
        if shown(viewer)["open"]:
            menu.close_window(viewer)

    def sheet(kind: str):
        return lambda s: s["open"] and s["name"] == PEER and s["kind"] == kind and s["drawn"] > 0

    def says(text: str):
        return lambda s: s["open"] and text in (s["notice"] or "") and s["drawn"] > 0

    def nearby(label: str) -> None:
        click(viewer, f"nearby.action.{NEARBY[label]}")

    def context(label: str) -> None:
        """Ctrl + right click on the other player, then an entry of the menu."""
        assert menu.open_menu(viewer, PEER, 0.0), "no menu"
        menu.mouse(viewer, *menu.menu_item(viewer, label), "left")

    def team(label: str) -> None:
        click(viewer, f"team.action.{TEAM[label]}")

    def peer_answers(command: str) -> None:
        """The other tab only runs while it is in front."""
        peer.activate()
        time.sleep(1.5)
        ui(peer, command)
        time.sleep(1)
        viewer.activate()
        time.sleep(1)

    error = None
    try:
        menu.open_player(peer, menu.game_url(options, "appearance-peer-account", PEER), PEER)
        menu.open_player(viewer, menu.game_url(options, "appearance-actor-account", ME), ME)
        viewer.activate()
        menu.wait(viewer, R + f".entities.some(e=>e.name==='{PEER}'&&e.has_sprite)")
        for label in ("属性", "装备"):
            step(f"右键菜单→{label}", lambda: context(label), sheet({"属性": "Attributes", "装备": "Equipment"}[label]))
        step("右键菜单→资料，不是好友", lambda: context("资料"), says("不是你的好友"))
        if options.guild:
            step("右键菜单→帮派", lambda: context("帮派"), lambda s: s["guild"])
            click(viewer, "window.SeeGroup.close")
        open_window(viewer, "Nearby", "W")
        click(viewer, "nearby.player.0")

        step("附近→属性", lambda: nearby("属性"), sheet("Attributes"))
        step("附近→装备", lambda: nearby("装备"), sheet("Equipment"))
        step("附近→资料，不是好友", lambda: nearby("资料"), says("不是你的好友"))
        step(
            "附近→装备，马上再点属性",
            lambda: (nearby("装备"), nearby("属性")),
            sheet("Attributes"),
        )
        if options.guild:
            step("附近→帮派", lambda: nearby("帮派"), lambda s: s["guild"])
            click(viewer, "window.SeeGroup.apply")
            peer.activate()
            time.sleep(1.5)
            asked = peer.ev(R + ".ui_trace.nodes.some(n=>JSON.stringify(n.paint??'').includes('" + ME + "'))")
            viewer.activate()
            time.sleep(1)
            steps["帮派窗口→加入，对方收到申请"] = {"passed": bool(asked)}
            assert not shown(viewer)["guild"], "加入 closes the guild window"
        else:
            step("附近→帮派，没有帮派", lambda: nearby("帮派"), lambda s: any("帮派" in t for t in s["chat"]))

        ui(viewer, "nearrow:0", "social:好友")
        peer_answers(f"friendinvite:accept:{ME}")
        step("附近→资料，是好友", lambda: nearby("资料"), sheet("Unspecified"))
        open_window(viewer, "Friend", "F")
        step("好友名单→点在线好友", lambda: click(viewer, "friend.entry.0"), sheet("Unspecified"))

        open_window(viewer, "Nearby", "W")
        ui(viewer, "team:New")
        time.sleep(1)
        nearby("组队")
        peer_answers(f"teaminvite:accept:{ME}")
        open_window(viewer, "Team", "D")
        click(viewer, "team.member.1")
        step("队伍→查看属性", lambda: team("查看属性"), sheet("Attributes"))
        step("队伍→查看座标", lambda: team("查看座标"), sheet("Coordinates"))
        step("队伍→查看装备", lambda: team("查看装备"), sheet("Equipment"))
        peer.pw("close")
        time.sleep(3)
        step("队伍→查看装备，对方已下线", lambda: team("查看装备"), says("已经下线"), 12)
    except Exception as caught:  # noqa: BLE001 - the report keeps what was reached
        error = f"{type(caught).__name__}: {caught}"[:3000]
        raise
    finally:
        failed = [label for label, row in steps.items() if not row["passed"]]
        report = {"status": "failed" if failed or error else "passed", "failed": failed, "error": error, "steps": steps}
        (options.out / "report.json").write_text(json.dumps(report, ensure_ascii=False, indent=1))
        for browser in (peer, viewer):
            try:
                browser.pw("close")
            except RuntimeError:
                pass
    assert not failed, json.dumps(report, ensure_ascii=False)


if __name__ == "__main__":
    main()
