"""Create and enter the game with a Chinese name typed through a browser IME.

The page is driven through the task-owned Pwright/Chrome CDP session. Real
pointer clicks focus the source name field; the composition itself uses the
Chrome DevTools `Input.imeSetComposition` + `Input.insertText` pair, the same
primitives Chrome's own IME tests use, so the text reaches the game only
through the browser's composition events. A plain `insertText` and a real
`paste` editing command are checked on the chat input once in game.

Run (fresh account each time):
  uv run --with websockets python client/test/chinese-name-ime-pwright.py \
    --url 'http://<full-tailscale-host>:<page-port>/<route>/?server-port=<p>&asset-base=...&debug-simulation=1' \
    --work-dir .artifacts/chinese-name-ime-FRESH/pwright --out .artifacts/chinese-name-ime-FRESH/evidence
"""

from __future__ import annotations

import argparse
import asyncio
import itertools
import json
import subprocess
import sys
import uuid
from pathlib import Path
from urllib.parse import urlsplit

import websockets

sys.path.insert(0, str(Path(__file__).resolve().parent))
from gameplay_browser import GameBrowser  # noqa: E402
from gameplay_browser.driver import E2E_CHROME, DEFAULT_CDP_ENDPOINT  # noqa: E402

CDP = DEFAULT_CDP_ENDPOINT
SESSION = "JSON.parse(window.xlqy_session_state())"
AGENT_FOCUSED = "document.activeElement?.id==='xlqy-ime-agent'"


class RawCdp:
    """One DevTools page socket for Input domain commands Pwright lacks."""

    def __init__(self, work_dir: Path):
        state = json.loads((work_dir / ".pwright/state.json").read_text())
        self.url = f"ws://{urlsplit(CDP).netloc}/devtools/page/{state['target_id']}"
        self.ids = itertools.count(1)

    async def _send(self, socket, method: str, params: dict) -> dict:
        message_id = next(self.ids)
        await socket.send(json.dumps({"id": message_id, "method": method, "params": params}))
        while True:
            reply = json.loads(await socket.recv())
            if reply.get("id") == message_id:
                if "error" in reply:
                    raise RuntimeError(f"{method}: {reply['error']}")
                return reply.get("result", {})

    def run(self, *commands: tuple[str, dict]) -> list[dict]:
        async def go():
            async with websockets.connect(self.url, max_size=None) as socket:
                return [await self._send(socket, method, params) for method, params in commands]

        return asyncio.run(go())

    def compose(self, preedit: str, commit: str) -> None:
        self.run(
            ("Input.imeSetComposition", {"text": preedit, "selectionStart": len(preedit),
                                          "selectionEnd": len(preedit)}),
            ("Input.insertText", {"text": commit}),
        )


def type_ascii(browser: GameBrowser, text: str) -> None:
    for character in text:
        browser.pw("press", character)


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--url", required=True)
    parser.add_argument("--work-dir", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    args = parser.parse_args()
    assert "debug-simulation=1" in args.url, "use an isolated debug-simulation server"
    assert not args.out.exists() and not args.work_dir.exists(), "preserve previous evidence"
    args.out.mkdir(parents=True)
    args.work_dir.mkdir(parents=True)
    subprocess.run([E2E_CHROME, "start"], check=True, capture_output=True, text=True)
    subprocess.run([E2E_CHROME, "status"], check=True, capture_output=True, text=True)

    browser = GameBrowser(args.work_dir.resolve(), CDP)
    account = "ime" + uuid.uuid4().hex[:8]
    # Names are unique server-wide: suffix two random GB2312 hanzi.
    pool = "天地玄黄宇宙洪荒日月盈昃辰宿列张寒来暑往秋收冬藏"
    suffix = "".join(pool[byte % len(pool)] for byte in uuid.uuid4().bytes[:2])
    name = "云游侠" + suffix  # 10 GBK bytes, 5 hanzi
    report: dict = {"passed": False, "account": account, "name": name, "steps": {}}
    steps = report["steps"]
    try:
        # Arrange: register a fresh account with direct key input (the source
        # login keeps the IME closed, so the agent must not take focus there).
        browser.pw("open", args.url)
        browser.wait("window.xlqy_ready===true && document.visibilityState==='visible'")
        browser.websocket_preflight()
        browser.forget_remembered_login()
        browser.click("session.login.clear")
        browser.click("session.login.account")
        type_ascii(browser, account)
        steps["login_agent_focused"] = browser.ev(AGENT_FOCUSED)
        # Root-cause probe: with DOM focus on the <canvas> (the only state the
        # client had before the text agent), a composition reaches nothing.
        cdp = RawCdp(args.work_dir.resolve())
        cdp.compose("ceshi", "测试")
        cdp.run(("Input.insertText", {"text": "插入"}))
        browser.settle_paint()
        steps["login_account_after_canvas_ime"] = browser.ev(f"{SESSION}.account")
        browser.click("session.login.password")
        type_ascii(browser, "playpass")
        browser.register(account, "playpass")
        browser.wait(f"{SESSION}.screen==='CharacterSelect'")
        browser.click("session.character-select.create")
        browser.wait(f"{SESSION}.screen==='CharacterCreate'")
        browser.click("session.character-create.choice.taoist-female")
        browser.click("session.character-create.name")
        browser.wait(AGENT_FOCUSED)

        # Act 1: two IME compositions, the second after a pinyin preedit
        # update, exactly as an input method commits candidate words.
        cdp.run(("Input.imeSetComposition", {"text": "y", "selectionStart": 1, "selectionEnd": 1}))
        cdp.compose("yunyouxia", "云游侠")
        cdp.compose("xx", suffix)
        browser.wait(f"{SESSION}.new_character_name==={json.dumps(name)}")
        steps["create_name_after_ime"] = browser.ev(f"{SESSION}.new_character_name")
        browser.pw("screenshot", "--filename", str(args.out / "01-create-ime-name.png"))

        # Act 2: submit through the real 创建 button and enter the game.
        browser.click("session.character-create.confirm")
        browser.wait(f"{SESSION}.screen==='Game'")
        # Sprite readiness depends on the package-asset source, which is not
        # what this test exercises; record it rather than gate on it.
        steps["render_gate"] = browser.ev(
            "(()=>{const r=JSON.parse(window.xlqy_render());return {map_ready:r.map.ready,"
            "player_sprite:r.player.sprite_drawn,actors:r.actor_sprites};})()"
        )
        steps["lobby_names"] = browser.ev(f"{SESSION}.characters.map(c=>c.name)")
        steps["player_name"] = browser.ev("JSON.parse(window.xlqy_render()).player.name")
        browser.pw("screenshot", "--filename", str(args.out / "02-in-game.png"))

        # Act 3: chat input takes a plain insertText and a real paste command.
        browser.pw("press", "Alt+3")
        browser.wait("JSON.parse(window.xlqy_ui_state()).chat_channel==='附近'")
        browser.click("hud.chat.input")
        browser.wait(AGENT_FOCUSED + " && JSON.parse(window.xlqy_ui_state()).chat_focus==='Draft'")
        cdp.run(("Input.insertText", {"text": "你好"}))
        browser.wait("JSON.parse(window.xlqy_ui_state()).chat_draft==='你好'")
        # Fill the system clipboard from a user-gesture copy of a scratch
        # textarea, then send the real paste editing command.
        copied = cdp.run(("Runtime.evaluate", {
            "expression": "(()=>{const a=document.activeElement;const t=document.createElement('textarea');"
                          "t.value='仙侣';document.body.appendChild(t);t.select();"
                          "const ok=document.execCommand('copy');t.remove();a.focus();return ok;})()",
            "userGesture": True, "returnByValue": True}))[0]
        steps["clipboard_copy"] = copied.get("result", {}).get("value")
        browser.wait(AGENT_FOCUSED)
        modifier = 4 if sys.platform == "darwin" else 2
        cdp.run(
            ("Input.dispatchKeyEvent", {"type": "rawKeyDown", "key": "v", "code": "KeyV",
                                        "windowsVirtualKeyCode": 86, "modifiers": modifier,
                                        "commands": ["paste"]}),
            ("Input.dispatchKeyEvent", {"type": "keyUp", "key": "v", "code": "KeyV",
                                        "windowsVirtualKeyCode": 86, "modifiers": modifier}),
        )
        browser.wait("JSON.parse(window.xlqy_ui_state()).chat_draft==='你好仙侣'")
        steps["chat_draft"] = browser.ev("JSON.parse(window.xlqy_ui_state()).chat_draft")
        browser.pw("press", "Enter")
        browser.wait(
            "JSON.parse(window.xlqy_render()).chat.some(line=>line.text==='你好仙侣')"
        )
        steps["chat_sent"] = True
        browser.pw("screenshot", "--filename", str(args.out / "03-chat-sent.png"))

        # Assert
        assert steps["login_agent_focused"] is False, steps
        assert steps["login_account_after_canvas_ime"] == account, steps
        assert name in steps["lobby_names"], steps
        assert steps["player_name"] == name, steps
        report["passed"] = True
    except Exception as error:  # Preserve the boundary for diagnosis.
        report["error"] = str(error)
        try:
            report["session"] = browser.ev(SESSION)
            browser.pw("screenshot", "--filename", str(args.out / "failure.png"))
        except Exception as inner:  # noqa: BLE001
            report["diagnostic_error"] = str(inner)
        raise
    finally:
        (args.out / "report.json").write_text(json.dumps(report, ensure_ascii=False, indent=2))
        try:
            browser.pw("close")
        except Exception:  # noqa: BLE001
            pass


if __name__ == "__main__":
    main()
