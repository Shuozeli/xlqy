"""Gate source Assistant labels and exchange choices in real Chrome/Pwright."""

from __future__ import annotations

import argparse
import hashlib
import json
import subprocess
from pathlib import Path

from gameplay_browser import GameBrowser
from gameplay_browser.driver import E2E_CHROME  # noqa: E402


EXPECTED_CONTROLS = {
    "assistant.learning.discipline": "学习释家技能",
    "assistant.settings.reload": "读取设置",
    "assistant.settings.save": "保存设置",
    "assistant.exchange.kind": "自动兑换谪仙露",
    "assistant.exchange.start": "开始兑换",
    "assistant.exchange.stop": "停止兑换",
}
EXPECTED_CHOICES = {
    "assistant.exchange.kind.choice.0": "自动兑换谪仙露",
    "assistant.exchange.kind.choice.1": "自动兑换魔魄",
    "assistant.exchange.kind.choice.2": "自动兑换试炼石",
}


def observed_controls(nodes: list[dict], expected: dict[str, str]) -> list[dict]:
    """Return stable evidence rows, rejecting invisible or unlabelled controls."""
    rows: list[dict] = []
    for identifier, label in expected.items():
        matches = [node for node in nodes if node.get("id") == identifier]
        if len(matches) != 1:
            raise AssertionError(f"{identifier}: expected one trace node, got {len(matches)}")
        node = matches[0]
        labels = [
            paint.get("value")
            for paint in node.get("paint", [])
            if paint.get("kind") == "text"
        ]
        if node.get("visible") is not True or not node.get("rect"):
            raise AssertionError(f"{identifier}: control is not visibly targetable")
        if node.get("interaction") == "disabled":
            raise AssertionError(f"{identifier}: control is disabled")
        if labels != [label]:
            raise AssertionError(f"{identifier}: expected {label!r}, got {labels!r}")
        rows.append(
            {
                "id": identifier,
                "label": label,
                "interaction": node.get("interaction"),
                "rect": node["rect"],
            }
        )
    return rows


def sha256(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--url", required=True)
    parser.add_argument("--work-dir", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--client-dist", type=Path, required=True)
    options = parser.parse_args()
    options.work_dir = options.work_dir.resolve()
    options.out = options.out.resolve()
    options.client_dist = options.client_dist.resolve()
    assert not options.work_dir.exists(), "task-specific Pwright directory already exists"
    assert not options.out.exists(), "preserve prior semantic evidence"
    options.work_dir.mkdir(parents=True)
    options.out.mkdir(parents=True)

    subprocess.run([E2E_CHROME, "start"], check=True, capture_output=True, text=True)
    subprocess.run([E2E_CHROME, "status"], check=True, capture_output=True, text=True)
    browser = GameBrowser(options.work_dir)
    report: dict[str, object] = {
        "scenario": "assistant-source-visible-semantic-labels",
        "status": "running",
        "url": options.url,
    }
    opened = False
    try:
        # Arrange: enter an existing character but reject all missing game art
        # before the Assistant can be inspected.
        browser.pw("open", options.url)
        opened = True
        browser.wait("document.visibilityState==='visible'&&window.xlqy_ready===true")
        browser.wait("JSON.parse(window.xlqy_session_state()).screen==='Game'")
        browser.ready()
        websocket = browser.websocket_preflight()
        baseline = browser.ev(
            "(()=>{const s=JSON.parse(xlqy_session_state()),r=JSON.parse(xlqy_render());"
            "return {screen:s.screen,account:s.account,player:r.player.name,"
            "map:r.map,actor_count:r.actor_count,actor_sprites:r.actor_sprites};})()"
        )

        # Act: expose the source Basic page and its original exchange popup by
        # real pointer events. Do not start exchange or mutate settings.
        browser.click("hud.assistant-toggle")
        browser.click("assistant.tab.基本设置")
        browser.wait(
            "(()=>{const n=JSON.parse(xlqy_render()).ui_trace.nodes;return "
            + "&&".join(
                f"n.some(x=>x.id==={json.dumps(identifier)}&&x.visible)"
                for identifier in EXPECTED_CONTROLS
            )
            + ";})()"
        )
        controls = observed_controls(
            browser.ev("JSON.parse(xlqy_render()).ui_trace.nodes"), EXPECTED_CONTROLS
        )
        browser.click("assistant.exchange.kind")
        browser.wait(
            "(()=>{const n=JSON.parse(xlqy_render()).ui_trace.nodes;return "
            + "&&".join(
                f"n.some(x=>x.id==={json.dumps(identifier)}&&x.visible)"
                for identifier in EXPECTED_CHOICES
            )
            + ";})()"
        )
        choices = observed_controls(
            browser.ev("JSON.parse(xlqy_render()).ui_trace.nodes"), EXPECTED_CHOICES
        )

        # Assert: preserve the painted result and exact client identity.
        screenshot = options.out / "assistant-basic-exchange.png"
        browser.pw("screenshot", "--filename", str(screenshot))
        js = next(options.client_dist.glob("*.js"))
        wasm = next(options.client_dist.glob("*_bg.wasm"))
        report.update(
            status="passed",
            baseline=baseline,
            websocket=websocket,
            controls=controls,
            choices=choices,
            client={
                "index_sha256": sha256(options.client_dist / "index.html"),
                "javascript_sha256": sha256(js),
                "wasm_sha256": sha256(wasm),
            },
            screenshot=screenshot.name,
        )
    except Exception as error:
        report.update(status="failed", error=repr(error))
        raise
    finally:
        (options.out / "report.json").write_text(
            json.dumps(report, ensure_ascii=False, indent=2) + "\n"
        )
        if opened:
            browser.pw("close")


if __name__ == "__main__":
    main()
