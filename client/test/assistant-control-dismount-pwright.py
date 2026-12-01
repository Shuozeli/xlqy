"""Prove source Assistant start and stop dismount through real Chrome/Pwright."""

from __future__ import annotations

import argparse
import hashlib
import json
import subprocess
import time
import uuid
from pathlib import Path

from gameplay_browser import GameBrowser
from gameplay_browser.driver import E2E_CHROME  # noqa: E402

R = "JSON.parse(window.xlqy_render())"
C = R + ".assistant_config_ui"
MAP_NAME = "杭州城"


def sha256(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def window(browser: GameBrowser, opened: bool = True) -> None:
    current = "Assistant" in browser.ev("JSON.parse(window.xlqy_ui_state()).open")
    if current != opened:
        browser.click("hud.assistant-toggle")
    browser.wait(
        "JSON.parse(window.xlqy_ui_state()).open.includes('Assistant')==="
        + str(opened).lower()
    )


def create_character(browser: GameBrowser, account: str) -> None:
    browser.pw("open", browser.url)
    browser.wait("window.xlqy_ready===true&&document.visibilityState==='visible'")
    browser.websocket_preflight()
    browser.forget_remembered_login()
    browser.click("session.login.clear")
    for field, value in (("account", account), ("password", "play")):
        browser.click("session.login." + field)
        for character in value:
            browser.pw("press", character)
    browser.click("session.login.register")
    browser.wait("JSON.parse(window.xlqy_session_state()).screen==='CharacterSelect'")
    browser.click("session.character-select.create")
    browser.wait("JSON.parse(window.xlqy_session_state()).screen==='CharacterCreate'")
    browser.click("session.character-create.choice.taoist-female")
    browser.click("session.character-create.name")
    for character in "Ctl" + account[2:]:
        browser.pw("press", character)
    browser.click("session.character-create.confirm")
    browser.wait("JSON.parse(window.xlqy_session_state()).screen==='Game'")
    browser.ready()


def open_existing_character(
    browser: GameBrowser, account: str, character: str
) -> None:
    """Open the declarative account used by the deterministic lifecycle test."""
    browser.pw("open", browser.url)
    browser.wait("window.xlqy_ready===true&&document.visibilityState==='visible'")
    browser.websocket_preflight()
    browser.wait(
        "(()=>{const s=JSON.parse(window.xlqy_session_state()),r="
        + R
        + ";return s.screen==='Game'&&s.account==="
        + json.dumps(account)
        + "&&r.hud?.name==="
        + json.dumps(character)
        + ";})()"
    )
    browser.ready()


def set_isolated_config(
    browser: GameBrowser, *, combat: bool, auto_mount: bool
) -> dict[str, object]:
    """Save only the activity required by the current AAA phase."""
    window(browser)
    browser.click("assistant.tab.基本设置")
    browser.wait(C + ".initialized===true")
    for code, kind in (
        (0, "pickup"),
        (1, "skin"),
        (2, "gather"),
        (3, "mine"),
        (4, "combat"),
    ):
        enabled = browser.ev(
            C + f".draft_activities.some(a=>a.kind==='{kind}'&&a.enabled)"
        )
        if enabled != (kind == "combat" and combat):
            browser.click(f"assistant.activity.{code}.toggle")
    for field, control in (
        ("draft_medicine.enabled", "assistant.medicine.master"),
        ("draft_meditation.enabled", "assistant.meditation.master"),
        ("draft_escape.enabled", "assistant.escape.master"),
        ("draft_chat.enabled", "assistant.chat.master"),
        ("draft_auto_team", "assistant.auto-team.master"),
        ("draft_auto_open_package", "assistant.auto-open-package.master"),
        ("draft_auto_repair", "assistant.auto-repair.master"),
        ("draft_auto_identify", "assistant.auto-identify.master"),
    ):
        if browser.ev(C + "." + field):
            browser.click(control)
    if browser.ev(C + ".draft_auto_mount") != auto_mount:
        browser.click("assistant.auto-mount.master")
    browser.click("assistant.tab.保护助手")
    if browser.ev(C + ".draft_efficiency.enabled"):
        browser.click("assistant.efficiency.enabled")
    browser.click("assistant.tab.技能助手")
    for index in range(6):
        if not browser.ev(C + f".draft_attack_skills[{index}].disabled"):
            browser.click(f"assistant.skill.attack.{index}.toggle")
    for index in range(4):
        if not browser.ev(C + f".draft_support_skills[{index}].disabled"):
            browser.click(f"assistant.skill.buff.{index}.toggle")
    if browser.ev(C + ".dirty"):
        browser.click("assistant.save")
        browser.wait("!" + C + ".dirty&&!" + C + ".saving")
    saved = browser.ev(C)
    activities = {row["kind"]: row["enabled"] for row in saved["saved_activities"]}
    if activities.get("combat") is not combat:
        raise AssertionError(f"combat save mismatch: {activities}")
    if any(enabled for kind, enabled in activities.items() if kind != "combat"):
        raise AssertionError(f"non-combat activity remained enabled: {activities}")
    if saved["saved_auto_mount"] is not auto_mount:
        raise AssertionError("auto-mount save mismatch")
    return {
        "revision": saved["base_revision"],
        "activities": activities,
        "auto_mount": saved["saved_auto_mount"],
    }


def observation(browser: GameBrowser) -> dict[str, object]:
    return browser.ev(
        "(()=>{const r="
        + R
        + ",u=JSON.parse(window.xlqy_ui_state());return {map:r.map_name,"
        "player:{name:r.player.name,action:r.player.action,confirmed:r.player.confirmed,"
        "sprite_drawn:r.player.sprite_drawn,mount_sprite_drawn:r.player.mount_sprite_drawn},"
        "mounted:r.character_state?.mounted===true,ui_mounted:u.mounted===true,"
        "assistant:r.assistant_status_ui,actors:r.actor_sprites,"
        "enemy_count:r.entities.filter(e=>e.kind==='enemy').length,chat:r.chat};})()"
    )


def assert_dismounted(
    value: dict[str, object], phase: str, *, require_stand: bool
) -> None:
    player = value["player"]
    if value["mounted"] or value["ui_mounted"]:
        raise AssertionError(f"{phase} remained mounted: {value}")
    if require_stand and player["action"] != "站立":
        raise AssertionError(f"{phase} did not stand: {value}")
    if player["mount_sprite_drawn"]:
        raise AssertionError(f"{phase} retained the mount sprite: {value}")


def assert_stand_was_published(
    history: dict[str, object], player_id: str, phase: str
) -> None:
    poses = [
        event
        for event in history["events"]
        if event["event"] == "pose" and event["id"] == player_id
    ]
    if not poses or poses[0]["pose"] != "stand":
        raise AssertionError(f"{phase} did not publish stand first: {history}")


def assert_stop_order(history: dict[str, object], player_id: str) -> None:
    player_events = [event for event in history["events"] if event.get("id") == player_id]
    stopped = next(
        (event for event in player_events if event["event"] == "motion_stopped"),
        None,
    )
    stand = next(
        (
            event
            for event in player_events
            if event["event"] == "pose" and event["pose"] == "stand"
        ),
        None,
    )
    if stopped is None or stand is None or stopped["seq"] >= stand["seq"]:
        raise AssertionError(f"stop did not publish motion-stop before stand: {history}")
    if any(
        event["event"] == "motion_plan" and event["seq"] > stand["seq"]
        for event in player_events
    ):
        raise AssertionError(f"player received a new motion plan after stand: {history}")


def added_chat_texts(before: list[dict], after: list[dict]) -> list[str]:
    """Return messages added after an action, including repeated identical lines."""
    unmatched = [dict(line) for line in before]
    added: list[str] = []
    for line in after:
        candidate = dict(line)
        if candidate in unmatched:
            unmatched.remove(candidate)
        else:
            added.append(str(candidate.get("text", "")))
    return added


def assert_stop_mount_result(
    value: dict[str, object], before_chat: list[dict]
) -> dict[str, object]:
    """Validate source GetDownMount success or its two ordinary transient denials."""
    if value["player"]["action"] != "站立" and value["player"]["action"] != "骑站":
        raise AssertionError(f"accepted stop did not stand: {value}")
    if not value["mounted"]:
        assert_dismounted(value, "accepted stop", require_stand=True)
        return {"outcome": "dismounted", "reason": None}

    if not value["ui_mounted"] or not value["player"]["mount_sprite_drawn"]:
        raise AssertionError(f"mounted stop projections disagree: {value}")
    messages = added_chat_texts(before_chat, value["chat"])
    allowed = {"上下坐骑过于频繁", "不能在这里下坐骑"}
    reasons = [message for message in messages if message in allowed]
    if len(reasons) != 1:
        raise AssertionError(
            f"mounted stop lacked one source transient dismount refusal: {messages}"
        )
    return {"outcome": "ordinary-dismount-refused", "reason": reasons[0]}


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--url", required=True)
    parser.add_argument("--work-dir", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--account")
    parser.add_argument("--character")
    options = parser.parse_args()
    options.work_dir = options.work_dir.resolve()
    options.out = options.out.resolve()
    assert not options.work_dir.exists(), "task-specific Pwright directory already exists"
    assert not options.out.exists(), "preserve prior browser evidence"
    options.work_dir.mkdir(parents=True)
    options.out.mkdir(parents=True)

    subprocess.run([E2E_CHROME, "start"], check=True, capture_output=True, text=True)
    chrome = subprocess.run(
        [E2E_CHROME, "status"], check=True, capture_output=True, text=True
    ).stdout.strip()
    browser = GameBrowser(options.work_dir)
    browser.url = options.url
    report: dict[str, object] = {
        "status": "running",
        "scope": "source-assistant-start-stop-stand-dismount",
        "chrome": chrome,
        "url": options.url,
        "steps": {},
    }
    try:
        # Arrange: a genuine fresh character with the source starter mount, no
        # activity scheduler and no automatic remount.
        if (options.account is None) != (options.character is None):
            raise AssertionError("--account and --character must be provided together")
        account = options.account or ("ac" + uuid.uuid4().hex[:8])
        report["account"] = account
        if options.character is None:
            create_character(browser, account)
        else:
            open_existing_character(browser, account, options.character)
        ready = observation(browser)
        equip = browser.ev(R + ".inventory_state.equip")
        mount = next((item for item in equip if item["index"] == 8), None)
        if ready["map"] != MAP_NAME or mount is None:
            raise AssertionError(f"starter mount gate failed: {ready}, {equip}")
        report["steps"]["ready"] = {"observation": ready, "mount": mount}
        report["steps"]["isolated_start_config"] = set_isolated_config(
            browser, combat=False, auto_mount=False
        )
        window(browser, False)
        if browser.ev("JSON.parse(window.xlqy_ui_state()).mounted"):
            time.sleep(1.1)
            browser.pw("press", "Q")
            browser.wait("!JSON.parse(window.xlqy_ui_state()).mounted")
        time.sleep(1.1)
        browser.pw("press", "Q")
        browser.wait(
            "(()=>{const r="
            + R
            + ";return r.character_state?.mounted===true"
            "&&r.player.action==='骑站'&&r.player.mount_sprite_drawn===true;})()"
        )
        mounted_before_start = observation(browser)
        report["steps"]["mounted_before_start"] = mounted_before_start
        browser.pw(
            "screenshot", "--filename", str(options.out / "mounted-before-start.png")
        )

        # Act: use the original footer checkbox after the ordinary mount
        # cooldown. A riding-still actor is already NPC_STAND in the source,
        # so GetDownMount only dismounts it; the next RandomMove callback may
        # publish Run immediately afterward.
        time.sleep(1.1)
        window(browser)
        player_id = "entity/player/" + mounted_before_start["player"]["name"]
        start_cursor = browser.ev(
            "JSON.parse(window.xlqy_transport_history(0)).latest"
        )
        browser.click("assistant.start")
        browser.wait(
            "(()=>{const r="
            + R
            + ";return r.assistant_status_ui.running===true"
            "&&r.character_state?.mounted===false"
            "&&r.player.mount_sprite_drawn===false;})()"
        )
        after_start = observation(browser)
        start_transport = browser.ev(
            f"JSON.parse(window.xlqy_transport_history({start_cursor}))"
        )
        assert_dismounted(after_start, "accepted start", require_stand=False)
        report["steps"]["after_start"] = after_start
        report["steps"]["start_transport"] = start_transport
        browser.pw("screenshot", "--filename", str(options.out / "after-start.png"))

        # Arrange: stop the on-foot route before changing the auto-mount
        # policy. Source AutoMount runs only when RandomMove chooses a fresh
        # destination; waiting for an arbitrary existing route to finish makes
        # this proof depend on the random route length.
        window(browser)
        browser.click("assistant.stop")
        browser.wait(
            "(()=>{const r="
            + R
            + ";return !r.assistant_status_ui.running"
            "&&r.character_state?.mounted===false&&r.player.action==='站立';})()"
        )
        report["steps"]["after_first_stop"] = observation(browser)

        # Act: enable only source auto-mount while idle, then start a new run.
        # Its first RandomMove branch must mount through the ordinary SetMount
        # handler and publish a mounted authoritative motion plan.
        report["steps"]["isolated_stop_config"] = set_isolated_config(
            browser, combat=False, auto_mount=True
        )
        window(browser, False)
        time.sleep(1.1)
        auto_mount_cursor = browser.ev(
            "JSON.parse(window.xlqy_transport_history(0)).latest"
        )
        window(browser)
        browser.click("assistant.start")
        browser.wait(
            "(()=>{const r="
            + R
            + ";return r.assistant_status_ui.running===true"
            "&&r.character_state?.mounted===true&&r.player.mount_sprite_drawn===true"
            "&&r.player.action==='骑行'&&r.assistant_status_ui.target_entity_id===''"
            "&&r.actor_sprites.failed===0;})()"
        )
        mounted_before_stop = observation(browser)
        auto_mount_transport = browser.ev(
            f"JSON.parse(window.xlqy_transport_history({auto_mount_cursor}))"
        )
        mounted_plans = [
            event
            for event in auto_mount_transport["events"]
            if event.get("event") == "motion_plan"
            and event.get("id") == player_id
            and event.get("mounted") is True
        ]
        if not mounted_plans:
            raise AssertionError(
                f"auto-mount did not publish a mounted plan: {auto_mount_transport}"
            )
        report["steps"]["mounted_before_stop"] = mounted_before_stop
        report["steps"]["auto_mount_transport"] = auto_mount_transport
        browser.pw(
            "screenshot", "--filename", str(options.out / "mounted-before-stop.png")
        )

        # Act: stop from the same original footer control. GetDownMount first
        # publishes Stand and then uses the ordinary SetMount transaction. That
        # transaction may preserve the mount when its source cooldown or current
        # terrain rule rejects dismounting; such a refusal must be visible in
        # chat rather than being mistaken for a failed Assistant stop.
        time.sleep(1.1)
        browser.wait(
            "(()=>{const r="
            + R
            + ";return r.assistant_status_ui.running===true"
            "&&r.character_state?.mounted===true&&r.player.action==='骑行';})()"
        )
        window(browser)
        stop_cursor = browser.ev(
            "JSON.parse(window.xlqy_transport_history(0)).latest"
        )
        chat_before_stop = browser.ev(R + ".chat")
        browser.click("assistant.stop")
        browser.wait(
            "(()=>{const r="
            + R
            + ";return r.assistant_status_ui.running===false"
            "&&['站立','骑站'].includes(r.player.action);})()"
        )
        after_stop = observation(browser)
        stop_transport = browser.ev(
            f"JSON.parse(window.xlqy_transport_history({stop_cursor}))"
        )
        stop_mount_result = assert_stop_mount_result(after_stop, chat_before_stop)
        assert_stand_was_published(stop_transport, player_id, "accepted stop")
        assert_stop_order(stop_transport, player_id)
        stable_position = after_stop["player"]["confirmed"]
        time.sleep(1.2)
        stable = observation(browser)
        if stable["assistant"]["running"]:
            raise AssertionError("Assistant restarted after accepted stop")
        if stable["player"]["confirmed"] != stable_position:
            raise AssertionError(f"movement continued after stop: {after_stop} -> {stable}")
        if stop_mount_result["outcome"] == "dismounted":
            assert_dismounted(stable, "stopped stability sample", require_stand=True)
        elif not (
            stable["mounted"]
            and stable["ui_mounted"]
            and stable["player"]["action"] == "骑站"
            and stable["player"]["mount_sprite_drawn"]
        ):
            raise AssertionError(f"refused mount state was not stable: {stable}")
        report["steps"]["after_stop"] = after_stop
        report["steps"]["stop_mount_result"] = stop_mount_result
        report["steps"]["stop_transport"] = stop_transport
        report["steps"]["stable_after_stop"] = stable
        browser.pw("screenshot", "--filename", str(options.out / "after-stop.png"))
        report["status"] = "passed"
    except Exception as error:
        report.update(status="failed", error=repr(error))
        try:
            report["failure"] = observation(browser)
            browser.pw("screenshot", "--filename", str(options.out / "failure.png"))
        except Exception as diagnostic_error:  # noqa: BLE001
            report["diagnostic_error"] = repr(diagnostic_error)
        raise
    finally:
        try:
            if browser.ev(R + ".assistant_status_ui.running"):
                window(browser)
                browser.click("assistant.stop")
                browser.wait("!" + R + ".assistant_status_ui.running")
        except Exception as cleanup_error:  # noqa: BLE001
            report.update(status="failed", cleanup_error=repr(cleanup_error))
        try:
            browser.pw("close")
        except Exception as cleanup_error:  # noqa: BLE001
            report.update(status="failed", browser_cleanup_error=repr(cleanup_error))
        report_path = options.out / "report.json"
        report_path.write_text(json.dumps(report, ensure_ascii=False, indent=2) + "\n")
        report["report_sha256"] = sha256(report_path)
        print(
            json.dumps(
                {"status": report["status"], "report": str(report_path)},
                ensure_ascii=False,
            )
        )


if __name__ == "__main__":
    main()
