"""Prove stale Assistant config recovery through the visible source window."""

from __future__ import annotations

import argparse
import hashlib
import importlib.util
import json
import subprocess
import uuid
from pathlib import Path

from gameplay_browser import GameBrowser
from gameplay_browser.driver import E2E_CHROME  # noqa: E402

R = "JSON.parse(window.xlqy_render())"
C = R + ".assistant_config_ui"


def load_lifecycle_support():
    path = Path(__file__).with_name("assistant-control-dismount-pwright.py")
    spec = importlib.util.spec_from_file_location("assistant_control_support", path)
    assert spec is not None and spec.loader is not None
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


LIFECYCLE = load_lifecycle_support()


def sha256(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def activity(config: dict, side: str, kind: str) -> bool:
    rows = config[f"{side}_activities"]
    return next(row["enabled"] for row in rows if row["kind"] == kind)


def render_gate(browser: GameBrowser) -> dict:
    gate = browser.ev(
        "(()=>{const r="
        + R
        + ";return {player:r.player.sprite_drawn,map:r.map.ready,"
        "map_failed:r.map.textures.failed,actors:r.actor_sprites};})()"
    )
    assert gate["player"] and gate["map"] and gate["map_failed"] == 0, gate
    assert gate["actors"]["failed"] == 0, gate
    return gate


def assess(evidence: dict) -> dict[str, bool]:
    conflict = evidence["conflict"]
    recovered = evidence["recovered"]
    persisted = evidence["persisted"]
    checks = {
        "initial_save_was_real_pointer": evidence["initial_save"]["driver"]
        == "real-pointer",
        "stale_write_was_rejected": conflict["conflict"] is True
        and conflict["server_revision"] == 1
        and conflict["saved_mine"] is False
        and conflict["draft_mine"] is True,
        "visible_reload_replaced_apply": conflict["reload_visible"] is True
        and conflict["save_visible"] is False,
        "reload_was_real_pointer": evidence["reload_action"]["driver"]
        == "real-pointer",
        "reload_restored_server_authority": recovered["conflict"] is False
        and recovered["dirty"] is False
        and recovered["base_revision"] == 1
        and recovered["saved_mine"] is False
        and recovered["draft_mine"] is False,
        "recovered_editor_saved_again": evidence["second_save"]["driver"]
        == "real-pointer"
        and persisted["server_revision"] == 2
        and persisted["saved_pickup"] is False
        and persisted["saved_mine"] is False,
        "reload_persisted_recovery": persisted["after_browser_reload"] is True,
        "render_gates_healthy": all(
            gate["player"]
            and gate["map"]
            and gate["map_failed"] == 0
            and gate["actors"]["failed"] == 0
            for gate in evidence["render_gates"]
        ),
    }
    if not all(checks.values()):
        raise AssertionError(checks)
    return checks


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--url", required=True)
    parser.add_argument("--work-dir", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    options = parser.parse_args()
    options.work_dir = options.work_dir.resolve()
    options.out = options.out.resolve()
    assert not options.work_dir.exists(), "preserve prior Pwright state"
    assert not options.out.exists(), "preserve prior config-conflict evidence"
    options.work_dir.mkdir(parents=True)
    options.out.mkdir(parents=True)

    subprocess.run([E2E_CHROME, "start"], check=True, capture_output=True, text=True)
    chrome = subprocess.run(
        [E2E_CHROME, "status"], check=True, capture_output=True, text=True
    ).stdout.strip()
    browser = GameBrowser(options.work_dir)
    browser.url = options.url
    evidence: dict[str, object] = {
        "status": "running",
        "scenario": "source-assistant-stale-config-visible-reload",
        "url": options.url,
        "chrome": chrome,
        "render_gates": [],
        "screenshots": [],
    }
    try:
        # Arrange: establish revision 1 through the real source controls. The
        # debug-only command below is used solely to inject an otherwise
        # timing-dependent stale revision; recovery remains real pointer UI.
        account = "cf" + uuid.uuid4().hex[:8]
        evidence["account"] = account
        LIFECYCLE.create_character(browser, account)
        evidence["render_gates"].append(render_gate(browser))
        LIFECYCLE.window(browser)
        before = browser.ev(C)
        assert before["server_revision"] == 0 and activity(before, "saved", "mine")
        browser.click("assistant.activity.3.toggle")
        browser.click("assistant.save")
        evidence["initial_save"] = {
            "driver": "real-pointer",
            "activity": "mine",
            "value": False,
        }
        browser.wait(C + ".server_revision===1&&!" + C + ".dirty&&!" + C + ".saving")
        first = browser.ev(C)
        assert activity(first, "saved", "mine") is False, first

        # Arrange the stale server write. This calls the test-only overlay
        # fixture, not an internal reducer or a replacement for the UI Act.
        LIFECYCLE.window(browser)
        browser.ev("window.xlqy_cmd('assistantconfigstale');true")
        browser.wait(C + ".conflict===true&&!" + C + ".saving")
        conflict_config = browser.ev(C)
        controls = browser.ev(
            "(()=>{const nodes="
            + R
            + ".ui_trace.nodes;return {reload:nodes.some(n=>n.id==='assistant.reload'"
            "&&n.visible&&n.rect),save:nodes.some(n=>n.id==='assistant.save'&&n.visible)};})()"
        )
        evidence["stale_arrange"] = {
            "driver": "debug-fixture-only",
            "command": "assistantconfigstale",
        }
        evidence["conflict"] = {
            "conflict": conflict_config["conflict"],
            "server_revision": conflict_config["server_revision"],
            "base_revision": conflict_config["base_revision"],
            "saved_mine": activity(conflict_config, "saved", "mine"),
            "draft_mine": activity(conflict_config, "draft", "mine"),
            "feedback": conflict_config["feedback"],
            "reload_visible": controls["reload"],
            "save_visible": controls["save"],
        }
        conflict_png = options.out / "01-conflict-reload.png"
        browser.pw("screenshot", "--filename", str(conflict_png))
        evidence["screenshots"].append(
            {"file": conflict_png.name, "sha256": sha256(conflict_png)}
        )

        # Act 1: the new, visible footer control reloads server authority.
        browser.click("assistant.reload")
        evidence["reload_action"] = {
            "driver": "real-pointer",
            "target": "assistant.reload",
        }
        browser.wait("!" + C + ".conflict&&!" + C + ".dirty&&" + C + ".base_revision===1")
        recovered_config = browser.ev(C)
        evidence["recovered"] = {
            "conflict": recovered_config["conflict"],
            "dirty": recovered_config["dirty"],
            "base_revision": recovered_config["base_revision"],
            "saved_mine": activity(recovered_config, "saved", "mine"),
            "draft_mine": activity(recovered_config, "draft", "mine"),
            "feedback": recovered_config["feedback"],
        }

        # Act 2: prove the recovered editor can perform another ordinary save.
        browser.click("assistant.activity.0.toggle")
        browser.click("assistant.save")
        evidence["second_save"] = {
            "driver": "real-pointer",
            "activity": "pickup",
            "value": False,
        }
        browser.wait(C + ".server_revision===2&&!" + C + ".dirty&&!" + C + ".saving")
        browser.login(account)
        browser.wait(C + ".initialized&&" + C + ".server_revision===2")
        evidence["render_gates"].append(render_gate(browser))
        persisted_config = browser.ev(C)
        evidence["persisted"] = {
            "server_revision": persisted_config["server_revision"],
            "saved_pickup": activity(persisted_config, "saved", "pickup"),
            "saved_mine": activity(persisted_config, "saved", "mine"),
            "after_browser_reload": True,
        }
        LIFECYCLE.window(browser)
        final_png = options.out / "02-recovered-persisted.png"
        browser.pw("screenshot", "--filename", str(final_png))
        evidence["screenshots"].append(
            {"file": final_png.name, "sha256": sha256(final_png)}
        )
        evidence["checks"] = assess(evidence)
        evidence["status"] = "passed"
    except Exception as error:
        evidence.update(status="failed", error=repr(error))
        try:
            evidence["failure_render"] = browser.ev(R)
            browser.pw("screenshot", "--filename", str(options.out / "failure.png"))
        except Exception as diagnostic_error:  # noqa: BLE001
            evidence["diagnostic_error"] = repr(diagnostic_error)
        raise
    finally:
        (options.out / "report.json").write_text(
            json.dumps(evidence, ensure_ascii=False, indent=2) + "\n"
        )
        try:
            browser.pw("close")
        except Exception as close_error:  # noqa: BLE001
            evidence["close_error"] = repr(close_error)
        print(json.dumps({"status": evidence["status"]}, ensure_ascii=False))


if __name__ == "__main__":
    main()
