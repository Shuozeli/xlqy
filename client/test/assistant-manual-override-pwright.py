"""Check that a real ground click leaves the Assistant running past its next callback.

This focused gate does not prove every later RandomMove route or other manual
commands; the sampled-destination contract and server integration tests cover
those paths separately.
"""

from __future__ import annotations

import argparse
import hashlib
import importlib.util
import json
import subprocess
import uuid
from pathlib import Path
from urllib.parse import parse_qs, urlsplit

from gameplay_browser import GameBrowser
from gameplay_browser.driver import E2E_CHROME  # noqa: E402

R = "JSON.parse(window.xlqy_render())"
UI = "JSON.parse(window.xlqy_ui_state())"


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


def require_debug_simulation_url(url: str) -> None:
    parsed = urlsplit(url)
    query = parse_qs(parsed.query)
    if (parsed.scheme not in {'http', 'https'}
            or not parsed.hostname or not parsed.hostname.endswith('.ts.net')
            or query.get('debug-simulation') != ['1']):
        raise ValueError('Assistant transport-history proof requires a Tailscale debug-simulation=1 URL')


def map_point(browser: GameBrowser, dx: int, dy: int) -> list[int]:
    return browser.ev(
        "(()=>{const c=document.querySelector('#game').getBoundingClientRect();"
        "const s=Math.min(c.width/800,c.height/600);"
        f"return [Math.round(c.left+c.width/2+({dx})*s),"
        f"Math.round(c.top+c.height/2+({dy})*s)];}})()"
    )


def assess(evidence: dict) -> dict[str, bool]:
    if any(key not in evidence for key in ("before_click", "after_click", "after_callback")):
        raise AssertionError("missing source-preserving ground-click observations")
    before = evidence["before_click"]
    after = evidence["after_click"]
    callback = evidence["after_callback"]
    started = before["assistant"]
    continued = after["assistant"]
    later = callback["assistant"]
    checks = {
        "real_pointer_map_click": evidence["pointer_action"]["driver"]
        == "real-pointer"
        and evidence["pointer_action"].get("target") == "map-ground",
        "assistant_run_preserved": started["running"] is True
        and continued["running"] is True
        and continued["phase"] != "idle"
        and type(started.get("run_id")) is int
        and started["run_id"] > 0
        and continued["run_id"] == started["run_id"]
        and continued.get("runtime_revision") == started.get("runtime_revision")
        and continued.get("stop_reason") != "manual_override",
        "next_source_callback_preserved": later["running"] is True
        and later["phase"] != "idle"
        and later["run_id"] == started["run_id"]
        and later.get("stop_reason") != "manual_override"
        and later["statistics"]["running_ms"]
        > continued["statistics"]["running_ms"],
        "player_rendered": after["player"]["sprite_drawn"] is True
        and callback["player"]["sprite_drawn"] is True,
        "actors_rendered": after["actors"]["failed"] == 0
        and callback["actors"]["failed"] == 0,
        "transport_no_gap": evidence["transport"]["gap"] is False,
        "window_closed": evidence["assistant_window_closed"] is True,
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
    require_debug_simulation_url(options.url)
    options.work_dir = options.work_dir.resolve()
    options.out = options.out.resolve()
    assert not options.work_dir.exists(), "preserve prior Pwright state"
    assert not options.out.exists(), "preserve prior manual-run evidence"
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
        "scenario": "source-assistant-real-pointer-run-preserved-through-callback",
        "scope": "one real ground click preserves the active Assistant run through its next natural callback; other commands and routes remain unverified",
        "url": options.url,
        "chrome": chrome,
    }
    assistant_running = False
    try:
        # Arrange: create a genuine character and leave ordinary activities
        # disabled so the ground click's movement is easier to observe.
        account = "mo" + uuid.uuid4().hex[:8]
        evidence["account"] = account
        LIFECYCLE.create_character(browser, account)
        evidence["config"] = LIFECYCLE.set_isolated_config(
            browser, combat=False, auto_mount=False
        )
        LIFECYCLE.window(browser)
        browser.click("assistant.start")
        browser.wait(R + ".assistant_status_ui.running===true")
        assistant_running = True
        LIFECYCLE.window(browser, False)
        before = LIFECYCLE.observation(browser)
        assert before["assistant"]["running"] is True, before
        evidence["before_click"] = before
        cursor = browser.ev("JSON.parse(window.xlqy_transport_history(0)).latest")

        # Act: an ordinary canvas pointer click, not a console walk/debug path.
        x, y = map_point(browser, 128, 0)
        browser.pw("hover-at", str(x), str(y))
        browser.ev("new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(()=>r(true))))")
        browser.pw("click-at", str(x), str(y))
        evidence["pointer_action"] = {
            "driver": "real-pointer",
            "target": "map-ground",
            "x": x,
            "y": y,
        }
        browser.ev("new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(()=>r(true))))")

        # Assert: ordinary source movement did not uncheck RunCheck. This
        # must remain true after the next natural MainLoop callback as well.
        after = LIFECYCLE.observation(browser)
        evidence["after_click"] = after
        # Read the click's transport window before waiting out the next
        # MainLoop callback: the live world (monster poses, heartbeats) can
        # push more than the 128-event ring (action_observation CAPACITY)
        # during that wait, which is not a gap in the click's own traffic.
        evidence["transport"] = browser.ev(
            f"JSON.parse(window.xlqy_transport_history({cursor}))"
        )
        callback_baseline = after["assistant"]["statistics"]["running_ms"]
        # The server publishes the statistics once a minute (timer % 60).
        browser.wait(
            R + f".assistant_status_ui.statistics.running_ms>{callback_baseline}",
            timeout_ms=75000,
        )
        evidence["after_callback"] = LIFECYCLE.observation(browser)
        LIFECYCLE.window(browser)
        browser.wait(R + ".assistant_status_ui.running===true")
        screenshot = options.out / "manual-run-preserved.png"
        browser.pw("screenshot", "--filename", str(screenshot))
        browser.click("assistant.close")
        browser.wait("!" + UI + ".open.includes('Assistant')")
        evidence["assistant_window_closed"] = True
        evidence["checks"] = assess(evidence)
        evidence["screenshot"] = {
            "file": screenshot.name,
            "sha256": sha256(screenshot),
        }
        evidence["status"] = "focused-passed"
    except Exception as error:
        evidence.update(status="failed", error=repr(error))
        try:
            evidence["failure_render"] = browser.ev(R)
            browser.pw("screenshot", "--filename", str(options.out / "failure.png"))
        except Exception as diagnostic_error:  # noqa: BLE001
            evidence["diagnostic_error"] = repr(diagnostic_error)
        raise
    finally:
        if assistant_running:
            try:
                LIFECYCLE.window(browser)
                browser.click("assistant.stop")
                browser.wait("!" + R + ".assistant_status_ui.running")
            except Exception as cleanup_error:  # noqa: BLE001
                evidence["cleanup_error"] = repr(cleanup_error)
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
