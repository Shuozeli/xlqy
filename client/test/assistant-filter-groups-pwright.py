"""Prove the four original Assistant filter memos remain independent."""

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
GROUPS = (
    ("pickup", 0, ["并蒂莲", "", "并蒂莲"]),
    ("combat", 4, ["杭州城盗匪", "七彩锦鸡"]),
    ("gather", 2, ["二级药草,原样", " 莲花 "]),
    ("mine", 3, ["铁矿石", "", "金矿石", ""]),
)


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


def filters(config: dict, side: str = "draft") -> dict[str, dict]:
    return {
        row["kind"]: {
            "activity_enabled": row["enabled"],
            "filter_enabled": row["name_filter_enabled"],
            "lines": row["include_exact_names"],
        }
        for row in config[f"{side}_activities"]
        if row["kind"] in {kind for kind, _, _ in GROUPS}
    }


def expected() -> dict[str, dict]:
    return {
        kind: {
            "activity_enabled": False,
            "filter_enabled": True,
            "lines": lines,
        }
        for kind, _, lines in GROUPS
    }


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
    checks = {
        "all_activity_schedulers_stayed_off": all(
            not row["activity_enabled"] for row in evidence["saved"].values()
        ),
        "four_groups_edited_independently": [
            row["kind"] for row in evidence["transitions"]
        ]
        == [kind for kind, _, _ in GROUPS]
        and all(row["other_groups_unchanged"] for row in evidence["transitions"]),
        "typing_did_not_enable_filters": all(
            row["filter_stayed_disabled_while_typing"]
            for row in evidence["transitions"]
        ),
        "exact_blank_duplicate_comma_and_space_lines_saved": evidence["saved"]
        == expected(),
        "browser_relogin_recovered_exact_filters": evidence["persisted"]
        == evidence["saved"],
        "real_pointer_and_keyboard_only": evidence["drivers"]
        and all(driver in {"real-pointer", "real-keyboard"} for driver in evidence["drivers"]),
        "all_source_controls_visible_after_relogin": set(evidence["visible_controls"])
        == {
            f"assistant.filters.{activity}.{suffix}"
            for _, activity, _ in GROUPS
            for suffix in ("enabled", "lines")
        },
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


def replace_memo(browser: GameBrowser, activity: int, lines: list[str]) -> None:
    browser.click(f"assistant.filters.{activity}.lines")
    browser.pw("press", "Meta+a")
    browser.pw("press", "Backspace")
    for index, line in enumerate(lines):
        if index:
            browser.pw("press", "Enter")
        if line:
            browser.pw("type", line)


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--url", required=True)
    parser.add_argument("--work-dir", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    options = parser.parse_args()
    options.work_dir = options.work_dir.resolve()
    options.out = options.out.resolve()
    assert not options.work_dir.exists(), "preserve prior Pwright state"
    assert not options.out.exists(), "preserve prior filter-group evidence"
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
        "scenario": "source-assistant-four-independent-filter-memos",
        "url": options.url,
        "chrome": chrome,
        "drivers": [],
        "transitions": [],
        "render_gates": [],
        "screenshots": [],
    }
    try:
        # Arrange: a genuine fresh character, with every activity scheduler
        # disabled so filter switches cannot accidentally enable activities.
        account = "fg" + uuid.uuid4().hex[:8]
        evidence["account"] = account
        LIFECYCLE.create_character(browser, account)
        evidence["render_gates"].append(render_gate(browser))
        LIFECYCLE.window(browser)
        initial = browser.ev(C)
        for activity, kind in enumerate(("pickup", "skin", "gather", "mine", "combat")):
            row = next(row for row in initial["draft_activities"] if row["kind"] == kind)
            if row["enabled"]:
                browser.click(f"assistant.activity.{activity}.toggle")
                evidence["drivers"].append("real-pointer")
        browser.click("assistant.tab.过滤助手")
        evidence["drivers"].append("real-pointer")

        # Act: edit each source memo, prove earlier groups remain byte-for-byte
        # stable, then toggle only that group's independent filter checkbox.
        for kind, activity, lines in GROUPS:
            before = filters(browser.ev(C))
            replace_memo(browser, activity, lines)
            evidence["drivers"].extend(
                ["real-pointer", *["real-keyboard"] * (2 + len(lines))]
            )
            browser.wait(
                "(()=>{const a="
                + C
                + f".draft_activities.find(a=>a.kind==='{kind}');return "
                + "JSON.stringify(a?.include_exact_names)===JSON.stringify("
                + json.dumps(lines, ensure_ascii=False)
                + ")"
                + ";})()"
            )
            typed = filters(browser.ev(C))
            stayed_disabled = typed[kind]["filter_enabled"] is False
            other_unchanged = all(
                typed[other] == before[other] for other in before if other != kind
            )
            browser.click(f"assistant.filters.{activity}.enabled")
            evidence["drivers"].append("real-pointer")
            browser.wait(
                C
                + f".draft_activities.find(a=>a.kind==='{kind}')"
                ".name_filter_enabled===true"
            )
            changed = filters(browser.ev(C))
            assert changed[kind]["lines"] == lines, changed
            assert changed[kind]["activity_enabled"] is False, changed
            assert all(
                changed[other] == before[other] for other in before if other != kind
            ), changed
            evidence["transitions"].append(
                {
                    "kind": kind,
                    "filter_stayed_disabled_while_typing": stayed_disabled,
                    "other_groups_unchanged": other_unchanged,
                    "result": changed[kind],
                }
            )

        browser.click("assistant.save")
        evidence["drivers"].append("real-pointer")
        browser.wait(C + ".server_revision===1&&!" + C + ".dirty&&!" + C + ".saving")
        evidence["saved"] = filters(browser.ev(C), "saved")
        saved_png = options.out / "01-four-filters-saved.png"
        browser.pw("screenshot", "--filename", str(saved_png))
        evidence["screenshots"].append(
            {"file": saved_png.name, "sha256": sha256(saved_png)}
        )

        # Assert: a real login round-trip reconstructs all four groups exactly.
        browser.login(account)
        browser.wait(C + ".initialized&&" + C + ".server_revision===1")
        browser.ready()
        evidence["render_gates"].append(render_gate(browser))
        evidence["persisted"] = filters(browser.ev(C), "saved")
        LIFECYCLE.window(browser)
        browser.click("assistant.tab.过滤助手")
        evidence["drivers"].append("real-pointer")
        # The page drawn by the tab click reaches the trace a frame later.
        browser.wait(
            R + ".ui_trace.nodes.some(n=>n.id==='assistant.filters.4.lines'&&n.visible&&n.rect)"
        )
        visible = browser.ev(
            R
            + ".ui_trace.nodes.filter(n=>n.visible&&n.rect&&n.id.startsWith('assistant.filters.')"
            "&&(n.id.endsWith('.enabled')||n.id.endsWith('.lines'))).map(n=>n.id)"
        )
        evidence["visible_controls"] = sorted(set(visible))
        persisted_png = options.out / "02-four-filters-persisted.png"
        browser.pw("screenshot", "--filename", str(persisted_png))
        evidence["screenshots"].append(
            {"file": persisted_png.name, "sha256": sha256(persisted_png)}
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
