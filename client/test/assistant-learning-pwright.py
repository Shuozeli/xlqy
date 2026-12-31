"""Exercise all four original Assistant learning-helper source choices."""

from __future__ import annotations

import argparse
import json
import subprocess
import uuid
from pathlib import Path

from gameplay_browser import GameBrowser
from gameplay_browser.driver import E2E_CHROME  # noqa: E402

R = "JSON.parse(window.xlqy_render())"
DISCIPLINES = [
    (2, "学习道家技能", "道家传功长老"),
    (0, "学习释家技能", "释家传功长老"),
    (1, "学习儒家技能", "儒家传功长老"),
    (3, "学习生活技能", "生活技能指导员"),
]


def create_character(browser: GameBrowser, account: str) -> None:
    """Create an isolated ordinary starter instead of reusing browser auth."""
    browser.websocket_preflight()
    browser.forget_remembered_login()
    browser.click("session.login.clear")
    for field, value in (("account", account), ("password", "playpass")):
        browser.click(f"session.login.{field}")
        for character in value:
            browser.pw("press", character)
    browser.register(account, "playpass")
    browser.wait("JSON.parse(window.xlqy_session_state()).screen==='CharacterSelect'")
    browser.click("session.character-select.create")
    browser.wait("JSON.parse(window.xlqy_session_state()).screen==='CharacterCreate'")
    browser.click("session.character-create.choice.taoist-female")
    browser.click("session.character-create.name")
    for character in "Lrn" + account[2:]:
        browser.pw("press", character)
    browser.click("session.character-create.confirm")
    browser.wait("JSON.parse(window.xlqy_session_state()).screen==='Game'")
    browser.ready()


def open_basic(browser: GameBrowser) -> None:
    if "Assistant" not in browser.ev("JSON.parse(window.xlqy_ui_state()).open"):
        browser.pw("press", "k")
    browser.wait("JSON.parse(window.xlqy_ui_state()).open.includes('Assistant')")
    if (
        browser.ev("JSON.parse(window.xlqy_ui_state()).assistant.selected_tab")
        != "基本设置"
    ):
        browser.click("assistant.tab.基本设置")
    browser.wait(
        f"{R}.ui_trace.nodes.some(n=>n.id==='assistant.learning.discipline'"
        "&&n.visible&&n.interaction!=='disabled')"
    )


def close_dialogue(browser: GameBrowser) -> None:
    # Source `Talk` nodes are deliberately non-cancellable: both Escape and a
    # generic Close response are rejected. Advance each introductory line by a
    # real pointer click until that source branch returns naturally. Never pick
    # a Choice here because this E2E verifies routing, not skill mutation.
    for _ in range(16):
        dialogue = browser.ev(f"{R}.dialogue")
        if dialogue is None:
            return
        assert not dialogue["options"], (
            "learning helper reached a source Choice before its intro branch ended",
            dialogue,
        )
        previous_node = dialogue["node_id"]
        browser.click("dialogue.continue")
        browser.wait(
            f"{R}.dialogue===null||{R}.dialogue.node_id!=="
            + json.dumps(previous_node)
        )
    raise AssertionError("learning-helper introduction did not terminate")


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--url", required=True)
    parser.add_argument("--work-dir", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    options = parser.parse_args()
    options.work_dir = options.work_dir.resolve()
    options.out = options.out.resolve()
    assert not options.work_dir.exists(), "preserve task-specific Pwright state"
    assert not options.out.exists(), "preserve previous browser evidence"
    options.work_dir.mkdir(parents=True)
    options.out.mkdir(parents=True)

    subprocess.run([E2E_CHROME, "start"], check=True, capture_output=True, text=True)
    chrome = subprocess.run(
        [E2E_CHROME, "status"], check=True, capture_output=True, text=True
    ).stdout.strip()
    browser = GameBrowser(options.work_dir)
    account = "lr" + uuid.uuid4().hex[:8]
    report: dict[str, object] = {
        "status": "running",
        "scenario": "source-assistant-learning-helper",
        "account": account,
        "url": options.url,
        "chrome": chrome,
        "choices": [],
    }
    opened = False
    try:
        # Arrange: enter the real game and reject missing world art before any
        # Assistant event may be considered valid evidence.
        browser.pw("open", options.url)
        opened = True
        browser.wait("window.xlqy_ready===true&&document.visibilityState==='visible'")
        create_character(browser, account)

        results = []
        for position, (index, label, speaker) in enumerate(DISCIPLINES):
            # Act: open the original ComboBox2 analogue and click its source-
            # ordered choice through a real pointer event.
            open_basic(browser)
            browser.click("assistant.learning.discipline")
            choice_id = f"assistant.learning.discipline.choice.{index}"
            browser.wait(
                f"{R}.ui_trace.nodes.some(n=>n.id==="
                + json.dumps(choice_id)
                + "&&n.visible&&n.interaction!=='disabled')"
            )
            browser.click(choice_id)
            browser.wait(
                f"{R}.dialogue?.speaker==="
                + json.dumps(speaker, ensure_ascii=False)
                + f"&&{R}.dialogue?.portrait_loaded===true"
            )

            # Assert: the selected source script produced its own named elder,
            # a non-empty source line and a decoded portrait.
            dialogue = browser.ev(f"{R}.dialogue")
            assert dialogue["speaker"] == speaker, dialogue
            assert dialogue["text"].strip(), dialogue
            assert dialogue["portrait_loaded"] is True, dialogue
            results.append(
                {
                    "index": index,
                    "label": label,
                    "speaker": speaker,
                    "dialogue": dialogue,
                }
            )
            report["choices"] = results
            browser.pw(
                "screenshot",
                "--filename",
                str(options.out / f"choice-{index}.png"),
            )
            if position + 1 < len(DISCIPLINES):
                close_dialogue(browser)

        # The life-skill source branch eventually proceeds to a three-choice
        # learning menu with no harmless exit option. It is the final case, so
        # preserve its live source line and close only the task-owned tab.
        terminal_dialogue = browser.ev(f"{R}.dialogue")
        assert (
            terminal_dialogue
            and terminal_dialogue["requires_response"]
            and terminal_dialogue["speaker"] == DISCIPLINES[-1][2]
        ), terminal_dialogue
        report["terminal_dialogue"] = terminal_dialogue

        gate = browser.ev(
            f"(()=>{{const r={R};return {{map:r.map,player:r.player.sprite_drawn,"
            "actors:r.actor_sprites,failed:r.entities.filter(e=>!e.has_sprite"
            "||e.rendered_as!=='sprite').map(e=>e.name)}})()"
        )
        assert gate["map"]["ready"] and gate["player"], gate
        assert gate["actors"]["failed"] == 0 and not gate["failed"], gate
        report.update(status="passed", gate=gate)
    except Exception as error:
        report.update(status="failed", error=repr(error))
        try:
            report["failure"] = browser.ev(
                f"(()=>{{const r={R};return {{session:JSON.parse(window.xlqy_session_state()),"
                "ui:JSON.parse(window.xlqy_ui_state()),dialogue:r.dialogue,last:r.last_action,"
                "actions:JSON.parse(window.xlqy_action_history(0)),"
                "controls:r.ui_trace.nodes.filter(n=>n.id.startsWith('assistant.learning'))};})()"
            )
            browser.pw("screenshot", "--filename", str(options.out / "failure.png"))
        except Exception as diagnostic_error:  # noqa: BLE001
            report["diagnostic_error"] = repr(diagnostic_error)
        raise
    finally:
        (options.out / "report.json").write_text(
            json.dumps(report, ensure_ascii=False, indent=2) + "\n", encoding="utf-8"
        )
        if opened:
            try:
                browser.pw("close")
            except RuntimeError:
                pass
        print(json.dumps({"status": report["status"]}))


if __name__ == "__main__":
    main()
