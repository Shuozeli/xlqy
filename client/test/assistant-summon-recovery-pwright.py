"""Prove the source summon heals only while its owner visibly sits.

The original Assistant has a pet-life meditation row, but no summon-life row.
This test therefore damages an ordinarily cast summon through natural combat,
stops the Assistant, returns to a safe map, and uses the ordinary Z sit action.
"""

from __future__ import annotations

import argparse
import importlib.util
import json
import subprocess
import time
import uuid
from itertools import pairwise
from pathlib import Path
from urllib.parse import parse_qs, urlsplit
from gameplay_browser.driver import E2E_CHROME  # noqa: E402


def load_sibling(name: str, filename: str):
    path = Path(__file__).with_name(filename)
    spec = importlib.util.spec_from_file_location(name, path)
    if spec is None or spec.loader is None:
        raise ImportError(f"cannot load browser support from {path}")
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


SUPPORT = load_sibling(
    "assistant_natural_pet_tanking", "assistant-natural-pet-tanking-pwright.py"
)
RECOVERY = load_sibling(
    "assistant_pet_recovery", "assistant-pet-recovery-pwright.py"
)
R = SUPPORT.R
# This recovery proof needs one non-lethal source retaliation.  The level-60
# 玄灵兽 fixture used by the pet-tanking proof legitimately kills the
# level-one stone summon with 内观一念 before it can be taken to a safe map.
# 偷火鸡的贼 is a real source enemy with 500 life, one physical attack, and no
# magic skill: enough health to retaliate, but unable to invalidate the
# alive-and-damaged precondition this test is specifically proving.
TARGET_NAME = "偷火鸡的贼"
TARGET_ID = "entity/npc-spawn/debug-combat-showcase/偷火鸡的贼/000"
SUMMON_SKILL = "道家/咒术/001"
CARRIED = R + ".ui_trace.nodes.some(n=>n.visible&&n.id==='cursor.carried-item')"


def assign_summon(browser) -> None:
    SUPPORT.window(browser, "Assistant", "hud.assistant-toggle", False)
    if "Skill" not in browser.ev("JSON.parse(window.xlqy_ui_state()).open"):
        browser.pw("press", "s")
    browser.click("skills.tab.0")
    browser.wait(
        R
        + ".ui_trace.nodes.some(n=>n.visible&&n.id==="
        + json.dumps("skills.icon." + SUMMON_SKILL)
        + ")"
    )
    browser.click("skills.icon." + SUMMON_SKILL)
    browser.wait(
        "JSON.parse(window.xlqy_ui_state()).picked_skill==="
        + json.dumps(SUMMON_SKILL)
    )
    browser.click("hud.quick-skill.1")
    browser.wait(R + ".hud.quick_skill_ids[1]===" + json.dumps(SUMMON_SKILL))
    browser.pw("press", "s")
    browser.wait("!JSON.parse(window.xlqy_ui_state()).open.includes('Skill')")


def unequip_pet(browser, owner: str) -> dict:
    state = browser.ev(R + ".inventory_state")
    pet, = [item for item in state["equip"] if item["index"] == 9]
    if pet["name"] != "雪刃虎" or state["cursor"]:
        raise ValueError("expected the equipped starter Snow Blade Tiger")
    if any(item["index"] == 4 for item in state["bag"]):
        raise ValueError("bag slot 4 must remain empty for reversible pet removal")
    SUPPORT.window(browser, "Inventory", "hud.action.inventory")
    browser.click("inventory.equip.9")
    browser.wait(CARRIED)
    browser.click("inventory.bag.4")
    browser.wait(
        "!"
        + CARRIED
        + "&&"
        + R
        + ".inventory_state.bag.some(i=>i.index===4)&&!"
        + R
        + ".inventory_state.equip.some(i=>i.index===9)"
    )
    SUPPORT.window(browser, "Inventory", "hud.action.inventory", False)
    browser.wait(
        "!" + R + ".entities.some(e=>e.id===" + json.dumps("entity/pet/" + owner) + ")"
    )
    return pet


def restore_pet(browser, owner: str, expected: dict) -> None:
    state = browser.ev(R + ".inventory_state")
    if any(item["index"] == 9 for item in state["equip"]):
        if browser.ev(CARRIED):
            SUPPORT.window(browser, "Inventory", "hud.action.inventory")
            browser.click("inventory.equip.9")
            browser.wait("!" + CARRIED)
            SUPPORT.window(browser, "Inventory", "hud.action.inventory", False)
        return
    pet, = [item for item in state["bag"] if item["index"] == 4]
    if pet["definition_id"] != expected["definition_id"] or state["cursor"]:
        raise ValueError("pet restore source changed")
    SUPPORT.window(browser, "Inventory", "hud.action.inventory")
    browser.click("inventory.bag.4")
    browser.wait(CARRIED)
    browser.click("inventory.equip.9")
    browser.wait(
        "!"
        + CARRIED
        + "&&"
        + R
        + ".inventory_state.equip.some(i=>i.index===9)"
    )
    SUPPORT.window(browser, "Inventory", "hud.action.inventory", False)
    browser.wait(
        R
        + ".entities.some(e=>e.id==="
        + json.dumps("entity/pet/" + owner)
        + "&&e.rendered_as==='sprite')"
    )


def leave_source_sit_by_walking(browser) -> None:
    """Leave the persistent source sit pose through an ordinary run.

    GameMain::SitDown only calls DoSit when the actor is not already sitting;
    repeated Z is intentionally a no-op. KmNpc::DoRun is the original exit
    path, so cleanup uses the normal typed walk command instead of inventing a
    toggle behavior for the hotkey.
    """
    x, y = browser.ev(R + ".player.confirmed")
    browser.ev(f"window.xlqy_cmd('walk {min(x + 128, 65535)} {y}');true")
    browser.wait(R + ".player.action!=='打坐'")
    browser.wait(
        "(()=>{const p="
        + R
        + ".player;return !p.moving&&p.route_destination===null&&p.action==='站立';})()"
    )


def assess_damage(rows: list[dict], summon_id: str, initial_hp: int) -> dict:
    errors: list[str] = []
    if len(rows) < 2:
        return {"passed": False, "errors": ["missing-damage-timeline"]}
    if any(
        not row["visible"]
        or not row["map_ready"]
        or not row["player_sprite"]
        or row["actor_failures"] != 0
        or row["enemy"] is None
        or row["enemy"]["rendered_as"] != "sprite"
        or row["summon"] is None
        or row["summon"]["rendered_as"] != "sprite"
        or row["pets"]
        for row in rows
    ):
        errors.append("map-player-enemy-summon-image-gate")
    events: dict[int, dict] = {}
    for row in rows:
        history = row["history"]
        if history["gap"]:
            errors.append("action-history-gap")
        for event in history["events"]:
            events[event["seq"]] = event
    actions = [events[key] for key in sorted(events)]
    outgoing = [
        event
        for event in actions
        if event["actor_id"] == summon_id
        and event["target_id"] == TARGET_ID
        and event["kind_code"] == 1
        and event["result_code"] in (3, 5)
    ]
    incoming = [
        event
        for event in actions
        if event["actor_id"] == TARGET_ID
        and event["target_id"] == summon_id
        and event["kind_code"] in (1, 2)
        and event["result_code"] in (3, 5)
    ]
    outgoing_seq = min((event["seq"] for event in outgoing), default=None)
    incoming_seq = min((event["seq"] for event in incoming), default=None)
    if outgoing_seq is None:
        errors.append("no-authoritative-summon-hit")
    if incoming_seq is None:
        errors.append("no-authoritative-enemy-summon-retaliation")
    if outgoing_seq is not None and incoming_seq is not None and outgoing_seq >= incoming_seq:
        errors.append("enemy-retaliation-did-not-follow-summon-hit")
    observed = [row["summon"]["hp"] for row in rows if row["summon"]]
    if not observed or min(observed) >= initial_hp or min(observed) <= 0:
        errors.append("summon-was-not-damaged-alive")
    if incoming and not any(event["target_life"] in observed for event in incoming):
        errors.append("enemy-hit-not-correlated-with-summon-health")
    unique = sorted(set(errors))
    return {
        "passed": not unique,
        "errors": unique,
        "summon_outgoing_verified": bool(outgoing) and not unique,
        "summon_tanking_verified": bool(incoming) and not unique,
        "sequence": {"summon_hit": outgoing_seq, "enemy_retaliation": incoming_seq},
        "initial_summon_hp": initial_hp,
        "minimum_summon_hp": min(observed) if observed else None,
        "samples": len(rows),
    }


def assess_recovery(rows: list[dict], initial_hp: int, maximum: int) -> dict:
    errors: list[str] = []
    if len(rows) < 2:
        return {"passed": False, "errors": ["missing-recovery-timeline"]}
    if not 0 < initial_hp < maximum:
        errors.append("summon-was-not-alive-and-damaged-before-sit")
    if any(
        not row["visible"]
        or not row["map_ready"]
        or not row["player_sprite"]
        or row["actor_failures"] != 0
        or row["summon"] is None
        or row["summon"]["rendered_as"] != "sprite"
        or row["assistant_running"]
        or row["pets"]
        for row in rows
    ):
        errors.append("safe-map-player-summon-image-gate")
    if any(row["player_moving"] for row in rows):
        errors.append("player-moved-during-summon-recovery")
    seated = [row for row in rows if row["player_action"] == "打坐"]
    if not seated:
        errors.append("no-visible-source-sit")
    if not any(
        row["player_frame_url"]
        and "/player/taoist-female?" in row["player_frame_url"]
        and (
            "a=打坐" in row["player_frame_url"]
            or "a=%E6%89%93%E5%9D%90" in row["player_frame_url"]
        )
        for row in seated
    ):
        errors.append("sit-did-not-use-source-player-frame")
    observed = [row["summon"]["hp"] for row in rows]
    if any(after < before for before, after in pairwise(observed)):
        errors.append("summon-life-decreased-in-safe-sit")
    amount = maximum // 100 + 5
    changes = [
        (before, after)
        for before, after in pairwise(observed)
        if after != before
    ]
    if not changes:
        errors.append("no-observed-summon-recovery")
    for before, after in changes:
        if after != min(before + amount, maximum):
            errors.append("summon-recovery-amount-does-not-match-source-timer")
    if max(observed) != maximum or observed[-1] != maximum:
        errors.append("summon-did-not-reach-full-life")
    unique = sorted(set(errors))
    return {
        "passed": not unique,
        "errors": unique,
        "ordinary_source_sit_verified": bool(seated) and not unique,
        "summon_recovery_verified": bool(changes) and not unique,
        "initial_summon_hp": initial_hp,
        "summon_life_max": maximum,
        "source_recovery_amount": amount,
        "observed_changes": changes,
        "final_summon_hp": observed[-1],
        "samples": len(rows),
    }


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--url", required=True)
    parser.add_argument("--backend-url", required=True)
    parser.add_argument("--work-dir", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    options = parser.parse_args()
    options.work_dir = options.work_dir.resolve()
    options.out = options.out.resolve()
    if options.out.exists():
        raise ValueError("preserve prior evidence")
    if options.work_dir.exists():
        raise ValueError("preserve task-specific browser state")
    options.out.mkdir(parents=True)
    options.work_dir.mkdir(parents=True)
    subprocess.run([E2E_CHROME, "start"], check=True, capture_output=True, text=True)
    subprocess.run([E2E_CHROME, "status"], check=True, capture_output=True, text=True)
    browser = SUPPORT.GameBrowser(options.work_dir)
    report = {
        "status": "running",
        "scope": "natural-summon-tanking-then-ordinary-source-sit-recovery",
        "source_contract": {
            "assistant_has_summon_life_row": False,
            "sitting_recovers_summon": True,
        },
    }
    assistant_started = False
    fixture_arranged = False
    cast_observing = False
    combat_observing = False
    recovery_observing = False
    pet = None
    owner = None
    try:
        url = urlsplit(options.url)
        backend = urlsplit(options.backend_url)
        query = parse_qs(url.query)
        expected_origin = f"{backend.scheme}://{backend.netloc}"
        if (
            backend.scheme != "http"
            or backend.path not in ("", "/")
            or query.get("server-port") != [str(backend.port)]
            or query.get("asset-base") != [expected_origin]
            or query.get("debug-simulation") != ["1"]
        ):
            raise ValueError("client URL is not bound to the isolated debug backend")
        browser.pw("open", options.url)
        account = "su" + uuid.uuid4().hex[:8]
        report["account"] = account
        SUPPORT.create_character(browser, account)
        owner = browser.ev(R + ".player.name")
        pet = unequip_pet(browser, owner)
        assign_summon(browser)
        browser.ev(
            """(()=>{const first=JSON.parse(xlqy_transport_history(0));
 const t=window.__summonCast={rows:[],cursor:first.latest,start:performance.now(),stop:false};
 const sample=()=>{const r=JSON.parse(xlqy_render()),history=JSON.parse(xlqy_transport_history(t.cursor));
  t.cursor=history.latest;const summon=r.entities.find(e=>e.id===SUMMON);
  t.rows.push({ms:performance.now()-t.start,visible:document.visibilityState==='visible',
   player_action:r.player.action,player_moving:r.player.moving,
   cast_preparation:r.cast_preparation,
   skill_presentation_events:r.skill_presentation_events,
   last_action:r.last_action,last_action_seq:r.last_action_seq,
   summon:summon?{hp:summon.hp,hp_max:summon.hp_max,state:summon.state,
    rendered_as:summon.rendered_as,frame_url:summon.frame_url}:null,history});
  if(!t.stop)setTimeout(sample,100);
 };sample();return true;})()""".replace("SUMMON", json.dumps("entity/summon/" + owner))
        )
        cast_observing = True
        browser.pw("press", "F2")
        summon_id = "entity/summon/" + owner
        browser.wait(
            R
            + ".entities.some(e=>e.id==="
            + json.dumps(summon_id)
            + "&&e.hp>0&&e.hp===e.hp_max&&e.rendered_as==='sprite'&&e.frame_url)"
        )
        cast_rows = browser.ev(
            "(()=>{window.__summonCast.stop=true;return window.__summonCast.rows;})()"
        )
        cast_observing = False
        (options.out / "cast-observation.json").write_text(
            json.dumps(cast_rows, ensure_ascii=False, indent=2) + "\n"
        )
        initial_summon_hp = browser.ev(
            R + ".entities.find(e=>e.id===" + json.dumps(summon_id) + ").hp"
        )
        report["summon_cast"] = {"id": summon_id, "life": initial_summon_hp}
        report["combat_config"] = SUPPORT.configure_pet_only(browser)
        SUPPORT.window(browser, "Assistant", "hud.assistant-toggle", False)
        if browser.ev(
            R
            + ".semantic_ids.some(id=>id.includes('summon-life')||id.includes('summon_life'))"
        ):
            raise ValueError("client invented a summon-life Assistant control")
        SUPPORT.use_trial_scroll(browser)
        report["fixture_response"] = SUPPORT.post(
            options.backend_url.rstrip("/") + "/debug/simulation/combat/showcase",
            {
                "map": "试炼幻境",
                "name": TARGET_NAME,
                "x": 6822,
                "y": 7145,
                "count": 1,
                "reset": "true",
            },
        )
        fixture_arranged = True
        browser.wait(
            "(()=>{const r="
            + R
            + ",e=r.entities.find(e=>e.id==="
            + json.dumps(TARGET_ID, ensure_ascii=False)
            + "),s=r.entities.find(e=>e.id==="
            + json.dumps(summon_id)
            + ");return r.map.ready&&r.map.background.ready&&r.player.sprite_drawn"
            "&&r.actor_sprites.failed===0&&e?.rendered_as==='sprite'"
            "&&s?.rendered_as==='sprite'&&!r.entities.some(e=>e.kind==='pet');})()"
        )
        browser.ev(
            """(()=>{const h=JSON.parse(xlqy_action_history(0));
 const t=window.__summonDamage={rows:[],cursor:h.latest,start:performance.now(),stop:false};
 const sample=()=>{const r=JSON.parse(xlqy_render()),history=JSON.parse(xlqy_action_history(t.cursor));
  t.cursor=history.latest;const enemy=r.entities.find(e=>e.id===TARGET),summon=r.entities.find(e=>e.id===SUMMON);
  t.rows.push({ms:performance.now()-t.start,visible:document.visibilityState==='visible',
   map_ready:r.map.ready&&r.map.background.ready,player_sprite:r.player.sprite_drawn,
   actor_failures:r.actor_sprites.failed,running:r.assistant_status_ui.running,
   enemy:enemy?{hp:enemy.hp,hp_max:enemy.hp_max,rendered_as:enemy.rendered_as}:null,
   summon:summon?{hp:summon.hp,hp_max:summon.hp_max,rendered_as:summon.rendered_as}:null,
   pets:r.entities.filter(e=>e.kind==='pet').map(e=>e.id),history});
  if(!t.stop&&performance.now()-t.start<45000)requestAnimationFrame(sample);
 };sample();return true;})()""".replace(
                "TARGET", json.dumps(TARGET_ID, ensure_ascii=False)
            ).replace("SUMMON", json.dumps(summon_id))
        )
        combat_observing = True
        SUPPORT.window(browser, "Assistant", "hud.assistant-toggle")
        browser.click("assistant.start")
        assistant_started = True
        browser.wait(R + ".assistant_status_ui.running")
        SUPPORT.window(browser, "Assistant", "hud.assistant-toggle", False)
        browser.wait(
            "(()=>{const a=window.__summonDamage.rows.flatMap(r=>r.history.events);"
            "const hit=a.find(e=>e.actor_id==="
            + json.dumps(summon_id)
            + "&&e.target_id==="
            + json.dumps(TARGET_ID, ensure_ascii=False)
            + "&&e.kind_code===1&&(e.result_code===3||e.result_code===5));"
            "return !!hit&&a.some(e=>e.seq>hit.seq&&e.actor_id==="
            + json.dumps(TARGET_ID, ensure_ascii=False)
            + "&&e.target_id==="
            + json.dumps(summon_id)
            + "&&(e.kind_code===1||e.kind_code===2)"
            "&&(e.result_code===3||e.result_code===5)&&e.target_life>0);})()"
        )
        time.sleep(0.5)
        combat_rows = browser.ev(
            "(()=>{window.__summonDamage.stop=true;return window.__summonDamage.rows;})()"
        )
        combat_observing = False
        report["damage_assessment"] = assess_damage(
            combat_rows, summon_id, initial_summon_hp
        )
        if not report["damage_assessment"]["passed"]:
            raise ValueError(report["damage_assessment"]["errors"])
        (options.out / "damage-observation.json").write_text(
            json.dumps(combat_rows, ensure_ascii=False, indent=2) + "\n"
        )
        SUPPORT.window(browser, "Assistant", "hud.assistant-toggle")
        browser.click("assistant.stop")
        browser.wait("!" + R + ".assistant_status_ui.running")
        SUPPORT.window(browser, "Assistant", "hud.assistant-toggle", False)
        assistant_started = False
        report["fixture_restore"] = SUPPORT.post(
            options.backend_url.rstrip("/") + "/debug/simulation/map/restore",
            {"map": "试炼幻境"},
        )
        fixture_arranged = False
        browser.wait(
            "!" + R + ".entities.some(e=>e.id===" + json.dumps(TARGET_ID) + ")"
        )
        RECOVERY.return_to_hangzhou(browser)
        before = browser.ev(
            "(()=>{const r="
            + R
            + ",s=r.entities.find(e=>e.id==="
            + json.dumps(summon_id)
            + ");return {summon:s,assistant_running:r.assistant_status_ui.running};})()"
        )
        if (
            before["assistant_running"]
            or before["summon"] is None
            or not 0 < before["summon"]["hp"] < before["summon"]["hp_max"]
        ):
            raise ValueError("safe-map pre-sit summon is not alive and damaged")
        report["before_sit"] = before
        browser.ev(
            """(()=>{const t=window.__summonRecovery={rows:[],start:performance.now(),stop:false};
 const sample=()=>{const r=JSON.parse(xlqy_render()),summon=r.entities.find(e=>e.id===SUMMON);
  t.rows.push({ms:performance.now()-t.start,visible:document.visibilityState==='visible',
   map_ready:r.map.ready&&r.map.background.ready,player_sprite:r.player.sprite_drawn,
   actor_failures:r.actor_sprites.failed,assistant_running:r.assistant_status_ui.running,
   player_action:r.player.action,player_frame_url:r.player.frame_url,
   player_moving:r.player.moving,pets:r.entities.filter(e=>e.kind==='pet').map(e=>e.id),
   summon:summon?{hp:summon.hp,hp_max:summon.hp_max,state:summon.state,
    rendered_as:summon.rendered_as,frame_url:summon.frame_url}:null});
  if(!t.stop&&performance.now()-t.start<30000)requestAnimationFrame(sample);
 };sample();return true;})()""".replace("SUMMON", json.dumps(summon_id))
        )
        recovery_observing = True
        browser.pw("press", "z")
        browser.wait(R + ".player.action==='打坐'")
        browser.wait(
            "(()=>window.__summonRecovery.rows.some(r=>r.player_action==='打坐'"
            "&&r.summon?.hp===r.summon?.hp_max))()"
        )
        time.sleep(0.25)
        recovery_rows = browser.ev(
            "(()=>{window.__summonRecovery.stop=true;return window.__summonRecovery.rows;})()"
        )
        recovery_observing = False
        report["recovery_assessment"] = assess_recovery(
            recovery_rows, before["summon"]["hp"], before["summon"]["hp_max"]
        )
        if not report["recovery_assessment"]["passed"]:
            raise ValueError(report["recovery_assessment"]["errors"])
        (options.out / "recovery-observation.json").write_text(
            json.dumps(recovery_rows, ensure_ascii=False, indent=2) + "\n"
        )
        browser.pw("screenshot", "--filename", str(options.out / "summon-recovered.png"))
        leave_source_sit_by_walking(browser)
        report["left_sit_through_source_run"] = True
        report["status"] = "passed"
    except Exception as error:
        report.update(status="failed", error=repr(error))
        try:
            report["failure"] = browser.ev(R)
            browser.pw("screenshot", "--filename", str(options.out / "failure.png"))
        except Exception as diagnostic_error:  # noqa: BLE001 - preserve primary failure
            report["diagnostic_error"] = repr(diagnostic_error)
        raise
    finally:
        try:
            if cast_observing:
                rows = browser.ev(
                    "(()=>{window.__summonCast.stop=true;return window.__summonCast.rows;})()"
                )
                (options.out / "cast-observation-incomplete.json").write_text(
                    json.dumps(rows, ensure_ascii=False, indent=2) + "\n"
                )
            if combat_observing:
                rows = browser.ev(
                    "(()=>{window.__summonDamage.stop=true;return window.__summonDamage.rows;})()"
                )
                (options.out / "damage-observation-incomplete.json").write_text(
                    json.dumps(rows, ensure_ascii=False, indent=2) + "\n"
                )
            if recovery_observing:
                rows = browser.ev(
                    "(()=>{window.__summonRecovery.stop=true;return window.__summonRecovery.rows;})()"
                )
                (options.out / "recovery-observation-incomplete.json").write_text(
                    json.dumps(rows, ensure_ascii=False, indent=2) + "\n"
                )
            if assistant_started and browser.ev(R + ".assistant_status_ui.running"):
                SUPPORT.window(browser, "Assistant", "hud.assistant-toggle")
                browser.click("assistant.stop")
                browser.wait("!" + R + ".assistant_status_ui.running")
                SUPPORT.window(browser, "Assistant", "hud.assistant-toggle", False)
            if browser.ev(R + ".player.action==='打坐'"):
                leave_source_sit_by_walking(browser)
            if owner is not None and pet is not None:
                restore_pet(browser, owner, pet)
            report["assistant_stopped"] = not browser.ev(
                R + ".assistant_status_ui.running"
            )
            report["pet_restored"] = any(
                item["index"] == 9
                for item in browser.ev(R + ".inventory_state.equip")
            )
        except Exception as cleanup_error:  # noqa: BLE001 - cleanup must not hide run
            report.update(status="failed", cleanup_error=repr(cleanup_error))
        if fixture_arranged:
            try:
                report["fixture_restore"] = SUPPORT.post(
                    options.backend_url.rstrip("/")
                    + "/debug/simulation/map/restore",
                    {"map": "试炼幻境"},
                )
            except Exception as cleanup_error:  # noqa: BLE001 - exact cleanup evidence
                report.update(
                    status="failed", fixture_cleanup_error=repr(cleanup_error)
                )
        try:
            browser.pw("close")
        except subprocess.CalledProcessError:
            pass
        (options.out / "report.json").write_text(
            json.dumps(report, ensure_ascii=False, indent=2) + "\n"
        )
        print(json.dumps({"status": report["status"]}, ensure_ascii=False))


if __name__ == "__main__":
    main()
