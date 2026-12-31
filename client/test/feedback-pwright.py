#!/usr/bin/env python3
"""问题反馈 in a real browser.

Driven by ``server/crates/server/tests/feedback_pwright_e2e.rs``. With the
real pointer and Chrome's own text input:

1. 系统设置 (Alt+O) -> 问题反馈 opens the window; it names the graphics card
   and the frame rate that go with the text; 发送 is dead while it is empty;
2. a Chinese text of two lines is sent: the server answers and the text goes;
3. the next one right after it is refused and its text stays.
"""

from __future__ import annotations

import argparse
import importlib.util
import json
import subprocess
from pathlib import Path

from gameplay_browser import GameBrowser
from gameplay_browser.driver import E2E_CHROME


def load(name: str, file: str):
    spec = importlib.util.spec_from_file_location(name, Path(__file__).with_name(file))
    assert spec is not None and spec.loader is not None
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


UI = load("ui_scale_pwright", "ui-scale-pwright.py")
IME = load("chinese_name_ime_pwright", "chinese-name-ime-pwright.py")
ER, R = UI.ER, UI.R


def node(browser: GameBrowser, name: str) -> dict | None:
    return browser.ev(R + f".ui_trace.nodes.find(n=>n.id==='{name}')||null")


def shown(browser: GameBrowser, name: str) -> str:
    """The text a node paints, "" when it is not drawn."""
    found = node(browser, name)
    return "".join(paint.get("value", "") for paint in found["paint"]) if found else ""


def write(browser: GameBrowser, cdp, actions: list, lines: list[str]) -> str:
    ER.pointer(browser, "feedback.text", actions)
    for index, line in enumerate(lines):
        if index:
            browser.pw("press", "Enter")
        cdp.compose("ceshi", line)
    browser.wait(R + f".ui_trace.nodes.some(n=>n.id==='feedback.text'&&JSON.stringify(n.paint).includes('{lines[-1]}'))")
    return shown(browser, "feedback.text")


def send(browser: GameBrowser, actions: list, answer: str) -> str:
    ER.pointer(browser, "feedback.send", actions)
    browser.wait(R + f".ui_trace.nodes.some(n=>n.id==='feedback.notice'&&JSON.stringify(n.paint).includes('{answer}'))")
    return shown(browser, "feedback.notice")


def run(options, browser: GameBrowser, evidence: dict) -> dict[str, bool]:
    actions = evidence["actions"] = []
    ER.CHARACTER = UI.CHARACTER
    browser.pw("open", UI.page_url(options))
    ER.wait_game(browser)
    cdp = IME.RawCdp(options.work_dir)

    # 1. The window.
    browser.activate()
    browser.pw("press", "Alt+o")
    browser.wait(R + ".ui_trace.nodes.some(n=>n.id==='system.feedback')")
    ER.pointer(browser, "system.feedback", actions)
    browser.wait(R + ".ui_trace.nodes.some(n=>n.id==='feedback.send')")
    browser.wait("!/ 0 fps/.test(" + R + ".ui_trace.nodes.find(n=>n.id==='feedback.details').paint[0].value)")
    details = evidence["details"] = shown(browser, "feedback.details")
    evidence["empty"] = json.dumps(node(browser, "feedback.send"))
    evidence["window"] = UI.screenshot(browser, options.out, "feedback-empty")

    # 2. A text of two lines.
    first = evidence["first"] = write(browser, cdp, actions, ["背包打不开", "点了没反应"])
    evidence["written"] = UI.screenshot(browser, options.out, "feedback-written")
    evidence["first_answer"] = send(browser, actions, "已收到")
    after_first = evidence["after_first"] = shown(browser, "feedback.text")

    # 3. Another one at once.
    second = evidence["second"] = write(browser, cdp, actions, ["还有一个"])
    evidence["second_answer"] = send(browser, actions, "太快")
    after_second = evidence["after_second"] = shown(browser, "feedback.text")
    evidence["refused"] = UI.screenshot(browser, options.out, "feedback-refused")
    return {
        "the_details_name_the_card_and_the_frame_rate": " fps" in details and "?" not in details,
        "an_empty_text_has_a_dead_button": "disabled" in evidence["empty"],
        "two_lines_are_written": first == "背包打不开\n点了没反应",
        "a_kept_text_goes_away": after_first == "",
        "a_refused_text_stays": after_second == second == "还有一个",
    }


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("base-url", "backend-url", "ws-url", "asset-base"):
        parser.add_argument(f"--{name}", required=True)
    for name in ("work-dir", "out"):
        parser.add_argument(f"--{name}", type=Path, required=True)
    options = parser.parse_args()
    options.work_dir, options.out = options.work_dir.resolve(), options.out.resolve()
    for folder in (options.out, options.work_dir):
        folder.mkdir(parents=True, exist_ok=True)
    subprocess.run([E2E_CHROME, "start"], check=True, capture_output=True, text=True)
    browser = GameBrowser(options.work_dir)
    report: dict[str, object] = {"scenario": "feedback-pwright", "status": "failed"}
    evidence: dict[str, object] = {}
    try:
        checks = run(options, browser, evidence)
        report["checks"] = checks
        report["status"] = "passed" if all(checks.values()) else "failed"
    except Exception as error:  # noqa: BLE001 - recorded, then re-raised
        report["error"] = repr(error)
        raise
    finally:
        report["evidence"] = evidence
        UI.dump(options.out / "report.json", report)
        try:
            browser.pw("close")
        except Exception:  # noqa: BLE001 - best effort
            pass
    print(json.dumps({"status": report["status"], "checks": checks}, indent=2, ensure_ascii=False))
    if report["status"] != "passed":
        raise SystemExit(1)


if __name__ == "__main__":
    main()
