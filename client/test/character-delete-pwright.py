"""删除角色 and the character-name rule on the real login screens.

Drives the desktop/web client through Pwright on a fresh production server
(docs/parity-audit/login-system.md SYS-02, SYS-12, SYS-13):

1. register a fresh account; on the create screen the 「姓名：」 label is
   drawn, and a name with a space is refused with 「角色名称包含非法字符」;
2. create the character with a valid name, then come back to the lobby;
3. 删除角色 opens the 「输入删除角色名称：」 box; a mistyped name is refused
   with 「要删除的角色名称输入错误」 and the row stays;
4. the matching name deletes the row, and a fresh login still lists nothing;
5. the deleted name stays reserved: creating it again is refused.

Run through server/crates/server/tests/character_delete_pwright_e2e.rs.
"""

from __future__ import annotations

import argparse
import json
import os
import sys
import uuid
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from gameplay_browser import GameBrowser  # noqa: E402
from gameplay_browser.driver import DEFAULT_CDP_ENDPOINT  # noqa: E402

SESSION = "JSON.parse(window.xlqy_session_state())"


def node_text(browser: GameBrowser, identifier: str):
    """The painted text of one semantic UI node, or None when it is absent."""
    return browser.ev(
        "(()=>{const n=JSON.parse(window.xlqy_render()).ui_trace.nodes.find(n=>n.id==="
        + json.dumps(identifier)
        + ");return n?(n.paint||[]).filter(p=>p.kind==='text').map(p=>p.value).join(''):null;})()"
    )


def type_text(browser: GameBrowser, control: str, text: str) -> None:
    browser.click(control)
    for character in text:
        # `press Space` sends no text to the edit box; `type` inserts it.
        if character == " ":
            browser.pw("type", " ")
        else:
            browser.pw("press", character)


def log_in(browser: GameBrowser, account: str, register: bool) -> None:
    browser.reach_login_screen()
    browser.click("session.login.clear")
    if register:
        browser.register(account, "playpass")
    else:
        type_text(browser, "session.login.account", account)
        type_text(browser, "session.login.password", "playpass")
        browser.click("session.login.submit")
    browser.wait(f"{SESSION}.screen==='CharacterSelect'")


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--url", required=True)
    parser.add_argument("--work-dir", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--cdp", default=os.environ.get("XLQY_CDP_URL", DEFAULT_CDP_ENDPOINT))
    args = parser.parse_args()
    assert "debug-simulation=1" in args.url, "use an isolated debug-simulation server"
    assert not args.out.exists() and not args.work_dir.exists(), "preserve previous evidence"
    args.out.mkdir(parents=True)
    args.work_dir.mkdir(parents=True)

    browser = GameBrowser(args.work_dir.resolve(), args.cdp)
    account = "del" + uuid.uuid4().hex[:8]
    name = "dc" + uuid.uuid4().hex[:8]
    report: dict = {"passed": False, "account": account, "name": name, "steps": {}}
    steps = report["steps"]

    def shot(label: str) -> None:
        browser.pw("screenshot", "--filename", str(args.out / f"{label}.png"))

    try:
        browser.pw("open", args.url)
        browser.wait("window.xlqy_ready===true && document.visibilityState==='visible'")
        browser.websocket_preflight()

        # 1. Fresh account; the create screen's label and the name rule.
        log_in(browser, account, register=True)
        steps["lobby_after_register"] = browser.ev(f"{SESSION}.characters.length")
        browser.click("session.character-select.create")
        browser.wait(f"{SESSION}.screen==='CharacterCreate'")
        browser.click("session.character-create.choice.mage-female")
        steps["name_label"] = node_text(browser, "session.character-create.name-label")
        type_text(browser, "session.character-create.name", "ab cd")
        browser.click("session.character-create.confirm")
        browser.wait(f"{SESSION}.status==='角色名称包含非法字符'")
        steps["spaced_name"] = browser.ev(f"({{screen:{SESSION}.screen,status:{SESSION}.status}})")
        shot("01-illegal-name")

        # 2. A valid name creates the character and enters the game.
        browser.click("session.character-create.name")
        for _ in range(8):
            browser.pw("press", "Backspace")
        type_text(browser, "session.character-create.name", name)
        browser.wait(f"{SESSION}.new_character_name==={json.dumps(name)}")
        browser.click("session.character-create.confirm")
        browser.wait(f"{SESSION}.screen==='Game'")
        steps["created"] = browser.ev(f"{SESSION}.characters.map(c=>c.name)")

        # Back to the lobby with the account's one character.
        log_in(browser, account, register=False)
        steps["lobby_before_delete"] = browser.ev(f"{SESSION}.characters.map(c=>c.name)")
        shot("02-lobby")

        # 3. 删除角色 with a mistyped name keeps the row.
        browser.click("session.character-select.delete")
        browser.wait(f"{SESSION}.delete_prompt===''")
        steps["prompt_text"] = node_text(browser, "session.character-select.delete.prompt")
        shot("03-delete-prompt")
        type_text(browser, "session.character-select.delete.input", name[:-1])
        browser.click("session.character-select.delete.confirm")
        browser.wait(f"{SESSION}.status==='要删除的角色名称输入错误'")
        steps["mistyped"] = browser.ev(
            f"({{prompt:{SESSION}.delete_prompt,rows:{SESSION}.characters.length}})"
        )
        shot("04-mistyped")

        # 4. The matching name deletes the row, also after a fresh login.
        browser.click("session.character-select.delete")
        browser.wait(f"{SESSION}.delete_prompt===''")
        type_text(browser, "session.character-select.delete.input", name)
        browser.wait(f"{SESSION}.delete_prompt==={json.dumps(name)}")
        browser.click("session.character-select.delete.confirm")
        browser.wait(f"{SESSION}.characters.length===0")
        steps["after_delete"] = browser.ev(
            f"({{rows:{SESSION}.characters.length,status:{SESSION}.status}})"
        )
        shot("05-deleted")
        log_in(browser, account, register=False)
        steps["lobby_after_relogin"] = browser.ev(f"{SESSION}.characters.length")

        # 5. The deleted name stays reserved.
        browser.click("session.character-select.create")
        browser.wait(f"{SESSION}.screen==='CharacterCreate'")
        type_text(browser, "session.character-create.name", name)
        browser.click("session.character-create.confirm")
        browser.wait(
            f"{SESSION}.screen==='CharacterCreate' && {SESSION}.status==='角色名称已经存在'"
        )
        steps["recreate_status"] = browser.ev(f"{SESSION}.status")
        shot("06-name-reserved")

        # Assert
        assert steps["lobby_after_register"] == 0, steps
        assert steps["name_label"] == "姓名：", steps
        assert steps["spaced_name"] == {
            "screen": "CharacterCreate",
            "status": "角色名称包含非法字符",
        }, steps
        assert name in steps["created"], steps
        assert steps["lobby_before_delete"] == [name], steps
        assert steps["prompt_text"] == "输入删除角色名称：", steps
        assert steps["mistyped"] == {"prompt": None, "rows": 1}, steps
        assert steps["after_delete"] == {"rows": 0, "status": ""}, steps
        assert steps["lobby_after_relogin"] == 0, steps
        assert steps["recreate_status"] == "角色名称已经存在", steps
        report["passed"] = True
    except Exception as error:  # Preserve the boundary for diagnosis.
        report["error"] = str(error)
        try:
            report["session"] = browser.ev(SESSION)
            shot("failure")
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
