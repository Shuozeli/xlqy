"""Exercise the original Assistant chat cycle through visible Web controls."""

from __future__ import annotations

import argparse
import hashlib
import importlib.util
import json
import subprocess
import uuid
from pathlib import Path
from urllib.parse import parse_qs, urlparse
from urllib.request import Request, urlopen

from gameplay_browser import GameBrowser
from gameplay_browser.driver import E2E_CHROME  # noqa: E402

R = "JSON.parse(window.xlqy_render())"
C = R + ".assistant_config_ui"
LINES = ["甲", "", "x", "乙"]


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


def backend_url(url: str) -> str:
    values = parse_qs(urlparse(url).query).get("server-http-base", [])
    if len(values) != 1:
        raise ValueError("browser URL must contain one server-http-base")
    return values[0].rstrip("/")


def post(url: str) -> int:
    with urlopen(Request(url, method="POST"), timeout=30) as response:
        response.read()
        return response.status


def client_clock(browser: GameBrowser, command: str, milliseconds: int = 0) -> None:
    browser.ev(
        "(()=>{window.xlqy_time("
        + json.dumps(command)
        + ","
        + str(milliseconds)
        + ");return true;})()"
    )


def advance_period(browser: GameBrowser, backend: str) -> None:
    # Source ChatTime is post-incremented, so interval 10 emits on callback 11.
    for _ in range(11):
        assert post(backend + "/debug/simulation/advance/1000") == 204
        client_clock(browser, "advance", 1_000)
    browser.ev("new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(()=>r(true))))")


def replace_text(browser: GameBrowser, identifier: str, lines: list[str]) -> None:
    browser.click(identifier)
    browser.pw("press", "Meta+a")
    browser.pw("press", "Backspace")
    for index, line in enumerate(lines):
        if index:
            browser.pw("press", "Enter")
        if line:
            browser.pw("type", line)


def sent_lines(browser: GameBrowser) -> list[dict]:
    return browser.ev(
        "(()=>{const r="
        + R
        + ";return r.chat.filter(line=>line.from===r.player.name&&line.channel===2)"
        ".map(line=>({channel:line.channel,from:line.from,text:line.text}));})()"
    )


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


def expected_chat(enabled: bool) -> dict:
    return {
        "enabled": enabled,
        "channel": 2,
        "interval_seconds": 10,
        "lines": LINES,
    }


def assess(evidence: dict) -> dict[str, bool]:
    checks = {
        "memo_edit_did_not_submit_hud_chat": evidence["chat_before_clock"] == [],
        "saved_exact_source_chat_config": evidence["saved_enabled"]
        == expected_chat(True),
        "chat_runs_while_assistant_idle": evidence["assistant_running_samples"]
        == [False, False, False, False],
        "first_source_period_sent_first_line": evidence["cycle_counts"][:2]
        == [0, 1]
        and evidence["emitted_texts"] == ["甲", "乙"],
        "blank_line_consumed_one_full_period": evidence["cycle_counts"][1:3]
        == [1, 1],
        "single_ascii_line_consumed_one_full_period": evidence["cycle_counts"][2:4]
        == [1, 1],
        "fourth_source_period_sent_fourth_line": evidence["cycle_counts"][4] == 2,
        "disable_stopped_future_messages": evidence["disabled_counts"] == [2, 2],
        "disabled_config_persisted_after_real_login": evidence["persisted"]
        == expected_chat(False),
        "revision_advanced_once_per_save": evidence["revisions"] == [1, 2],
        "real_pointer_and_keyboard_only": evidence["drivers"]
        and all(
            driver in {"real-pointer", "real-keyboard"}
            for driver in evidence["drivers"]
        ),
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


def screenshot(browser: GameBrowser, path: Path) -> dict:
    browser.pw("screenshot", "--filename", str(path))
    return {"file": path.name, "sha256": sha256(path)}


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--url", required=True)
    parser.add_argument("--work-dir", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    options = parser.parse_args()
    options.work_dir = options.work_dir.resolve()
    options.out = options.out.resolve()
    assert not options.work_dir.exists(), "preserve prior Pwright state"
    assert not options.out.exists(), "preserve prior chat-cycle evidence"
    options.work_dir.mkdir(parents=True)
    options.out.mkdir(parents=True)

    subprocess.run([E2E_CHROME, "start"], check=True, capture_output=True, text=True)
    chrome = subprocess.run(
        [E2E_CHROME, "status"], check=True, capture_output=True, text=True
    ).stdout.strip()
    browser = GameBrowser(options.work_dir)
    browser.url = options.url
    backend = backend_url(options.url)
    evidence: dict[str, object] = {
        "status": "running",
        "scenario": "source-assistant-chat-cycle-idle-disable-persist",
        "url": options.url,
        "chrome": chrome,
        "drivers": [],
        "render_gates": [],
        "screenshots": [],
    }
    opened = False
    try:
        # Arrange: a real fresh character and a paused production clock. The
        # Assistant itself stays stopped because original AutoChat precedes the
        # m_Running gate.
        account = "ch" + uuid.uuid4().hex[:8]
        evidence["account"] = account
        LIFECYCLE.create_character(browser, account)
        opened = True
        evidence["render_gates"].append(render_gate(browser))
        browser.ev("window.xlqy_debug?.(true);true")
        assert post(backend + "/debug/simulation/pause") == 204
        client_clock(browser, "pause")

        # Act: edit only visible source controls. Memo typing must not leak into
        # the HUD chat composer or send anything before the server clock moves.
        LIFECYCLE.window(browser)
        browser.click("assistant.tab.聊天助手")
        evidence["drivers"].append("real-pointer")
        browser.click("assistant.chat.channel")
        browser.wait(
            "JSON.parse(window.xlqy_render()).ui_trace.nodes.some(n=>"
            "n.id==='assistant.chat.channel.2'&&n.visible&&n.rect)"
        )
        browser.click("assistant.chat.channel.2")
        evidence["drivers"].extend(["real-pointer", "real-pointer"])
        browser.click("assistant.chat.interval.choices")
        browser.wait(
            "JSON.parse(window.xlqy_render()).ui_trace.nodes.some(n=>"
            "n.id==='assistant.chat.interval.choice.0'&&n.visible&&n.rect)"
        )
        browser.click("assistant.chat.interval.choice.0")
        evidence["drivers"].extend(["real-pointer", "real-pointer"])
        replace_text(browser, "assistant.chat.lines", LINES)
        evidence["drivers"].extend(["real-pointer", "real-keyboard"])
        browser.wait(
            C
            + ".draft_chat.channel===2&&"
            + C
            + ".draft_chat.interval_seconds===10&&JSON.stringify("
            + C
            + ".draft_chat.lines)===JSON.stringify("
            + json.dumps(LINES, ensure_ascii=False)
            + ")"
        )
        evidence["chat_before_clock"] = sent_lines(browser)
        browser.click("assistant.save")
        evidence["drivers"].append("real-pointer")
        browser.wait(C + ".server_revision===1&&!" + C + ".dirty&&!" + C + ".saving")
        evidence["saved_enabled"] = browser.ev(C + ".saved_chat")
        evidence["revisions"] = [browser.ev(C + ".server_revision")]

        cycle_counts = [len(sent_lines(browser))]
        running_samples = []
        for _ in range(4):
            advance_period(browser, backend)
            running_samples.append(browser.ev(R + ".assistant_status_ui.running"))
            cycle_counts.append(len(sent_lines(browser)))
        evidence["cycle_counts"] = cycle_counts
        evidence["assistant_running_samples"] = running_samples
        evidence["emitted_texts"] = [row["text"] for row in sent_lines(browser)]
        evidence["screenshots"].append(
            screenshot(browser, options.out / "01-idle-chat-cycle.png")
        )

        # Act: disable the original basic-page master switch and save again.
        # Two complete periods must not send, and a real login must recover the
        # exact disabled state and memo without silently normalizing its lines.
        LIFECYCLE.window(browser)
        browser.click("assistant.tab.基本设置")
        browser.click("assistant.chat.master")
        evidence["drivers"].extend(["real-pointer", "real-pointer"])
        browser.click("assistant.save")
        evidence["drivers"].append("real-pointer")
        browser.wait(C + ".server_revision===2&&!" + C + ".dirty&&!" + C + ".saving")
        evidence["revisions"].append(browser.ev(C + ".server_revision"))
        before_disabled = len(sent_lines(browser))
        advance_period(browser, backend)
        advance_period(browser, backend)
        evidence["disabled_counts"] = [before_disabled, len(sent_lines(browser))]

        browser.login(account)
        browser.wait(C + ".initialized&&" + C + ".server_revision===2")
        evidence["render_gates"].append(render_gate(browser))
        evidence["persisted"] = browser.ev(C + ".saved_chat")
        LIFECYCLE.window(browser)
        browser.click("assistant.tab.聊天助手")
        evidence["drivers"].extend(["real-pointer", "real-pointer"])
        evidence["screenshots"].append(
            screenshot(browser, options.out / "02-disabled-persisted.png")
        )

        # Assert: structure-only visibility is not enough; validate the exact
        # source cadence, silence periods, idle behavior and durable config.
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
        if opened:
            try:
                browser.pw("close")
            except Exception as close_error:  # noqa: BLE001
                evidence["close_error"] = repr(close_error)
        print(json.dumps({"status": evidence["status"]}, ensure_ascii=False))


if __name__ == "__main__":
    main()
