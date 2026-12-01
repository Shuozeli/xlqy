"""Verify a real starter inventory survives a server-process restart unchanged."""

from __future__ import annotations

import argparse
import json
import subprocess
from pathlib import Path

from gameplay_browser import GameBrowser
from gameplay_browser.driver import E2E_CHROME  # noqa: E402


def observe(browser: GameBrowser) -> dict:
    return browser.ev(
        "(()=>{const r=JSON.parse(window.xlqy_render());return {"
        "character:r.character_state,inventory:r.inventory_state,"
        "skills:r.test_character,player:r.player};})()"
    )


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--url", required=True)
    parser.add_argument("--account", required=True)
    parser.add_argument("--character", required=True)
    parser.add_argument("--baseline", type=Path, required=True)
    parser.add_argument("--expected-mounted", action=argparse.BooleanOptionalAction)
    parser.add_argument("--work-dir", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    options = parser.parse_args()
    assert not options.out.exists(), "preserve prior evidence"
    options.work_dir.mkdir(parents=True, exist_ok=True)
    subprocess.run([E2E_CHROME, "start"], check=True, capture_output=True, text=True)
    subprocess.run([E2E_CHROME, "status"], check=True, capture_output=True, text=True)

    baseline_report = json.loads(options.baseline.read_text())
    expected = baseline_report["cases"][0]["reloaded"]
    browser = GameBrowser(options.work_dir)
    report = {"status": "running", "account": options.account, "character": options.character}
    try:
        # Arrange: open a fresh browser session only after the server process
        # has been restarted, then wait for the authoritative persisted player.
        browser.pw("open", options.url)
        browser.wait(
            "(()=>{const s=JSON.parse(window.xlqy_session_state());"
            "const r=JSON.parse(window.xlqy_render());"
            f"return s.screen==='Game'&&s.account==={json.dumps(options.account)}"
            f"&&r.hud?.name==={json.dumps(options.character)};}})()"
        )
        browser.ready()

        # Act: observe the same client boundary used by the inventory UI.
        actual = observe(browser)
        report["expected"] = expected
        report["actual"] = actual

        # Assert: starter character, every bag/equipment slot, skills and the
        # rendered protagonist survive the process boundary byte-for-structure.
        expected_character = dict(expected["character"])
        actual_character = dict(actual["character"])
        expected_character.pop("mounted", None)
        actual_character.pop("mounted", None)
        assert actual_character == expected_character
        if options.expected_mounted is not None:
            assert actual["character"]["mounted"] is options.expected_mounted
        assert actual["inventory"] == expected["inventory"]
        assert actual["skills"] == expected["skills"]
        assert actual["player"]["sprite_drawn"] is True
        assert sorted(item["index"] for item in actual["inventory"]["equip"]) == list(range(10))
        report["status"] = "passed"
    except (AssertionError, KeyError, ValueError, subprocess.CalledProcessError) as error:
        report.update(status="failed", error=str(error))
        try:
            report.setdefault("actual", observe(browser))
        except (ValueError, subprocess.CalledProcessError) as diagnostic_error:
            report["diagnostic_error"] = str(diagnostic_error)
        raise
    finally:
        options.out.parent.mkdir(parents=True, exist_ok=True)
        options.out.write_text(json.dumps(report, ensure_ascii=False, indent=2) + "\n")
        try:
            browser.pw("close")
        except subprocess.CalledProcessError as close_error:
            report["close_error"] = str(close_error)
        print(json.dumps({"status": report["status"]}, ensure_ascii=False))


if __name__ == "__main__":
    main()
