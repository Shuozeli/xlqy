"""Prove the source Assistant attacks a real enemy inside Hangzhou city ground."""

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
MAP_NAME = "杭州城"
TARGET_NAME = "玄灵兽"
TARGET_ID = "entity/npc-spawn/debug-combat-showcase/玄灵兽/000"
CITY_QUAD = ((27919, 9185), (14046, 2231), (322, 9095), (14223, 16040))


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
    for character in "City" + account[2:]:
        browser.pw("press", character)
    browser.click("session.character-create.confirm")
    browser.wait("JSON.parse(window.xlqy_session_state()).screen==='Game'")
    browser.ready()


def configure_pet_only(browser: GameBrowser) -> dict:
    window(browser, "Assistant", "hud.assistant-toggle")
    browser.click("assistant.tab.基本设置")
    browser.wait(C + ".initialized===true")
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
    for index in range(6):
        if not browser.ev(C + f".draft_attack_skills[{index}].disabled"):
            browser.click(f"assistant.skill.attack.{index}.toggle")
    for index in range(4):
        if not browser.ev(C + f".draft_support_skills[{index}].disabled"):
            browser.click(f"assistant.skill.buff.{index}.toggle")
    if browser.ev(C + ".dirty"):
        browser.click("assistant.save")
    browser.wait("!" + C + ".dirty&&!" + C + ".saving")
    config = browser.ev(C)
    activities = config["saved_activities"]
    if not any(row["kind"] == "combat" and row["enabled"] for row in activities):
        raise AssertionError("combat activity is not enabled")
    if any(row["kind"] != "combat" and row["enabled"] for row in activities):
        raise AssertionError("a non-combat activity remained enabled")
    if any(not row["disabled"] for row in config["saved_attack_skills"]):
        raise AssertionError("player attack skills remained enabled")
    return config


def post(endpoint: str, params: dict[str, object]) -> dict[str, object]:
    with urlopen(
        Request(endpoint + "?" + urlencode(params), method="POST"), timeout=30
    ) as response:
        body = response.read()
        return {
            "status": response.status,
            "content_type": response.headers.get("Content-Type"),
            "bytes": len(body),
        }


def source_city_contains(x: int, y: int) -> bool:
    top = min(CITY_QUAD, key=lambda point: point[1])
    left = min(CITY_QUAD, key=lambda point: point[0])
    bottom = max(CITY_QUAD, key=lambda point: point[1])
    right = max(CITY_QUAD, key=lambda point: point[0])
    if y < top[1] or y > bottom[1] or x < left[0] or x > right[0]:
        return False
    relative = [(point[0] - x, point[1] - y) for point in (top, left, bottom, right)]
    for first, second in zip(relative, relative[1:] + relative[:1], strict=True):
        if first[0] * second[1] > second[0] * first[1]:
            return False
    return True


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--url", required=True)
    parser.add_argument("--backend-url", required=True)
    parser.add_argument("--work-dir", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    options = parser.parse_args()
    options.work_dir = options.work_dir.resolve()
    options.out = options.out.resolve()
    assert not options.work_dir.exists(), "task-specific Pwright directory already exists"
    assert not options.out.exists(), "preserve prior browser evidence"
    options.work_dir.mkdir(parents=True)
    options.out.mkdir(parents=True)

    subprocess_result = subprocess.run(
        [E2E_CHROME, "start"], check=True, capture_output=True, text=True
    )
    browser = GameBrowser(options.work_dir)
    browser.url = options.url
    report: dict[str, object] = {
        "status": "running",
        "scope": "source-assistant-hangzhou-city-target",
        "chrome_start": subprocess_result.stdout.strip(),
        "source_city_quad": CITY_QUAD,
    }
    assistant_started = False
    fixture_arranged = False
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
            raise AssertionError("client URL is not bound to the isolated debug backend")

        account = "ct" + uuid.uuid4().hex[:8]
        report["account"] = account
        create_character(browser, account)
        starter = browser.ev(R)
        pet = next(
            (item for item in starter["inventory_state"]["equip"] if item["index"] == 9),
            None,
        )
        if (
            starter["map_name"] != MAP_NAME
            or pet is None
            or pet["name"] != "雪刃虎"
            or pet["pet_life"] <= 0
        ):
            raise AssertionError("fresh Hangzhou starter/pet gate failed")
        report["starter"] = {
            "name": starter["player"]["name"],
            "map": starter["map_name"],
            "x": starter["player"]["confirmed"][0],
            "y": starter["player"]["confirmed"][1],
            "pet": pet,
        }
        report["config"] = configure_pet_only(browser)

        origin_x = starter["player"]["confirmed"][0] + 256
        origin_y = starter["player"]["confirmed"][1]
        report["fixture_response"] = post(
            options.backend_url.rstrip("/") + "/debug/simulation/combat/showcase",
            {
                "map": MAP_NAME,
                "name": TARGET_NAME,
                "x": origin_x,
                "y": origin_y,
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
            + "),p=r.entities.find(e=>e.kind==='pet');return r.map.ready"
            "&&r.map.background.ready&&r.player.sprite_drawn&&r.actor_sprites.failed===0"
            "&&e?.rendered_as==='sprite'&&e.hp===e.hp_max&&p?.rendered_as==='sprite'"
            "&&!r.assistant_status_ui.running&&!r.assistant_status_ui.target_entity_id;})()"
        )
        before = browser.ev(R)
        enemy = next(entity for entity in before["entities"] if entity["id"] == TARGET_ID)
        pet_entity = next(entity for entity in before["entities"] if entity["kind"] == "pet")
        if not source_city_contains(enemy["world_x"], enemy["world_y"]):
            raise AssertionError(f"debug enemy is outside the source city quad: {enemy}")
        report["arranged"] = {
            "enemy": enemy,
            "pet": pet_entity,
            "actor_sprites": before["actor_sprites"],
            "source_city_contains": True,
        }
        browser.pw(
            "screenshot", "--filename", str(options.out / "arranged-city-target.png")
        )

        owner = before["player"]["name"]
        player_id = "entity/player/" + owner
        pet_id = pet_entity["id"]
        browser.ev(
            """(()=>{const h=JSON.parse(xlqy_action_history(0));
 const t=window.__cityTarget={rows:[],cursor:h.latest,start:performance.now(),stop:false};
 const sample=()=>{const r=JSON.parse(xlqy_render()),history=JSON.parse(xlqy_action_history(t.cursor));
  t.cursor=history.latest;const enemy=r.entities.find(e=>e.id===TARGET),pet=r.entities.find(e=>e.id===PET);
  t.rows.push({ms:performance.now()-t.start,visible:document.visibilityState==='visible',
   map_ready:r.map.ready&&r.map.background.ready,player_sprite:r.player.sprite_drawn,
   actor_failures:r.actor_sprites.failed,running:r.assistant_status_ui.running,
   phase:r.assistant_status_ui.phase,assistant_target:r.assistant_status_ui.target_entity_id,
   player_action:r.player.action,enemy:enemy?{x:enemy.world_x,y:enemy.world_y,hp:enemy.hp,
   hp_max:enemy.hp_max,rendered_as:enemy.rendered_as}:null,
   pet:pet?{hp:pet.hp,hp_max:pet.hp_max,rendered_as:pet.rendered_as}:null,history});
  if(!t.stop&&performance.now()-t.start<45000)requestAnimationFrame(sample);
 };sample();return true;})()""".replace(
                "TARGET", json.dumps(TARGET_ID, ensure_ascii=False)
            ).replace("PET", json.dumps(pet_id))
        )
        window(browser, "Assistant", "hud.assistant-toggle")
        browser.click("assistant.start")
        assistant_started = True
        browser.wait(R + ".assistant_status_ui.running")
        window(browser, "Assistant", "hud.assistant-toggle", False)
        browser.wait(
            "(()=>window.__cityTarget.rows.some(r=>r.assistant_target==="
            + json.dumps(TARGET_ID, ensure_ascii=False)
            + ")&&window.__cityTarget.rows.flatMap(r=>r.history.events).some(e=>e.actor_id==="
            + json.dumps(pet_id)
            + "&&e.target_id==="
            + json.dumps(TARGET_ID, ensure_ascii=False)
            + "&&e.kind_code===1&&(e.result_code===3||e.result_code===5)))()"
        )
        time.sleep(0.5)
        rows = browser.ev(
            "(()=>{window.__cityTarget.stop=true;return window.__cityTarget.rows;})()"
        )
        events = {}
        for row in rows:
            if (
                not row["visible"]
                or not row["map_ready"]
                or not row["player_sprite"]
                or row["actor_failures"] != 0
            ):
                raise AssertionError("map/player/actor render gate regressed")
            for event in row["history"]["events"]:
                events[event["seq"]] = event
        actions = [events[sequence] for sequence in sorted(events)]
        if any(
            event["actor_id"] == player_id and event["kind_code"] in (1, 2)
            for event in actions
        ):
            raise AssertionError("player action contaminated the pet-only city proof")
        pet_hits = [
            event
            for event in actions
            if event["actor_id"] == pet_id
            and event["target_id"] == TARGET_ID
            and event["kind_code"] == 1
            and event["result_code"] in (3, 5)
        ]
        if not pet_hits:
            raise AssertionError("pet never attacked the Assistant's city target")
        report["assessment"] = {
            "passed": True,
            "samples": len(rows),
            "assistant_target_observed": any(
                row["assistant_target"] == TARGET_ID for row in rows
            ),
            "pet_hit_sequence": min(event["seq"] for event in pet_hits),
            "player_attack_absent": True,
            "source_city_target_verified": True,
        }
        (options.out / "observation.json").write_text(
            json.dumps(rows, ensure_ascii=False, indent=2) + "\n"
        )
        browser.pw("screenshot", "--filename", str(options.out / "passed.png"))
        report["status"] = "passed"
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
            if assistant_started and browser.ev(R + ".assistant_status_ui.running"):
                window(browser, "Assistant", "hud.assistant-toggle")
                browser.click("assistant.stop")
                browser.wait("!" + R + ".assistant_status_ui.running")
                window(browser, "Assistant", "hud.assistant-toggle", False)
            report["assistant_stopped"] = not browser.ev(
                R + ".assistant_status_ui.running"
            )
        except Exception as cleanup_error:  # noqa: BLE001 - preserve original failure
            report.update(status="failed", cleanup_error=repr(cleanup_error))
        if fixture_arranged:
            try:
                report["fixture_restore"] = post(
                    options.backend_url.rstrip("/")
                    + "/debug/simulation/map/restore",
                    {"map": MAP_NAME},
                )
            except Exception as cleanup_error:  # noqa: BLE001
                report.update(status="failed", fixture_cleanup_error=repr(cleanup_error))
        try:
            browser.pw("close")
        except Exception as cleanup_error:  # noqa: BLE001
            report.update(status="failed", browser_cleanup_error=repr(cleanup_error))
        (options.out / "report.json").write_text(
            json.dumps(report, ensure_ascii=False, indent=2) + "\n"
        )
        print(json.dumps({"status": report["status"]}, ensure_ascii=False))


if __name__ == "__main__":
    main()
