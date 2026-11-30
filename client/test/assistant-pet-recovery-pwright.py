"""Fresh-account proof that the assistant visibly meditates to heal its pet."""

from __future__ import annotations

import os
import argparse
import importlib.util
import json
import time
import uuid
from pathlib import Path
from urllib.parse import parse_qs, urlsplit


def load_tanking_support():
    path = Path(__file__).with_name("assistant-natural-pet-tanking-pwright.py")
    spec = importlib.util.spec_from_file_location("assistant_natural_pet_tanking", path)
    if spec is None or spec.loader is None:
        raise ImportError(f"cannot load natural pet-tanking support from {path}")
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


SUPPORT = load_tanking_support()
R = SUPPORT.R
C = SUPPORT.C
TARGET_ID = SUPPORT.TARGET_ID
TARGET_NAME = SUPPORT.TARGET_NAME


def configure_pet_recovery(browser) -> dict:
    SUPPORT.window(browser, "Assistant", "hud.assistant-toggle")
    browser.click("assistant.tab.基本设置")
    for code, kind in (
        (4, "combat"),
        (0, "pickup"),
        (1, "skin"),
        (2, "gather"),
        (3, "mine"),
    ):
        if browser.ev(C + f".draft_activities.some(a=>a.kind==='{kind}'&&a.enabled)"):
            browser.click(f"assistant.activity.{code}.toggle")
    if not browser.ev(C + ".draft_meditation.enabled"):
        browser.click("assistant.meditation.master")
    browser.click("assistant.tab.保护助手")
    for key in ("life", "thew", "mana"):
        if browser.ev(C + f".draft_meditation.{key}.enabled"):
            browser.click(f"assistant.meditation.{key}.enabled")
    if not browser.ev(C + ".draft_meditation.pet_life.enabled"):
        browser.click("assistant.meditation.pet-life.enabled")
    browser.click("assistant.meditation.pet-life.threshold")
    browser.pw("press", "Meta+a")
    browser.pw("type", "100")
    browser.pw("press", "Enter")
    browser.wait(C + ".draft_meditation.pet_life.threshold_percent===100")
    if browser.ev(C + ".dirty"):
        browser.click("assistant.save")
    browser.wait("!" + C + ".dirty&&!" + C + ".saving")
    config = browser.ev(C)
    if any(row["enabled"] for row in config["saved_activities"]):
        raise ValueError("recovery proof requires all activities disabled")
    meditation = config["saved_meditation"]
    if (
        not meditation["enabled"]
        or not meditation["pet_life"]["enabled"]
        or meditation["pet_life"]["threshold_percent"] != 100
        or any(meditation[key]["enabled"] for key in ("life", "thew", "mana"))
    ):
        raise ValueError("pet-only meditation config was not saved exactly")
    return config


def pet_snapshot(browser, pet_id: str) -> dict:
    return browser.ev(
        "(()=>{const r="
        + R
        + ",p=r.entities.find(e=>e.id==="
        + json.dumps(pet_id)
        + "),i=r.inventory_state.equip.find(i=>i.index===9);"
        "return {player:r.player,pet:p,item:i,phase:r.assistant_status_ui.phase,"
        "running:r.assistant_status_ui.running};})()"
    )


def return_to_hangzhou(browser) -> None:
    SUPPORT.window(browser, "Inventory", "hud.action.inventory")
    item = browser.ev(R + ".inventory_state.bag.find(i=>i.name==='土地卷轴')")
    if item is None or item["quantity"] != 1:
        raise ValueError("fresh starter land scroll is missing")
    icon = f"inventory.bag.{item['index']}.icon"
    browser.wait(
        "(()=>{const n="
        + R
        + ".ui_trace.nodes.find(n=>n.id==="
        + json.dumps(icon)
        + ");return n?.components?.image_asset_state==='Loaded';})()"
    )
    browser.click(f"inventory.bag.{item['index']}", secondary=True)
    browser.wait(R + ".semantic_ids.includes('inventory.item-menu.action.0')")
    browser.click("inventory.item-menu.action.0")
    browser.wait(
        "(()=>{const d="
        + R
        + ".dialogue;return d?.kind===2&&d.options[0]==='我要去华东';})()"
    )
    browser.click("dialogue.choice.0")
    browser.wait(
        "(()=>{const d="
        + R
        + ".dialogue;return d?.kind===6&&d.options[0]==='杭州城';})()"
    )
    browser.click("dialogue.table.row.0")
    browser.click("dialogue.table.confirm")
    browser.wait(
        "(()=>{const r="
        + R
        + ";return r.map.name==='杭州城'&&r.dialogue===null&&r.map.ready"
        "&&r.map.background.ready&&r.player.sprite_drawn&&r.actor_sprites.failed===0"
        "&&!r.player.moving&&r.player.route_destination===null;})()"
    )
    SUPPORT.window(browser, "Inventory", "hud.action.inventory", False)


def assess_recovery(rows: list[dict], initial_pet_hp: int, pet_max: int) -> dict:
    errors: list[str] = []
    if len(rows) < 2:
        return {"passed": False, "errors": ["missing-timeline"]}
    if initial_pet_hp <= 0 or initial_pet_hp >= pet_max:
        errors.append("pet-was-not-alive-and-damaged-before-act")
    if any(
        not row["visible"]
        or not row["map_ready"]
        or not row["player_sprite"]
        or row["actor_failures"] != 0
        or row["pet"] is None
        or row["pet"]["rendered_as"] != "sprite"
        for row in rows
    ):
        errors.append("map-player-pet-image-gate")
    if any(row["player_moving"] for row in rows):
        errors.append("player-moved-during-recovery")
    sitting = [
        row
        for row in rows
        if row["phase"] == "meditating" and row["player_action"] == "打坐"
    ]
    if not sitting:
        errors.append("no-visible-meditation-pose")
    sit_frames = [row["player_frame_url"] for row in sitting]
    if not any(
        frame
        and "/player/taoist-female?" in frame
        and ("a=打坐" in frame or "a=%E6%89%93%E5%9D%90" in frame)
        for frame in sit_frames
    ):
        errors.append("meditation-did-not-use-source-player-frame")
    if any(row["pet"]["hp"] != row["inventory_pet_life"] for row in rows):
        errors.append("rendered-pet-and-equipped-item-life-diverged")
    observed_hp = [row["pet"]["hp"] for row in rows]
    expected = min(initial_pet_hp + pet_max // 100 + 5, pet_max)
    if max(observed_hp) != expected:
        errors.append("pet-recovery-amount-does-not-match-source-timer")
    if rows[-1]["pet"]["hp"] != pet_max:
        errors.append("pet-did-not-reach-full-life")
    if not any(
        row["phase"] != "meditating" for row in rows if row["pet"]["hp"] == pet_max
    ):
        errors.append("assistant-did-not-leave-meditation-state")
    errors = sorted(set(errors))
    return {
        "passed": not errors,
        "errors": errors,
        "visible_meditation_verified": bool(sitting) and not errors,
        "source_sit_frame_verified": bool(sit_frames) and not errors,
        "pet_recovery_verified": not errors,
        "initial_pet_hp": initial_pet_hp,
        "expected_pet_hp_after_tick": expected,
        "maximum_pet_hp": max(observed_hp),
        "final_pet_hp": rows[-1]["pet"]["hp"],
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
    assert not options.work_dir.exists(), "preserve task-specific browser state"
    assert not options.out.exists(), "preserve prior evidence"
    options.work_dir.mkdir(parents=True)
    options.out.mkdir(parents=True)
    browser = SUPPORT.GameBrowser(options.work_dir)
    report = {
        "status": "running",
        "scope": "fresh-account-natural-pet-damage-then-visible-meditation-recovery",
        "act": "start the saved pet-only meditation assistant through the real UI",
    }
    assistant_started = False
    fixture_arranged = False
    observing = False
    try:
        url = urlsplit(options.url)
        backend = urlsplit(options.backend_url)
        query = parse_qs(url.query)
        expected_origin = f"{backend.scheme}://{backend.netloc}"
        if (
            backend.scheme != "http"
            or backend.path not in ("", "/")
            or query.get("server-port") != [str(backend.port)]
            or query.get("asset-base") != [os.environ.get("XLQY_STATIC_ASSET_BASE", expected_origin).rstrip("/")]
            or query.get("debug-simulation") != ["1"]
        ):
            raise ValueError("client URL is not bound to the isolated debug backend")
        browser.pw("open", options.url)
        account = "sr" + uuid.uuid4().hex[:8]
        report["account"] = account
        SUPPORT.create_character(browser, account)
        starter = browser.ev(R)
        pet_item = next(
            (
                item
                for item in starter["inventory_state"]["equip"]
                if item["index"] == 9
            ),
            None,
        )
        if (
            pet_item is None
            or pet_item["name"] != "雪刃虎"
            or pet_item["pet_life"] <= 0
        ):
            raise ValueError("fresh starter pet gate failed")
        report["starter_pet"] = pet_item
        SUPPORT.configure_pet_only(browser)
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
        owner = browser.ev(R + ".player.name")
        pet_id = "entity/pet/" + owner
        browser.wait(
            "(()=>{const r="
            + R
            + ",e=r.entities.find(e=>e.id==="
            + json.dumps(TARGET_ID, ensure_ascii=False)
            + "),p=r.entities.find(e=>e.id==="
            + json.dumps(pet_id)
            + ");return e?.rendered_as==='sprite'&&p?.rendered_as==='sprite'"
            "&&r.actor_sprites.failed===0;})()"
        )
        SUPPORT.window(browser, "Assistant", "hud.assistant-toggle")
        browser.click("assistant.start")
        assistant_started = True
        browser.wait(R + ".assistant_status_ui.running")
        SUPPORT.window(browser, "Assistant", "hud.assistant-toggle", False)
        browser.wait(
            "(()=>{const r="
            + R
            + ",p=r.entities.find(e=>e.id==="
            + json.dumps(pet_id)
            + ");return p&&p.hp>0&&p.hp<p.hp_max;})()"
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
            "!"
            + R
            + ".entities.some(e=>e.id==="
            + json.dumps(TARGET_ID, ensure_ascii=False)
            + ")"
        )
        return_to_hangzhou(browser)
        report["config"] = configure_pet_recovery(browser)
        SUPPORT.window(browser, "Assistant", "hud.assistant-toggle", False)
        before = pet_snapshot(browser, pet_id)
        initial_pet_hp = before["pet"]["hp"]
        pet_max = before["pet"]["hp_max"]
        if before["item"]["pet_life"] != initial_pet_hp:
            raise ValueError("pre-act pet item/render life mismatch")
        report["before_act"] = before
        browser.ev(
            """(()=>{const t=window.__petRecovery={rows:[],start:performance.now(),stop:false};
 const sample=()=>{const r=JSON.parse(xlqy_render()),pet=r.entities.find(e=>e.id===PET),
  item=r.inventory_state.equip.find(i=>i.index===9);
  t.rows.push({ms:performance.now()-t.start,visible:document.visibilityState==='visible',
   map_ready:r.map.ready&&r.map.background.ready,player_sprite:r.player.sprite_drawn,
   actor_failures:r.actor_sprites.failed,running:r.assistant_status_ui.running,
   phase:r.assistant_status_ui.phase,player_action:r.player.action,
   player_frame_url:r.player.frame_url,player_moving:r.player.moving,
   inventory_pet_life:item?.pet_life??null,
   pet:pet?{hp:pet.hp,hp_max:pet.hp_max,rendered_as:pet.rendered_as}:null});
  if(!t.stop&&performance.now()-t.start<30000)requestAnimationFrame(sample);
 };sample();return true;})()""".replace("PET", json.dumps(pet_id))
        )
        observing = True
        SUPPORT.window(browser, "Assistant", "hud.assistant-toggle")
        browser.click("assistant.start")
        assistant_started = True
        browser.wait(R + ".assistant_status_ui.running")
        SUPPORT.window(browser, "Assistant", "hud.assistant-toggle", False)
        browser.wait(
            "(()=>window.__petRecovery.rows.some(r=>r.phase==='meditating'"
            "&&r.player_action==='打坐'&&r.pet?.hp===r.pet?.hp_max))()"
        )
        browser.wait(
            "(()=>{const a=window.__petRecovery.rows;return a.some(r=>r.pet?.hp===r.pet?.hp_max"
            "&&r.phase!=='meditating');})()"
        )
        time.sleep(0.25)
        rows = browser.ev(
            "(()=>{window.__petRecovery.stop=true;return window.__petRecovery.rows;})()"
        )
        observing = False
        (options.out / "observation.json").write_text(
            json.dumps(rows, ensure_ascii=False, indent=2) + "\n"
        )
        report["assessment"] = assess_recovery(rows, initial_pet_hp, pet_max)
        if not report["assessment"]["passed"]:
            raise ValueError(report["assessment"]["errors"])
        report["status"] = "passed"
        browser.pw("screenshot", "--filename", str(options.out / "passed.png"))
    except Exception as error:
        report.update(status="failed", error=repr(error))
        try:
            report["failure"] = browser.ev(R)
            browser.pw("screenshot", "--filename", str(options.out / "failure.png"))
        except Exception as diagnostic_error:  # noqa: BLE001 - best-effort evidence
            report["diagnostic_error"] = repr(diagnostic_error)
        raise
    finally:
        try:
            if observing:
                rows = browser.ev(
                    "(()=>{window.__petRecovery.stop=true;return window.__petRecovery.rows;})()"
                )
                (options.out / "observation-incomplete.json").write_text(
                    json.dumps(rows, ensure_ascii=False, indent=2) + "\n"
                )
            if assistant_started and browser.ev(R + ".assistant_status_ui.running"):
                SUPPORT.window(browser, "Assistant", "hud.assistant-toggle")
                browser.click("assistant.stop")
                browser.wait("!" + R + ".assistant_status_ui.running")
                SUPPORT.window(browser, "Assistant", "hud.assistant-toggle", False)
            report["assistant_stopped"] = not browser.ev(
                R + ".assistant_status_ui.running"
            )
        except Exception as cleanup_error:  # noqa: BLE001 - cleanup must not hide run
            report.update(status="failed", cleanup_error=repr(cleanup_error))
        if fixture_arranged:
            try:
                report["fixture_restore"] = SUPPORT.post(
                    options.backend_url.rstrip("/") + "/debug/simulation/map/restore",
                    {"map": "试炼幻境"},
                )
            except Exception as cleanup_error:  # noqa: BLE001 - report exact cleanup
                report.update(
                    status="failed", fixture_cleanup_error=repr(cleanup_error)
                )
        (options.out / "report.json").write_text(
            json.dumps(report, ensure_ascii=False, indent=2) + "\n"
        )
        try:
            browser.pw("close")
        except Exception as close_error:  # noqa: BLE001 - preserve run result
            if report["status"] != "failed":
                report.update(status="failed", close_error=repr(close_error))
                (options.out / "report.json").write_text(
                    json.dumps(report, ensure_ascii=False, indent=2) + "\n"
                )
        print(json.dumps({"status": report["status"]}, ensure_ascii=False))


if __name__ == "__main__":
    main()
