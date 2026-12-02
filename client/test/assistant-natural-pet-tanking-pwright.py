"""Fresh-account proof that an unseeded source enemy naturally attacks the pet."""

from __future__ import annotations

import os
import argparse
import json
import subprocess
import time
import uuid
from pathlib import Path
from urllib.parse import parse_qs, urlencode, urlsplit
from urllib.request import Request, urlopen

from gameplay_browser import GameBrowser
from gameplay_browser.driver import E2E_CHROME  # noqa: E402

R = "JSON.parse(window.xlqy_render())"
C = R + ".assistant_config_ui"
TARGET_NAME = "玄灵兽"
TARGET_ID = "entity/npc-spawn/debug-combat-showcase/玄灵兽/000"


def window(browser: GameBrowser, name: str, control: str, opened: bool = True) -> None:
    current = name in browser.ev("JSON.parse(window.xlqy_ui_state()).open")
    if current != opened:
        browser.click(control)
    browser.wait(
        "JSON.parse(window.xlqy_ui_state()).open.includes("
        + json.dumps(name)
        + ")==="
        + str(opened).lower()
    )


def create_character(browser: GameBrowser, account: str) -> None:
    browser.ev("location.reload();true")
    browser.pw("press", "Shift")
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
    for character in "Pet" + account[2:]:
        browser.pw("press", character)
    browser.click("session.character-create.confirm")
    browser.wait("JSON.parse(window.xlqy_session_state()).screen==='Game'")
    browser.ready()


def use_trial_scroll(browser: GameBrowser) -> None:
    window(browser, "Inventory", "hud.action.inventory")
    item = browser.ev(R + ".inventory_state.bag.find(i=>i.name==='试炼卷轴')")
    if item is None or item["quantity"] != 1:
        raise ValueError("fresh starter trial scroll is missing")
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
        "(()=>{const r="
        + R
        + ";return r.map_name==='试炼幻境'&&r.map.ready&&r.map.background.ready"
        "&&r.player.sprite_drawn&&r.actor_sprites.failed===0;})()"
    )
    browser.ready()


def configure_pet_only(browser: GameBrowser) -> dict:
    window(browser, "Assistant", "hud.assistant-toggle")
    browser.click("assistant.tab.基本设置")
    for code, kind in ((0, "pickup"), (1, "skin"), (2, "gather"), (3, "mine")):
        if browser.ev(C + f".draft_activities.some(a=>a.kind==='{kind}'&&a.enabled)"):
            browser.click(f"assistant.activity.{code}.toggle")
    for field, control in (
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
        if browser.ev(C + "." + field):
            browser.click(control)
    browser.click("assistant.tab.保护助手")
    if browser.ev(C + ".draft_efficiency.enabled"):
        browser.click("assistant.efficiency.enabled")
    browser.click("assistant.tab.技能助手")
    for index in range(1, 6):
        if not browser.ev(C + f".draft_attack_skills[{index}].disabled"):
            browser.click(f"assistant.skill.attack.{index}.toggle")
    for index in range(4):
        if not browser.ev(C + f".draft_support_skills[{index}].disabled"):
            browser.click(f"assistant.skill.buff.{index}.toggle")
    if browser.ev(C + ".draft_attack_skills[0].disabled"):
        browser.click("assistant.skill.attack.0.toggle")
    if browser.ev(C + ".dirty"):
        browser.click("assistant.save")
    browser.wait("!" + C + ".dirty&&!" + C + ".saving")
    config = browser.ev(C)
    activities = config["saved_activities"]
    if not any(row["kind"] == "combat" and row["enabled"] for row in activities):
        raise ValueError("combat activity is not enabled")
    if any(row["kind"] != "combat" and row["enabled"] for row in activities):
        raise ValueError("non-combat activity remained enabled")
    if config["saved_attack_skills"][0]["quick_slot"] != 0:
        raise ValueError("pet-only source control lost the empty F1 slot")
    if browser.ev(R + ".hud.quick_skill_ids[0]") != "":
        raise ValueError("pet-only proof cannot bind a player attack to F1")
    return config


def post(endpoint: str, params: dict[str, object]) -> dict[str, object]:
    with urlopen(
        Request(endpoint + "?" + urlencode(params), method="POST"), timeout=30
    ) as response:
        body = response.read()
        if response.status not in (200, 204):
            raise ValueError(f"debug fixture failed: HTTP {response.status}")
        return {
            "status": response.status,
            "content_type": response.headers.get("Content-Type"),
            "bytes": len(body),
        }


def assess(rows: list[dict], player_id: str, pet_id: str, initial_pet_hp: int) -> dict:
    errors: list[str] = []
    if len(rows) < 2:
        return {"passed": False, "errors": ["missing-timeline"]}
    first = rows[0]
    if first["running"] or first["assistant_target"]:
        errors.append("requires-stopped-empty-assistant-target")
    if any(
        not row["visible"]
        or not row["map_ready"]
        or not row["player_sprite"]
        or row["actor_failures"] != 0
        or row["enemy"] is None
        or row["enemy"]["rendered_as"] != "sprite"
        or row["pet"] is None
        or row["pet"]["rendered_as"] != "sprite"
        for row in rows
    ):
        errors.append("map-player-enemy-pet-image-gate")
    histories = [row["history"] for row in rows]
    if any(history["gap"] for history in histories):
        errors.append("action-history-gap")
    events = {}
    for history in histories:
        for event in history["events"]:
            events[event["seq"]] = event
    actions = [events[seq] for seq in sorted(events)]
    if any(
        event["actor_id"] == player_id and event["kind_code"] in (1, 2)
        for event in actions
    ):
        errors.append("player-action-contaminated-pet-only-proof")
    pet_hits = [
        event
        for event in actions
        if event["actor_id"] == pet_id
        and event["target_id"] == TARGET_ID
        and event["kind_code"] == 1
        and event["result_code"] in (3, 5)
    ]
    retaliations = [
        event
        for event in actions
        if event["actor_id"] == TARGET_ID
        and event["target_id"] == pet_id
        and event["kind_code"] in (1, 2)
        and event["result_code"] in (3, 5)
    ]
    pet_hit_seq = min((event["seq"] for event in pet_hits), default=None)
    retaliation_seq = min((event["seq"] for event in retaliations), default=None)
    if pet_hit_seq is None:
        errors.append("no-authoritative-pet-hit")
    if retaliation_seq is None:
        errors.append("no-authoritative-enemy-pet-retaliation")
    if (
        pet_hit_seq is not None
        and retaliation_seq is not None
        and pet_hit_seq >= retaliation_seq
    ):
        errors.append("enemy-retaliation-did-not-follow-pet-hit")
    observed_pet_hp = [row["pet"]["hp"] for row in rows if row["pet"]]
    if not observed_pet_hp or min(observed_pet_hp) >= initial_pet_hp:
        errors.append("pet-health-never-decreased")
    if retaliations and not any(
        event["target_life"] in observed_pet_hp for event in retaliations
    ):
        errors.append("enemy-hit-not-correlated-with-pet-health")
    if any(row["phase"] == "suspended" for row in rows):
        errors.append("assistant-suspended")
    errors = sorted(set(errors))
    return {
        "passed": not errors,
        "errors": errors,
        "pet_outgoing_verified": bool(pet_hits) and not errors,
        "pet_tanking_verified": bool(retaliations) and not errors,
        "natural_aggro_acquisition_verified": not errors,
        "sequence": {
            "pet_hit": pet_hit_seq,
            "enemy_pet_retaliation": retaliation_seq,
        },
        "initial_pet_hp": initial_pet_hp,
        "minimum_pet_hp": min(observed_pet_hp) if observed_pet_hp else None,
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
    assert not options.out.exists(), "preserve prior evidence"
    assert not options.work_dir.exists(), "preserve task-specific browser state"
    options.out.mkdir(parents=True)
    options.work_dir.mkdir(parents=True)
    subprocess.run([E2E_CHROME, "start"], check=True, capture_output=True, text=True)
    subprocess.run([E2E_CHROME, "status"], check=True, capture_output=True, text=True)
    browser = GameBrowser(options.work_dir)
    report = {
        "status": "running",
        "scope": "fresh-account-unseeded-natural-pet-tanking",
        "fixture": "combat/showcase creates one source enemy and never seeds a target",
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
        account = "st" + uuid.uuid4().hex[:8]
        report["account"] = account
        create_character(browser, account)
        starter = browser.ev(R)
        pet = next(
            (
                item
                for item in starter["inventory_state"]["equip"]
                if item["index"] == 9
            ),
            None,
        )
        if (
            pet is None
            or pet["name"] != "雪刃虎"
            or pet["pet_life"] <= 0
            or starter["assistant_config_ui"]["server_revision"] != 0
        ):
            raise ValueError("fresh starter pet/config gate failed")
        report["starter_pet"] = pet
        report["config"] = configure_pet_only(browser)
        use_trial_scroll(browser)
        arranged = post(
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
        report["fixture_response"] = arranged
        browser.wait(
            "(()=>{const r="
            + R
            + ",e=r.entities.find(e=>e.id==="
            + json.dumps(TARGET_ID, ensure_ascii=False)
            + "),p=r.entities.find(e=>e.kind==='pet');return r.map.ready"
            "&&r.map.background.ready&&r.player.sprite_drawn&&r.actor_sprites.failed===0"
            "&&e?.rendered_as==='sprite'&&e.hp===e.hp_max&&p?.rendered_as==='sprite'"
            "&&!r.assistant_status_ui.running&&!r.assistant_status_ui.target_entity_id;})()"
        )
        before = browser.ev(R)
        owner = before["player"]["name"]
        player_id = "entity/player/" + owner
        pet_id = "entity/pet/" + owner
        initial_pet_hp = next(
            entity["hp"] for entity in before["entities"] if entity["id"] == pet_id
        )
        browser.ev(
            """(()=>{const h=JSON.parse(xlqy_action_history(0));
 const t=window.__naturalPet={rows:[],cursor:h.latest,start:performance.now(),stop:false};
 const sample=()=>{const r=JSON.parse(xlqy_render()),history=JSON.parse(xlqy_action_history(t.cursor));
  t.cursor=history.latest;const enemy=r.entities.find(e=>e.id===TARGET),pet=r.entities.find(e=>e.id===PET);
  t.rows.push({ms:performance.now()-t.start,visible:document.visibilityState==='visible',
   map_ready:r.map.ready&&r.map.background.ready,player_sprite:r.player.sprite_drawn,
   actor_failures:r.actor_sprites.failed,running:r.assistant_status_ui.running,
   phase:r.assistant_status_ui.phase,assistant_target:r.assistant_status_ui.target_entity_id,
   player_action:r.player.action,
   enemy:enemy?{hp:enemy.hp,hp_max:enemy.hp_max,rendered_as:enemy.rendered_as}:null,
   pet:pet?{hp:pet.hp,hp_max:pet.hp_max,rendered_as:pet.rendered_as}:null,history});
  if(!t.stop&&performance.now()-t.start<45000)requestAnimationFrame(sample);
 };sample();return true;})()""".replace(
                "TARGET", json.dumps(TARGET_ID, ensure_ascii=False)
            ).replace("PET", json.dumps(pet_id))
        )
        observing = True
        window(browser, "Assistant", "hud.assistant-toggle")
        browser.click("assistant.start")
        assistant_started = True
        browser.wait(R + ".assistant_status_ui.running")
        window(browser, "Assistant", "hud.assistant-toggle", False)
        browser.wait(
            "(()=>{const events=window.__naturalPet.rows.flatMap(r=>r.history.events);"
            "const pet=events.find(e=>e.actor_id==="
            + json.dumps(pet_id)
            + "&&e.target_id==="
            + json.dumps(TARGET_ID, ensure_ascii=False)
            + "&&e.kind_code===1&&(e.result_code===3||e.result_code===5));"
            "return !!pet&&events.some(e=>e.seq>pet.seq&&e.actor_id==="
            + json.dumps(TARGET_ID, ensure_ascii=False)
            + "&&e.target_id==="
            + json.dumps(pet_id)
            + "&&(e.kind_code===1||e.kind_code===2)"
            "&&(e.result_code===3||e.result_code===5));})()"
        )
        time.sleep(0.5)
        rows = browser.ev(
            "(()=>{window.__naturalPet.stop=true;return window.__naturalPet.rows;})()"
        )
        observing = False
        report["assessment"] = assess(rows, player_id, pet_id, initial_pet_hp)
        if not report["assessment"]["passed"]:
            raise ValueError(report["assessment"]["errors"])
        report["status"] = "passed"
        (options.out / "observation.json").write_text(
            json.dumps(rows, ensure_ascii=False, indent=2) + "\n"
        )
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
                    "(()=>{window.__naturalPet.stop=true;return window.__naturalPet.rows;})()"
                )
                (options.out / "observation-incomplete.json").write_text(
                    json.dumps(rows, ensure_ascii=False, indent=2) + "\n"
                )
            if assistant_started and browser.ev(R + ".assistant_status_ui.running"):
                window(browser, "Assistant", "hud.assistant-toggle")
                browser.click("assistant.stop")
                browser.wait("!" + R + ".assistant_status_ui.running")
                window(browser, "Assistant", "hud.assistant-toggle", False)
            report["assistant_stopped"] = not browser.ev(
                R + ".assistant_status_ui.running"
            )
        except Exception as cleanup_error:  # noqa: BLE001 - cleanup must not hide run
            report.update(status="failed", cleanup_error=repr(cleanup_error))
        if fixture_arranged:
            try:
                report["fixture_restore"] = post(
                    options.backend_url.rstrip("/") + "/debug/simulation/map/restore",
                    {"map": "试炼幻境"},
                )
            except Exception as cleanup_error:  # noqa: BLE001 - report exact cleanup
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
