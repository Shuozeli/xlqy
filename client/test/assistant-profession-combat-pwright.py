"""Prove source Assistant combat for one real skill from each profession."""

from __future__ import annotations

import argparse
import hashlib
import json
import subprocess
import time
from pathlib import Path
from urllib.parse import urlencode
from urllib.request import Request, urlopen

from gameplay_browser import GameBrowser
from gameplay_browser.driver import E2E_CHROME  # noqa: E402

R = "JSON.parse(window.xlqy_render())"
C = R + ".assistant_config_ui"
TARGET_NAME = "八卦极冰阵"
TARGET_ID = "entity/npc-spawn/debug-combat-showcase/八卦极冰阵/000"
CASES = (
    ("warrior-male", "释家", "释家/密宗/001", "央掘魔罗斩"),
    ("mage-male", "儒家", "儒家/火系/001", "灵台幻火"),
    ("taoist-male", "道家", "道家/符术/001", "乾坤符"),
)


def assess_source_defaults(config: dict, ui_control_ids: list[str]) -> dict[str, object]:
    attack = config["saved_attack_skills"]
    support = config["saved_support_skills"]
    expected_controls = {
        f"assistant.skill.{group}.{index}.{suffix}"
        for group, count in (("attack", 6), ("buff", 4))
        for index in range(count)
        for suffix in ("toggle", "select", "interval")
    }
    checks = {
        "synchronized_clean_profile": config["initialized"] is True
        and config["dirty"] is False,
        "six_source_attack_slots": len(attack) == 6
        and all(
            slot["quick_slot"] == index
            and slot["disabled"] is False
            and slot["skill_id"] == ""
            and slot["min_interval_ms"] == 3_000
            for index, slot in enumerate(attack)
        ),
        "four_source_support_slots": len(support) == 4
        and all(
            slot["quick_slot"] == index + 6
            and slot["disabled"] is False
            and slot["skill_id"] == ""
            and slot["min_interval_ms"] == 30_000
            for index, slot in enumerate(support)
        ),
        "all_thirty_source_controls_visible": expected_controls.issubset(ui_control_ids),
    }
    if not all(checks.values()):
        raise AssertionError(checks)
    return {
        "passed": True,
        "checks": checks,
        "attack_quick_slots": [slot["quick_slot"] for slot in attack],
        "support_quick_slots": [slot["quick_slot"] for slot in support],
        "visible_source_controls": len(expected_controls),
    }


def character_name(account_prefix: str, index: int) -> str:
    """Derive a short run-unique character name from the account namespace."""
    digest = hashlib.sha256(account_prefix.encode("utf-8")).hexdigest()[:6]
    return f"Apc{digest}{index}"


def sha256(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def post(endpoint: str, params: dict[str, object] | None = None) -> dict[str, object]:
    suffix = "?" + urlencode(params) if params else ""
    with urlopen(Request(endpoint + suffix, method="POST"), timeout=30) as response:
        payload = response.read()
        return {
            "status": response.status,
            "content_type": response.headers.get("Content-Type"),
            "bytes": len(payload),
        }


def ensure_window(browser: GameBrowser, opened: bool) -> None:
    current = "Assistant" in browser.ev("JSON.parse(window.xlqy_ui_state()).open")
    if current != opened:
        browser.click("hud.assistant-toggle")
    browser.wait(
        "JSON.parse(window.xlqy_ui_state()).open.includes('Assistant')==="
        + str(opened).lower()
    )


def create_character(
    browser: GameBrowser, url: str, account: str, choice: str, character: str
) -> None:
    browser.pw("open", url)
    browser.wait("window.xlqy_ready===true&&document.visibilityState==='visible'")
    browser.websocket_preflight()
    browser.forget_remembered_login()
    browser.click("session.login.clear")
    for field, value in (("account", account), ("password", "playpass")):
        browser.click("session.login." + field)
        for letter in value:
            browser.pw("press", letter)
    browser.register(account, "playpass")
    browser.wait("JSON.parse(window.xlqy_session_state()).screen==='CharacterSelect'")
    browser.click("session.character-select.create")
    browser.wait("JSON.parse(window.xlqy_session_state()).screen==='CharacterCreate'")
    browser.click("session.character-create.choice." + choice)
    browser.click("session.character-create.name")
    for letter in character:
        browser.pw("press", letter)
    browser.click("session.character-create.confirm")
    browser.wait("JSON.parse(window.xlqy_session_state()).screen==='Game'")
    browser.ready()
    browser.wait(C + ".initialized===true")


def verify_source_defaults(
    browser: GameBrowser, screenshot: Path
) -> dict[str, object]:
    ensure_window(browser, True)
    browser.click("assistant.tab.技能助手")
    browser.wait(
        "(()=>{const ids=new Set("
        + R
        + ".ui_trace.nodes.filter(n=>n.visible&&n.rect).map(n=>n.id));return "
        + "ids.has('assistant.skill.attack.5.select')&&"
        + "ids.has('assistant.skill.buff.3.interval');})()"
    )
    config = browser.ev(C)
    ui_control_ids = browser.ev(
        R
        + ".ui_trace.nodes.filter(n=>n.visible&&n.rect&&n.id.startsWith('assistant.skill.')).map(n=>n.id)"
    )
    assessment = assess_source_defaults(config, ui_control_ids)
    browser.pw("screenshot", "--filename", str(screenshot))
    assessment["screenshot"] = screenshot.name
    assessment["screenshot_sha256"] = sha256(screenshot)
    return assessment


def configure_combat(browser: GameBrowser) -> int:
    before_revision = browser.ev(C + ".server_revision")
    browser.ev("window.xlqy_cmd('assistantconfigcombat');true")
    browser.wait(
        "(()=>{const c="
        + C
        + ";return c.server_revision>"
        + str(before_revision)
        + "&&c.saved_activities.length===1&&c.saved_activities[0].kind==='combat';})()"
    )
    ensure_window(browser, True)
    browser.click("assistant.tab.过滤助手")
    browser.click("assistant.filters.4.lines")
    browser.pw("press", "Meta+a")
    browser.pw("type", TARGET_NAME)
    browser.wait(
        "(()=>{const a="
        + C
        + ".draft_activities.find(a=>a.kind==='combat');return "
        + "a?.name_filter_enabled===true&&a.include_exact_names.length===1&&"
        + "a.include_exact_names[0]==="
        + json.dumps(TARGET_NAME, ensure_ascii=False)
        + ";})()"
    )
    revision = browser.ev(C + ".server_revision")
    browser.click("assistant.save")
    browser.wait(
        "(()=>{const c="
        + C
        + ",a=c.saved_activities.find(a=>a.kind==='combat');return "
        + f"c.server_revision>{revision}&&!c.saving&&!c.dirty&&"
        + "a?.include_exact_names.length===1&&a.include_exact_names[0]==="
        + json.dumps(TARGET_NAME, ensure_ascii=False)
        + ";})()"
    )
    return browser.ev(C + ".server_revision")


def assess_case(
    *,
    player_id: str,
    target_id: str,
    skill_id: str,
    skill_name: str,
    history: dict,
    render: dict,
) -> dict[str, object]:
    events = history["events"]
    player_offense = [
        event
        for event in events
        if event["actor_id"] == player_id and event["kind_code"] in (1, 2)
    ]
    accepted = [
        event
        for event in player_offense
        if event["kind_code"] == 2
        and event["skill_id"] == skill_id
        and event["target_id"] == target_id
        and event["result_code"] == 1
    ]
    hits = [
        event
        for event in player_offense
        if event["kind_code"] == 2
        and event["skill_id"] == skill_id
        and event["target_id"] == target_id
        and event["result_code"] in (3, 5)
    ]
    if not player_offense:
        raise AssertionError("assistant produced no player offense")
    if player_offense[0]["kind_code"] != 2:
        raise AssertionError(
            "assistant inserted a player basic attack before its skill"
        )
    if not accepted or not hits:
        raise AssertionError("assistant skill did not complete accepted -> hit")
    if accepted[0]["ability"] != skill_name or hits[0]["ability"] != skill_name:
        raise AssertionError("action history lost the selected source skill name")
    target = next(
        (entity for entity in render["entities"] if entity["id"] == target_id), None
    )
    if not target or target["rendered_as"] != "sprite":
        raise AssertionError("combat target is not rendered as a sprite")
    if render["actor_sprites"]["failed"] != 0 or not render["player"]["sprite_drawn"]:
        raise AssertionError("player/actor render gate regressed")
    presentations = [
        event
        for event in render["skill_presentation_events"]
        if event["skill_id"] == skill_id
    ]
    if not any(event["kind"] == "released" for event in presentations):
        raise AssertionError("skill hit lacks a released presentation event")
    return {
        "passed": True,
        "first_player_offense_seq": player_offense[0]["seq"],
        "accepted_seq": accepted[0]["seq"],
        "hit_seq": hits[0]["seq"],
        "hit_target_life": hits[0]["target_life"],
        "player_basic_attack_absent_before_skill": True,
        "target_rendered_as": target["rendered_as"],
        "presentation_kinds": sorted({event["kind"] for event in presentations}),
    }


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--url", required=True)
    parser.add_argument("--backend-url", required=True)
    parser.add_argument("--work-dir", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--account-prefix", default="apc927")
    options = parser.parse_args()
    options.work_dir = options.work_dir.resolve()
    options.out = options.out.resolve()
    assert not options.work_dir.exists(), (
        "task-specific Pwright directory already exists"
    )
    assert not options.out.exists(), "preserve prior browser evidence"
    options.work_dir.mkdir(parents=True)
    options.out.mkdir(parents=True)

    subprocess.run([E2E_CHROME, "start"], check=True, capture_output=True, text=True)
    chrome = subprocess.run(
        [E2E_CHROME, "status"], check=True, capture_output=True, text=True
    ).stdout.strip()
    browser = GameBrowser(options.work_dir)
    report: dict[str, object] = {
        "status": "running",
        "scenario": "source-assistant-three-profession-real-skill-combat",
        "url": options.url,
        "backend_url": options.backend_url,
        "chrome": chrome,
        "cases": [],
    }
    opened = False
    try:
        for index, (choice, profession, skill_id, skill_name) in enumerate(CASES, 1):
            account = f"{options.account_prefix}{index}"
            character = character_name(options.account_prefix, index)
            create_character(browser, options.url, account, choice, character)
            opened = True
            defaults_screenshot = (
                options.out / f"{index:02d}-{profession}-source-defaults.png"
            )
            source_defaults = verify_source_defaults(browser, defaults_screenshot)
            browser.ev(
                "window.xlqy_cmd("
                + json.dumps(f"setupskill {skill_id} 1", ensure_ascii=False)
                + ");true"
            )
            browser.wait(
                R
                + ".hud.quick_skill_ids[0]==="
                + json.dumps(skill_id, ensure_ascii=False)
            )
            position = browser.ev(R + ".player.confirmed")
            arranged = post(
                options.backend_url.rstrip("/") + "/debug/simulation/combat/showcase",
                {
                    "map": "杭州城",
                    "name": TARGET_NAME,
                    "x": position[0] + 96,
                    "y": position[1],
                    "count": 1,
                    "reset": "true",
                },
            )
            browser.wait(
                "(()=>{const r="
                + R
                + ",e=r.entities.find(e=>e.id==="
                + json.dumps(TARGET_ID, ensure_ascii=False)
                + ");return e?.hp>0&&e.rendered_as==='sprite'&&r.actor_sprites.failed===0;})()"
            )
            config_revision = configure_combat(browser)
            baseline = browser.ev("JSON.parse(window.xlqy_action_history(0)).latest")
            ensure_window(browser, True)
            browser.click("assistant.start")
            browser.wait(R + ".assistant_status_ui.running===true")
            ensure_window(browser, False)
            player_id = "entity/player/" + character
            browser.wait(
                "(()=>JSON.parse(window.xlqy_action_history("
                + str(baseline)
                + ")).events.some(e=>e.actor_id==="
                + json.dumps(player_id)
                + "&&e.target_id==="
                + json.dumps(TARGET_ID, ensure_ascii=False)
                + "&&e.skill_id==="
                + json.dumps(skill_id, ensure_ascii=False)
                + "&&e.kind_code===2&&(e.result_code===3||e.result_code===5)))()"
            )
            time.sleep(0.4)
            history = browser.ev(f"JSON.parse(window.xlqy_action_history({baseline}))")
            render = browser.ev(R)
            assessment = assess_case(
                player_id=player_id,
                target_id=TARGET_ID,
                skill_id=skill_id,
                skill_name=skill_name,
                history=history,
                render=render,
            )
            screenshot = options.out / f"{index:02d}-{profession}-{skill_name}.png"
            browser.pw("screenshot", "--filename", str(screenshot))
            report["cases"].append(
                {
                    "profession": profession,
                    "choice": choice,
                    "account": account,
                    "character": character,
                    "skill_id": skill_id,
                    "skill_name": skill_name,
                    "config_revision": config_revision,
                    "source_defaults": source_defaults,
                    "fixture": arranged,
                    "assessment": assessment,
                    "screenshot": screenshot.name,
                    "screenshot_sha256": sha256(screenshot),
                    "history": history,
                }
            )
            ensure_window(browser, True)
            browser.click("assistant.stop")
            browser.wait("!" + R + ".assistant_status_ui.running")
            post(
                options.backend_url.rstrip("/") + "/debug/simulation/map/restore",
                {"map": "杭州城"},
            )
            browser.pw("close")
            opened = False
        report["status"] = "passed"
    except Exception as error:
        report.update(status="failed", error=repr(error))
        if opened:
            try:
                report["failure"] = browser.ev(R)
                browser.pw("screenshot", "--filename", str(options.out / "failure.png"))
            except Exception as diagnostic_error:  # noqa: BLE001
                report["diagnostic_error"] = repr(diagnostic_error)
        raise
    finally:
        try:
            post(
                options.backend_url.rstrip("/") + "/debug/simulation/map/restore",
                {"map": "杭州城"},
            )
        except Exception as cleanup_error:  # noqa: BLE001
            report["fixture_cleanup_error"] = repr(cleanup_error)
            report["status"] = "failed"
        if opened:
            try:
                browser.pw("close")
            except Exception as cleanup_error:  # noqa: BLE001
                report["browser_cleanup_error"] = repr(cleanup_error)
                report["status"] = "failed"
        (options.out / "report.json").write_text(
            json.dumps(report, ensure_ascii=False, indent=2) + "\n"
        )
        print(json.dumps({"status": report["status"]}, ensure_ascii=False))


if __name__ == "__main__":
    main()
