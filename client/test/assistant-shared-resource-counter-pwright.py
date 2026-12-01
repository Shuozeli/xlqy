"""Real Chrome source AutoDig/AutoPeel -> counterattack -> cached-target limit.

Requires an isolated, already-running debug-simulation server and its live log.
No production route, world asset, or server implementation is changed here.
"""

from __future__ import annotations

import argparse
import json
import subprocess
import uuid
from pathlib import Path

from gameplay_browser import GameBrowser
from gameplay_browser.driver import E2E_CHROME  # noqa: E402


def sidecar(filename: str):
    import importlib.util
    path = Path(__file__).with_name(filename)
    spec = importlib.util.spec_from_file_location(filename.removesuffix(".py").replace("-", "_"), path)
    assert spec is not None and spec.loader is not None
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


BASE = sidecar("assistant-shared-counter-pwright.py")
CONTRACT = sidecar("assistant-shared-resource-counter-contract.py")
RESOURCE_SOURCE = sidecar("assistant-resource-lost-target-pwright.py")
R, C, S = BASE.R, BASE.C, BASE.S


def source_gate() -> dict:
    details = RESOURCE_SOURCE.validate_source_cases()
    monster_path = Path(__file__).resolve().parents[2] / "data/monsters/templates.json"
    monsters = json.loads(monster_path.read_text(encoding="utf-8"))
    enemy = [row for row in monsters if row["name"] == CONTRACT.ENEMY_NAME]
    assert len(enemy) == 1
    assert (enemy[0]["attack_interval_secs"], enemy[0]["magic_interval_secs"],
            enemy[0]["magic_count"]) == (2, 6, 1)
    details["attacker_ai"] = {
        "template_sha256": BASE.sha256(monster_path),
        "attack_interval_secs": 2, "magic_interval_secs": 6,
    }
    source_cases = {row["kind"]: row for row in details["cases"]}
    for name, case in CONTRACT.CASES.items():
        source = source_cases[name]
        assert source["mode"] == case["mode"] and source["name"] == case["name"]
        assert source["interaction"] == case["interaction"]
    return details


def bind_recorder(case: dict) -> None:
    """Reuse the gather runner's bounded log/history recorder with exact IDs."""
    class BoundContract:
        HERB_ID = case["id"]
        ENEMY_ID = CONTRACT.ENEMY_ID
        REJECTION = CONTRACT.REJECTION
        _has_exact_field = staticmethod(CONTRACT._has_exact_field)
        parse_rejections = staticmethod(CONTRACT.parse_rejections)
    BASE.CONTRACT = BoundContract


def configure(browser: GameBrowser, case: dict) -> dict:
    ui = BASE.RESOURCES
    ui.window(browser, "Assistant", "hud.assistant-toggle")
    browser.click("assistant.tab.基本设置")
    for code, kind in enumerate(ui.ACTIVITIES):
        ui.set_flag(browser, f"draft_activities.find(row=>row.kind==='{kind}').enabled",
                    f"assistant.activity.{code}.toggle", kind in (case["kind"], "combat"))
    for expression, control in (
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
        ui.set_flag(browser, expression, control, False)
    browser.click("assistant.tab.保护助手")
    ui.set_flag(browser, "draft_efficiency.enabled", "assistant.efficiency.enabled", False)
    browser.click("assistant.tab.过滤助手")
    if case["kind"] == "mine":
        activity = C + f".draft_activities.find(row=>row.kind==='{case['kind']}')"
        if not browser.ev(activity + ".name_filter_enabled"):
            browser.click(f"assistant.filters.{case['code']}.enabled")
        ui.replace_memo(browser, f"assistant.filters.{case['code']}.lines", [case["name"]])
    combat = C + ".draft_activities.find(row=>row.kind==='combat')"
    if not browser.ev(combat + ".name_filter_enabled"):
        browser.click("assistant.filters.4.enabled")
    ui.replace_memo(browser, "assistant.filters.4.lines", [CONTRACT.ENEMY_NAME])
    browser.click("assistant.tab.技能助手")
    if browser.ev(C + ".draft_attack_skills[0].quick_slot") != 0:
        browser.click("assistant.skill.attack.0.select")
        browser.wait(R + ".ui_trace.nodes.some(n=>n.id==='assistant.skill.attack.0.choice.0'&&n.visible&&n.rect)")
        browser.click("assistant.skill.attack.0.choice.0")
    for index in range(6):
        disabled = index != 0
        if bool(browser.ev(C + f".draft_attack_skills[{index}].disabled")) != disabled:
            browser.click(f"assistant.skill.attack.{index}.toggle")
    browser.click("assistant.skill.attack.0.interval")
    browser.pw("press", "Meta+a")
    browser.pw("press", "1")
    browser.wait(C + ".draft_attack_skills[0].min_interval_ms===1000")
    for index in range(4):
        if not browser.ev(C + f".draft_support_skills[{index}].disabled"):
            browser.click(f"assistant.skill.buff.{index}.toggle")
    browser.click("assistant.save")
    browser.wait("!" + C + ".dirty&&!" + C + ".saving")
    view = browser.ev(R)
    saved = view["assistant_config_ui"]
    activities = saved["saved_activities"]
    master_records = ("saved_medicine", "saved_meditation", "saved_escape", "saved_chat")
    master_bools = ("saved_auto_team", "saved_auto_open_package", "saved_auto_repair", "saved_auto_identify")
    result = {
        "enabled_activities": [kind for kind in (case["kind"], "combat")
                               if any(row["kind"] == kind and row["enabled"] for row in activities)],
        "filters": {kind: next(row["include_exact_names"] for row in activities if row["kind"] == kind)
                    for kind in (case["kind"], "combat")},
        "other_masters_disabled": (
            all(not saved[name]["enabled"] for name in master_records)
            and all(not saved[name] for name in master_bools)
            and not saved["saved_auto_mount"] and not saved["saved_efficiency"]["enabled"]),
        "attack_slot_zero_enabled": (
            not saved["saved_attack_skills"][0]["disabled"]
            and saved["saved_attack_skills"][0]["quick_slot"] == 0),
        "attack_slot_zero_interval_ms": saved["saved_attack_skills"][0]["min_interval_ms"],
        "other_attack_and_support_slots_disabled": (
            all(row["disabled"] for row in saved["saved_attack_skills"][1:])
            and all(row["disabled"] for row in saved["saved_support_skills"])),
        "f1_before_fallback": view["hud"]["quick_skill_ids"][0],
        "f1_after_assign": "",
    }
    assert result["enabled_activities"] == [case["kind"], "combat"], result
    assert result["filters"] == {"combat": [CONTRACT.ENEMY_NAME],
                                  case["kind"]: [case["name"]] if case["kind"] == "mine" else []}, result
    assert result["other_masters_disabled"] and result["attack_slot_zero_enabled"]
    assert result["attack_slot_zero_interval_ms"] == 1000 and result["other_attack_and_support_slots_disabled"]
    assert result["f1_before_fallback"] == ""
    ui.window(browser, "Assistant", "assistant.close", False)
    return result


def snapshot(browser: GameBrowser, run_id: int, point: list[int], case: dict) -> dict:
    browser.ready()
    statistics = BASE.refresh_statistics(browser)
    view = browser.ev(R)
    entities = view["entities"]
    resource = next((row for row in entities if row["id"] == case["id"]), None)
    enemy = next((row for row in entities if row["id"] == CONTRACT.ENEMY_ID), None)
    pet = next((row for row in entities if row["kind"] == "pet"), None)
    assert resource is not None and pet is not None, "resource or starter pet not rendered"
    assert [resource["world_x"], resource["world_y"]] == point
    status = view["assistant_status_ui"]
    assert status["run_id"] == run_id
    return {
        "running": status["running"], "run_id": status["run_id"],
        "map_name": view["map_name"], "map_ready": view["map"]["ready"],
        "background_ready": view["map"]["background"]["ready"],
        "player_sprite": view["player"]["sprite_drawn"],
        "actors": view["actor_sprites"], "actor_count": view["actor_count"],
        "unrendered": [row["id"] for row in entities if not row["has_sprite"] or row["rendered_as"] != "sprite"],
        "resource": {"id": resource["id"], "name": resource["name"], "kind": resource["kind"],
                     "interaction": resource["interaction"], "rendered_as": resource["rendered_as"],
                     "hp": resource["hp"], "point": [resource["world_x"], resource["world_y"]]},
        "enemy": ({"id": enemy["id"], "rendered_as": enemy["rendered_as"],
                   "hp": enemy["hp"], "point": [enemy["world_x"], enemy["world_y"]]}
                  if enemy else None),
        "pet_rendered_as": pet["rendered_as"],
        "player_point": BASE.source_point(view["player"]["confirmed"]),
        "statistics": {"running_ms": statistics["running_ms"], case["stat"]: statistics[case["stat"]]},
        "history_gap": False, "transport_gap": False,
        "target_entity_id": status.get("target_entity_id", ""),
    }


def stage_step_ms(case: dict, stage: str, warning_seen: bool,
                  now_seconds: float | None, first_navigation_seconds: float | None) -> int:
    if stage == "combat":
        return 500
    if stage != "fallback" or not warning_seen:
        return 1000
    # The world resolves NPC Hit on its 1 s tick, while Assistant has its own
    # 1 s source callback. Separate both events near the callback boundary;
    # a same-step observation must still fail closed rather than imply order.
    if case["kind"] == "skin" and now_seconds is not None \
            and first_navigation_seconds is not None \
            and now_seconds >= first_navigation_seconds + 0.8 - 0.0005:
        return 20
    return 100


def advance_until(browser: GameBrowser, backend: str, recorder: BASE.Recorder,
                  case: dict, stage: str, predicate, maximum: int = 300) -> None:
    elapsed_ms = 0
    for _ in range(maximum):
        before = browser.ev(R + ".timeline.seconds") if stage == "fallback" else None
        step_ms = stage_step_ms(
            case, stage,
            any(row["stage"] == stage for row in recorder.warnings),
            before, recorder.fallback_gate["first_navigation_clock_seconds"],
        )
        if stage == "fallback" and case["kind"] != "skin" and step_ms == 100:
            first = recorder.fallback_gate["first_navigation_clock_seconds"]
            assert first is not None and before + 0.1 < first + 1.0 - 0.0005
        prior_fallback_count = len([row for row in recorder.warnings if row["stage"] == "fallback"])
        prior_action_count = len(recorder.actions)
        BASE.RESOURCES.clock(browser, backend, "advance", step_ms)
        elapsed_ms += step_ms
        recorder.drain(stage)
        if stage == "fallback":
            after = browser.ev(R + ".timeline.seconds")
            rows = [row for row in recorder.warnings if row["stage"] == stage]
            assert all(row["target_id"] == CONTRACT.ENEMY_ID
                       and row["reason"] == "navigation-unreachable"
                       for row in rows), rows
            assert [row["navigation_id"] for row in rows] == list(
                range(case["pre"] + 1, case["pre"] + len(rows) + 1)), rows
            if case["kind"] != "skin":
                assert len(rows) <= 1, rows
            if rows and recorder.fallback_gate["first_navigation_clock_seconds"] is None:
                assert rows[0]["navigation_id"] == case["pre"] + 1
                recorder.fallback_gate["first_navigation_clock_seconds"] = after
            hits = [row for row in recorder.actions if row["stage"] == stage
                    and row["actor_id"] == CONTRACT.ENEMY_ID
                    and row["target_id"] == "entity/player/" + recorder.player
                    and row["kind_code"] in (1, 2) and row["result_code"] in (3, 5)]
            if hits:
                recorder.fallback_gate["enemy_hit_seq"] = hits[0]["seq"]
            authoritative = BASE.refresh_statistics(browser)
            new_ids = [row["navigation_id"] for row in rows[prior_fallback_count:]]
            if hits and recorder.fallback_gate.get("hit_running_ms") is None:
                recorder.fallback_gate["hit_running_ms"] = authoritative["running_ms"]
                recorder.fallback_gate["hit_step_new_navigation_ids"] = new_ids
                if case["kind"] == "skin":
                    assert not new_ids, (
                        "cannot order the authoritative monster Hit and DoRun in one clock step",
                        recorder.fallback_gate,
                    )
            recorder.fallback_gate["steps"].append({
                "clock_before_seconds": before, "clock_after_seconds": after,
                "advanced_ms": step_ms, "assistant_running_ms": authoritative["running_ms"],
                "navigation_ids": [row["navigation_id"] for row in rows],
                "new_navigation_ids": new_ids,
                "monster_player_hit_seqs": [row["seq"] for row in hits],
            })
        if stage == "combat":
            rows = [row for row in recorder.warnings if row["stage"] == stage]
            fallback_count = len([row for row in recorder.warnings if row["stage"] == "fallback"])
            assert len(rows) <= (2 if case["kind"] == "skin" else 1) and all(
                row["target_id"] == CONTRACT.ENEMY_ID
                and row["reason"] == "navigation-unreachable"
                and row["navigation_id"] == case["pre"] + fallback_count + index + 1
                for index, row in enumerate(rows)), rows
            if rows and recorder.fallback_gate["second_dorun_running_ms"] is None:
                recorder.fallback_gate["second_dorun_running_ms"] = BASE.refresh_statistics(browser)["running_ms"]
                recorder.fallback_gate["second_dorun_clock_seconds"] = browser.ev(R + ".timeline.seconds")
            if case["kind"] == "skin" and len(rows) == 2 \
                    and recorder.fallback_gate["skill_callback_dorun_running_ms"] is None:
                recorder.fallback_gate["skill_callback_dorun_running_ms"] = (
                    BASE.refresh_statistics(browser)["running_ms"])
                recorder.fallback_gate["skill_callback_accepted_seqs"] = [
                    row["seq"] for row in recorder.actions[prior_action_count:]
                    if row["actor_id"] == "entity/player/" + recorder.player
                    and row["target_id"] == CONTRACT.ENEMY_ID
                    and row["kind_code"] == 2 and row["skill_id"] == CONTRACT.SKILL_ID
                    and row["result_code"] == 1
                ]
                assert recorder.fallback_gate["skill_callback_accepted_seqs"], (
                    "source Magic and second live DoRun must share one callback",
                    recorder.fallback_gate,
                )
        if predicate(recorder):
            return
    raise AssertionError(f"{case['kind']} {stage} did not converge after {elapsed_ms} simulated ms")


def run(browser: GameBrowser, args, report: dict) -> None:
    case = CONTRACT.CASES[args.case]
    player_name = BASE.RESOURCES.create_character(browser, report["account"])
    report["identity"] = {"player_id": "entity/player/" + player_name}
    initial = browser.ev(R)
    assert initial["map_name"] == BASE.GEOMETRY.CITY
    placement = BASE.GEOMETRY.plan(tuple(BASE.source_point(initial["player"]["confirmed"])))
    report["placement"] = placement
    stage, resource, near, far, replacement = (
        placement[key] for key in ("stage", "herb", "near_enemy", "far_enemy", "replacement"))
    stage = BASE.walk_to_stage(browser, stage, resource)
    placement["stage_actual"] = stage
    BASE.RESOURCES.clock(browser, args.backend_url, "pause")
    report["clock_paused"] = True
    BASE.control(args.backend_url, "resources/showcase", map=BASE.GEOMETRY.CITY,
                 x=resource[0], y=resource[1], mode=case["mode"], index=0,
                 at_origin="true", full="false")
    actor = BASE.wait_actor(browser, case["id"], resource)
    assert actor["name"] == case["name"] and actor["kind"] == case["actor_kind"]
    assert actor["interaction"] == case["interaction"]
    BASE.control(args.backend_url, "combat/showcase", map=BASE.GEOMETRY.CITY,
                 name=CONTRACT.ENEMY_NAME, x=near[0] + 392, y=near[1], count=1,
                 reset="false" if case["kind"] == "skin" else "true")
    spawned = BASE.wait_actor(browser, CONTRACT.ENEMY_ID, near)
    # Peel showcase represents its corpse as EntityKind::Enemy. A reset=true
    # combat fixture would silently delete it, unlike TaskObject ore/herbs.
    # Fail before starting Assistant if either actor disappeared.
    BASE.wait_actor(browser, case["id"], resource)
    report["fixture_both_actors_preserved"] = True
    browser.ready(expect_enemy=True)
    hp_before = spawned["hp"]
    baseline = browser.ev("JSON.parse(window.xlqy_action_history(0)).latest")
    browser.ev("window.xlqy_cmd(" + json.dumps("attacknow " + CONTRACT.ENEMY_ID, ensure_ascii=False) + ");true")
    for _ in range(80):
        BASE.RESOURCES.clock(browser, args.backend_url, "advance", 100)
        events = browser.ev(f"JSON.parse(window.xlqy_action_history({baseline}))")
        assert events["gap"] is False
        hit = next((row for row in events["events"] if row["actor_id"] == report["identity"]["player_id"]
                    and row["target_id"] == CONTRACT.ENEMY_ID
                    and row["kind_code"] == 1 and row["result_code"] == 3), None)
        if hit:
            after = BASE.wait_actor(browser, CONTRACT.ENEMY_ID)
            report["seed_attack"] = {**{key: hit[key] for key in ("actor_id", "target_id", "kind_code", "result_code")},
                                     "server_authoritative": True, "hp_before": hp_before, "hp_after": after["hp"]}
            assert hp_before > after["hp"] > 0
            break
    else:
        raise AssertionError("ordinary nonlethal seed attack did not converge")
    BASE.control(args.backend_url, "combat/relocate", map=BASE.GEOMETRY.CITY,
                 name=CONTRACT.ENEMY_NAME, index=0, x=far[0], y=far[1])
    BASE.wait_actor(browser, CONTRACT.ENEMY_ID, far)
    # A hidden CDP tab can leave both UiModel and semantic trace stale even
    # while Chrome's captured framebuffer still shows the assistant window.
    # Give this case its own foreground check before touching source controls.
    if case["kind"] == "skin":
        browser.activate()
        assert browser.ev("document.visibilityState") == "visible"
    report["config"] = configure(browser, case)
    report["resource_point"] = resource
    if case["kind"] == "skin":
        # The original attacker uses physical interval 2 and magic interval
        # 6. One source AI second before starting Assistant makes its first
        # close in-range callback a physical attack instead of a late magic
        # cast; longer warmups can hit the magic-due ai_timer=7 boundary.
        # Keep both actors present while this ordinary world second passes.
        report["pre_run_cooldown_warmup_ms"] = 0
        for _ in range(1):
            BASE.control(args.backend_url, "combat/relocate", map=BASE.GEOMETRY.CITY,
                         name=CONTRACT.ENEMY_NAME, index=0, x=far[0], y=far[1])
            BASE.wait_actor(browser, CONTRACT.ENEMY_ID, far)
            BASE.RESOURCES.clock(browser, args.backend_url, "advance", 1000)
            BASE.wait_actor(browser, case["id"], resource)
            report["pre_run_cooldown_warmup_ms"] += 1000
    recorder = BASE.Recorder(browser, args.server_log, player_name)
    recorder.fallback_gate.update(hit_running_ms=None,
                                  hit_step_new_navigation_ids=None,
                                  second_dorun_clock_seconds=None,
                                  skill_callback_dorun_running_ms=None,
                                  skill_callback_accepted_seqs=None,
                                  pre_assignment_skill_seqs=None)
    report["actions"] = recorder.actions
    report["warnings"] = recorder.warnings
    report["navigation_log"] = recorder.raw_log
    report["fallback_gate"] = recorder.fallback_gate
    report["snapshots"] = {"pre": [], "resume": []}
    BASE.RESOURCES.start(browser)
    run_id = browser.ev(S + ".run_id")
    assert type(run_id) is int and run_id > 0
    report["run_id"] = run_id

    for wanted in range(1, case["pre"] + 1):
        BASE.control(args.backend_url, "combat/relocate", map=BASE.GEOMETRY.CITY,
                     name=CONTRACT.ENEMY_NAME, index=0, x=far[0], y=far[1])
        BASE.wait_actor(browser, CONTRACT.ENEMY_ID, far)
        advance_until(browser, args.backend_url, recorder, case, "pre",
                      lambda rec: len([row for row in rec.warnings if row["stage"] == "pre"]) >= wanted)
        rows = [row for row in recorder.warnings if row["stage"] == "pre"]
        assert len(rows) == wanted and rows[-1]["target_id"] == case["id"], rows
        report["snapshots"]["pre"].append(snapshot(browser, run_id, resource, case))

    BASE.control(args.backend_url, "combat/relocate", map=BASE.GEOMETRY.CITY,
                 name=CONTRACT.ENEMY_NAME, index=0, x=near[0], y=near[1])
    BASE.wait_actor(browser, CONTRACT.ENEMY_ID, near)
    def fallback_ready(rec):
        hits = [row for row in rec.actions if row["stage"] == "fallback"
                and row["actor_id"] == CONTRACT.ENEMY_ID
                and row["target_id"] == report["identity"]["player_id"]
                and row["result_code"] in (3, 5)]
        rows = [row for row in rec.warnings if row["stage"] == "fallback"]
        assert case["kind"] == "skin" or len(rows) <= 1
        return bool(hits) and len(rows) >= 1
    advance_until(browser, args.backend_url, recorder, case, "fallback", fallback_ready)
    report["snapshots"]["fallback"] = snapshot(browser, run_id, resource, case)
    if case["kind"] == "skin":
        # The world queues the real NPC hit for its next 1 s tick. That tick
        # can be later than one assistant callback. Keep F1 empty and prove
        # the first separate callback after the authoritative Hit still
        # performs the source's live second DoRun before assigning the skill.
        advance_until(browser, args.backend_url, recorder, case, "combat",
                      lambda rec: any(row["stage"] == "combat" for row in rec.warnings))
        recorder.fallback_gate["pre_assignment_skill_seqs"] = [
            row["seq"] for row in recorder.actions
            if row["actor_id"] == report["identity"]["player_id"]
            and row["kind_code"] == 2 and row["skill_id"] == CONTRACT.SKILL_ID
        ]
        assert not recorder.fallback_gate["pre_assignment_skill_seqs"]
    browser.ev("window.xlqy_cmd(" + json.dumps("assignskill " + CONTRACT.SKILL_ID + " 0", ensure_ascii=False) + ");true")
    browser.wait(R + ".hud.quick_skill_ids[0]===" + json.dumps(CONTRACT.SKILL_ID, ensure_ascii=False))
    report["config"]["f1_after_assign"] = browser.ev(R + ".hud.quick_skill_ids[0]")
    report["fallback_gate"]["f1_assignment_clock_seconds"] = browser.ev(R + ".timeline.seconds")
    deadline = (report["fallback_gate"]["second_dorun_clock_seconds"]
                if case["kind"] == "skin" else report["fallback_gate"]["first_navigation_clock_seconds"])
    assert report["fallback_gate"]["f1_assignment_clock_seconds"] < deadline + 1.0 - 0.0005
    if case["kind"] == "skin":
        assert report["fallback_gate"]["f1_assignment_clock_seconds"] >= deadline
    assert browser.ev(S + ".run_id") == run_id and browser.ev(S + ".running") is True
    def skill_done(rec):
        events = [row for row in rec.actions if row["stage"] == "combat"
                  and row["actor_id"] == report["identity"]["player_id"]
                  and row["target_id"] == CONTRACT.ENEMY_ID
                  and row["kind_code"] == 2 and row["skill_id"] == CONTRACT.SKILL_ID]
        return any(row["result_code"] == 1 for row in events) and any(row["result_code"] in (3, 5) for row in events)
    advance_until(browser, args.backend_url, recorder, case, "combat", skill_done)
    report["snapshots"]["combat"] = snapshot(browser, run_id, resource, case)
    if case["kind"] == "skin":
        # A reset=true showcase would delete the Enemy-kind source corpse.
        # Relocate the same attacker beyond source aggro distance instead.
        BASE.control(args.backend_url, "combat/relocate", map=BASE.GEOMETRY.CITY,
                     name=CONTRACT.ENEMY_NAME, index=0,
                     x=replacement[0], y=replacement[1])
    else:
        BASE.control(args.backend_url, "combat/showcase", map=BASE.GEOMETRY.CITY,
                     name="花蝴蝶", x=replacement[0] + 392, y=replacement[1], count=1, reset="true")
        browser.wait("!" + R + ".entities.some(e=>e.id===" + json.dumps(CONTRACT.ENEMY_ID, ensure_ascii=False) + ")")
    BASE.wait_actor(browser, case["id"], resource)
    for wanted in range(1, case["resume"] + 1):
        advance_until(browser, args.backend_url, recorder, case, "resume",
                      lambda rec: len([row for row in rec.warnings if row["stage"] == "resume"]) >= wanted)
        rows = [row for row in recorder.warnings if row["stage"] == "resume"]
        assert len(rows) == wanted and rows[-1]["target_id"] == case["id"], rows
        report["snapshots"]["resume"].append(snapshot(browser, run_id, resource, case))
    before = len(recorder.warnings)
    BASE.RESOURCES.clock(browser, args.backend_url, "advance", 1000)
    recorder.drain("exhausted")
    exhausted_warnings = recorder.warnings[before:]
    assert not any(row["target_id"] == case["id"] for row in exhausted_warnings), exhausted_warnings
    if case["kind"] == "mine":
        assert not exhausted_warnings, exhausted_warnings
    report["snapshots"]["exhausted"] = snapshot(browser, run_id, resource, case)
    (args.out / "assistant-navigation.log").write_text("\n".join(recorder.raw_log) + "\n", encoding="utf-8")
    report["checks"] = CONTRACT.assess(report)


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--case", choices=sorted(CONTRACT.CASES), required=True)
    parser.add_argument("--url", required=True)
    parser.add_argument("--backend-url", required=True)
    parser.add_argument("--server-log", type=Path, required=True)
    parser.add_argument("--server-binary", type=Path, required=True)
    parser.add_argument("--work-dir", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    args = parser.parse_args()
    BASE.RESOURCES.validate_urls(args.url, args.backend_url)
    for name in ("server_log", "server_binary", "work_dir", "out"):
        setattr(args, name, getattr(args, name).resolve())
    assert args.server_log.is_file() and args.server_binary.is_file()
    assert not args.work_dir.exists() and not args.out.exists(), "preserve earlier browser evidence"
    assert BASE.SOURCE_FILE.is_file() and BASE.sha256(BASE.SOURCE_FILE) == CONTRACT.SOURCE_SHA256
    source = source_gate()
    bind_recorder(CONTRACT.CASES[args.case])
    args.work_dir.mkdir(parents=True)
    args.out.mkdir(parents=True)
    report = {
        "status": "running", "browser_e2e": False,
        "scope": "source-shared-m-AttackCount-AutoDig-AutoPeel",
        "case": args.case, "account": "sr" + uuid.uuid4().hex[:8],
        "resource_source": source,
        "source_sha256": BASE.sha256(BASE.SOURCE_FILE),
        "server_binary_sha256": BASE.sha256(args.server_binary),
        "server_binary": str(args.server_binary), "server_log": str(args.server_log),
        "debug_simulation": True, "dedicated_chrome_cdp": True,
    }
    browser = GameBrowser(args.work_dir)
    opened = False
    try:
        report["chrome_start"] = subprocess.run([E2E_CHROME, "start"], check=True, capture_output=True, text=True).stdout.strip()
        report["chrome_status"] = subprocess.run([E2E_CHROME, "status"], check=True, capture_output=True, text=True).stdout.strip()
        browser.pw("open", args.url)
        opened = True
        run(browser, args, report)
        report.update(status="passed", browser_e2e=True)
    except Exception as error:
        report.update(status="failed", browser_e2e=False, error=repr(error))
        if opened:
            try:
                report["failure_browser_state"] = browser.ev(
                    "(()=>{const ui=JSON.parse(window.xlqy_ui_state());"
                    "const render=JSON.parse(window.xlqy_render());"
                    "return {visibility:document.visibilityState,"
                    "ui_open:ui.open.includes('Assistant'),"
                    "trace_open:render.ui_trace.nodes.some(n=>n.id==='assistant.close'&&n.visible),"
                    "run_id:render.assistant_status_ui.run_id,"
                    "timeline_seconds:render.timeline.seconds};})()"
                )
                report["failure_render"] = browser.ev(R)
                browser.pw("screenshot", "--filename", str(args.out / "failure.png"))
            except Exception as diagnostic_error:
                report["diagnostic_error"] = repr(diagnostic_error)
        raise
    finally:
        if report["status"] == "running":
            report.update(status="aborted", browser_e2e=False, error="runner interrupted")
        if opened:
            try:
                BASE.RESOURCES.stop(browser)
            except Exception as error:
                report["cleanup_error"] = repr(error)
            try:
                browser.pw("close")
            except Exception as error:
                report["close_error"] = repr(error)
        if report.get("clock_paused"):
            try:
                BASE.control(args.backend_url, "resume")
            except Exception as error:
                report["clock_cleanup_error"] = repr(error)
        if any(key in report for key in ("cleanup_error", "close_error", "clock_cleanup_error")):
            report.update(status="failed", browser_e2e=False)
        BASE.write_report(args.out / "report.json", report)
        print(json.dumps({"status": report["status"], "case": args.case, "out": str(args.out)}), flush=True)
    if report["status"] != "passed":
        raise RuntimeError("shared-resource-counter E2E cleanup failed; inspect report.json")


if __name__ == "__main__":
    main()
