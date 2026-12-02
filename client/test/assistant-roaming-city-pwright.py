"""Prove source RandomMove city rejection and next non-city run in Chrome."""

from __future__ import annotations

import argparse
import hashlib
import json
import subprocess
import time
from pathlib import Path
from urllib.request import Request, urlopen

from gameplay_browser import GameBrowser
from gameplay_browser.driver import E2E_CHROME  # noqa: E402

R = "JSON.parse(window.xlqy_render())"
C = R + ".assistant_config_ui"
S = R + ".assistant_status_ui"
PLAYER = "entity/player/城区漫游甲"
MAP_NAME = "杭州城"
ORIGIN = (17_952, 7_216)
CITY_SAMPLE = (12_652, 8_488)
NON_CITY_SAMPLE = (9_734, 18_406)
NON_CITY_ENDPOINT = (17_952, 12_976)
CITY_QUAD = ((27_919, 9_185), (14_046, 2_231), (322, 9_095), (14_223, 16_040))


def sha256(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def post(url: str) -> int:
    with urlopen(Request(url, method="POST"), timeout=30) as response:
        response.read()
        return response.status


def clock(
    browser: GameBrowser, backend: str, command: str, milliseconds: int = 0
) -> None:
    browser.ev("window.xlqy_time('advance',0);true")
    before = browser.ev(R + ".timeline.seconds") if command == "advance" else None
    suffix = f"/{command}" + (f"/{milliseconds}" if command == "advance" else "")
    assert post(backend.rstrip("/") + "/debug/simulation" + suffix) == 204
    browser.ev(
        "window.xlqy_time(" + json.dumps(command) + "," + str(milliseconds) + ");true"
    )
    if command in {"pause", "resume"}:
        browser.wait(R + ".timeline.paused===" + str(command == "pause").lower())
    else:
        expected = before + milliseconds / 1000
        browser.wait(f"Math.abs({R}.timeline.seconds-{expected})<0.0005")


def window(browser: GameBrowser, opened: bool = True) -> None:
    current = "Assistant" in browser.ev("JSON.parse(window.xlqy_ui_state()).open")
    if current != opened:
        browser.click("hud.assistant-toggle" if opened else "assistant.close")
    browser.wait(
        "JSON.parse(window.xlqy_ui_state()).open.includes('Assistant')==="
        + str(opened).lower()
    )


def set_toggle(
    browser: GameBrowser, expression: str, identifier: str, desired: bool
) -> None:
    if browser.ev(C + "." + expression) is not desired:
        browser.click(identifier)


def configure_roam_only(browser: GameBrowser) -> dict:
    window(browser)
    browser.click("assistant.tab.基本设置")
    browser.wait(C + ".initialized===true")
    for code, kind in enumerate(("pickup", "skin", "gather", "mine", "combat")):
        if browser.ev(C + f".draft_activities.find(a=>a.kind==='{kind}').enabled"):
            browser.click(f"assistant.activity.{code}.toggle")
    for expression, identifier in (
        ("draft_medicine.enabled", "assistant.medicine.master"),
        ("draft_meditation.enabled", "assistant.meditation.master"),
        ("draft_escape.enabled", "assistant.escape.master"),
        ("draft_auto_mount", "assistant.auto-mount.master"),
        ("draft_chat.enabled", "assistant.chat.master"),
        ("draft_auto_team", "assistant.auto-team.master"),
        ("draft_auto_open_package", "assistant.auto-open-package.master"),
        ("draft_auto_repair", "assistant.auto-repair.master"),
        ("draft_auto_identify", "assistant.auto-identify.master"),
    ):
        set_toggle(browser, expression, identifier, False)
    browser.click("assistant.tab.保护助手")
    set_toggle(
        browser, "draft_efficiency.enabled", "assistant.efficiency.enabled", False
    )
    if browser.ev(C + ".dirty"):
        browser.click("assistant.save")
    browser.wait("!" + C + ".dirty&&!" + C + ".saving")
    saved = browser.ev(C)
    window(browser, False)
    return {
        "revision": saved["base_revision"],
        "activities": saved["saved_activities"],
        "auto_mount": saved["saved_auto_mount"],
        "efficiency": saved["saved_efficiency"],
    }


def source_city_contains(point: tuple[int, int]) -> bool:
    top = min(CITY_QUAD, key=lambda value: value[1])
    left = min(CITY_QUAD, key=lambda value: value[0])
    bottom = max(CITY_QUAD, key=lambda value: value[1])
    right = max(CITY_QUAD, key=lambda value: value[0])
    x, y = point
    if y < top[1] or y > bottom[1] or x < left[0] or x > right[0]:
        return False
    relative = [(px - x, py - y) for px, py in (top, left, bottom, right)]
    return all(
        first[0] * second[1] <= second[0] * first[1]
        for first, second in zip(relative, relative[1:] + relative[:1], strict=True)
    )


def observe(browser: GameBrowser) -> dict:
    return browser.ev(
        "(()=>{const r="
        + R
        + ";return {map:r.map,player:{name:r.player.name,confirmed:r.player.confirmed,"
        "action:r.player.action,moving:r.player.moving,route_destination:"
        "r.player.route_destination},assistant:r.assistant_status_ui,"
        "actors:r.actor_sprites};})()"
    )


def motion_plans(history: dict) -> list[dict]:
    return [
        event
        for event in history["events"]
        if event.get("event") == "motion_plan" and event.get("id") == PLAYER
    ]


def assess(evidence: dict) -> dict[str, bool]:
    first = evidence["city_rejected"]
    second = evidence["non_city_running"]
    plans = motion_plans(evidence["transport_after_non_city"])
    checks = {
        "check_map_observed_hangzhou": evidence["initial"]["map"]["name"] == MAP_NAME,
        "source_city_geometry_locked": (
            evidence["expected"]["city_contains"]
            and not evidence["expected"]["non_city_contains"]
        ),
        "first_city_sample_emits_no_motion": (
            first["player"]["confirmed"] == list(ORIGIN)
            and not first["player"]["moving"]
            and not motion_plans(evidence["transport_after_city"])
        ),
        "second_non_city_sample_emits_real_motion": (
            second["player"]["moving"]
            and len(plans) == 1
            and plans[0]["endpoint"] == list(NON_CITY_ENDPOINT)
        ),
        "transport_histories_have_no_gap": (
            evidence["transport_after_city"].get("gap") is False
            and evidence["transport_after_non_city"].get("gap") is False
        ),
        "render_assets_stayed_loaded": all(
            value["actors"]["failed"] == 0
            for value in (evidence["initial"], first, second)
        ),
    }
    if not all(checks.values()):
        raise AssertionError(checks)
    return checks


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--url", required=True)
    parser.add_argument("--backend-url", required=True)
    parser.add_argument("--work-dir", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    args = parser.parse_args()
    args.work_dir = args.work_dir.resolve()
    args.out = args.out.resolve()
    assert not args.work_dir.exists(), "preserve task-specific browser state"
    assert not args.out.exists(), "preserve prior browser evidence"
    args.work_dir.mkdir(parents=True)
    args.out.mkdir(parents=True)

    subprocess.run([E2E_CHROME, "start"], check=True, capture_output=True, text=True)
    chrome = subprocess.run(
        [E2E_CHROME, "status"], check=True, capture_output=True, text=True
    ).stdout.strip()
    browser = GameBrowser(args.work_dir)
    report: dict[str, object] = {
        "status": "running",
        "scope": "source-assistant-random-roaming-and-city-gate",
        "chrome": chrome,
        "expected": {
            "debug_seed": 0,
            "city_sample": CITY_SAMPLE,
            "city_contains": source_city_contains(CITY_SAMPLE),
            "non_city_sample": NON_CITY_SAMPLE,
            "non_city_contains": source_city_contains(NON_CITY_SAMPLE),
            "non_city_endpoint": NON_CITY_ENDPOINT,
        },
    }
    opened = False
    paused = False
    try:
        browser.pw("open", args.url)
        opened = True
        browser.wait("window.xlqy_ready===true&&document.visibilityState==='visible'")
        browser.websocket_preflight()
        browser.wait(
            "(()=>{const s=JSON.parse(window.xlqy_session_state()),r="
            + R
            + ";return s.screen==='Game'&&s.account==='assistant-roaming-city-account'"
            "&&r.hud.name==='城区漫游甲'&&r.map.ready&&r.map.background.ready"
            "&&r.player.sprite_drawn&&r.actor_sprites.failed===0;})()"
        )
        browser.ready()
        clock(browser, args.backend_url, "pause")
        paused = True
        initial = observe(browser)
        if initial["map"]["name"] != MAP_NAME or initial["player"]["confirmed"] != list(
            ORIGIN
        ):
            raise AssertionError(f"wrong fixture origin: {initial}")
        report["initial"] = initial
        report["config"] = configure_roam_only(browser)

        cursor = browser.ev("JSON.parse(window.xlqy_transport_history(0)).latest")
        window(browser)
        browser.click("assistant.start")
        window(browser, False)

        # Act 1: seed 0 samples a source-city point. IsInCity must reject it
        # after remembering the point, without publishing a run command.
        clock(browser, args.backend_url, "advance", 1_000)
        # The controlled clock wakes the socket loop asynchronously. Allow one
        # short presentation turn, then inspect the absence of a motion event.
        time.sleep(0.2)
        report["city_rejected"] = observe(browser)
        report["transport_after_city"] = browser.ev(
            f"JSON.parse(window.xlqy_transport_history({cursor}))"
        )

        # Act 2: the next callback uses seed 1, samples outside the source quad,
        # and publishes the ordinary authoritative movement plan.
        clock(browser, args.backend_url, "advance", 1_000)
        browser.wait(R + ".player.moving===true")
        report["non_city_running"] = observe(browser)
        report["transport_after_non_city"] = browser.ev(
            f"JSON.parse(window.xlqy_transport_history({cursor}))"
        )
        report["checks"] = assess(report)
        browser.pw("screenshot", "--filename", str(args.out / "non-city-running.png"))
        report.update(status="passed", passed=True)
    except Exception as error:
        report.update(status="failed", passed=False, error=repr(error))
        try:
            report["failure"] = observe(browser)
            browser.pw("screenshot", "--filename", str(args.out / "failure.png"))
        except Exception as diagnostic_error:  # noqa: BLE001
            report["diagnostic_error"] = repr(diagnostic_error)
        raise
    finally:
        try:
            if opened and browser.ev(S + ".running"):
                window(browser)
                browser.click("assistant.stop")
                browser.wait("!" + S + ".running")
        except Exception as cleanup_error:  # noqa: BLE001
            report.update(
                status="failed", passed=False, cleanup_error=repr(cleanup_error)
            )
        if paused:
            try:
                clock(browser, args.backend_url, "resume")
            except Exception as resume_error:  # noqa: BLE001
                report.update(
                    status="failed", passed=False, resume_error=repr(resume_error)
                )
        report_path = args.out / "report.json"
        report_path.write_text(
            json.dumps(report, ensure_ascii=False, indent=2) + "\n", encoding="utf-8"
        )
        if opened:
            try:
                browser.pw("close")
            except subprocess.CalledProcessError:
                pass
        print(json.dumps({"status": report["status"], "sha256": sha256(report_path)}))


if __name__ == "__main__":
    main()
