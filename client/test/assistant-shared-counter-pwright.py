"""Real Chrome/Pwright proof of original Assistant.cpp's shared m_AttackCount.

Requires an already running isolated --debug-simulation server and its log.
This runner never starts/restarts a game server or changes server code/assets.
"""

from __future__ import annotations

import os
import argparse
import hashlib
import importlib.util
import json
import math
import subprocess
import time
import uuid
from pathlib import Path
from urllib.parse import urlencode
from urllib.request import Request, urlopen

from gameplay_browser import GameBrowser
from gameplay_browser.driver import E2E_CHROME  # noqa: E402

# The original C++ client source is not part of this repository; point
# XLQY_ORIGINAL_SOURCE at a local checkout to run the source gates.
ORIGINAL_SOURCE_ROOT = Path(
    os.environ.get("XLQY_ORIGINAL_SOURCE", "/path/to/original-source")
)


def sidecar(filename: str):
    path = Path(__file__).with_name(filename)
    spec = importlib.util.spec_from_file_location(filename.removesuffix(".py").replace("-", "_"), path)
    assert spec is not None and spec.loader is not None
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


CONTRACT = sidecar("assistant-shared-counter-e2e-contract.py")
GEOMETRY = sidecar("assistant-shared-counter-geometry.py")
RESOURCES = sidecar("assistant-resources-pwright.py")
TARGET = sidecar("assistant-source-target-acquisition-pwright.py")
R = "JSON.parse(window.xlqy_render())"
C = R + ".assistant_config_ui"
S = R + ".assistant_status_ui"
SOURCE_FILE = ORIGINAL_SOURCE_ROOT / "GameClient/Src/Assistant.cpp"
MAX_STEPS = 300


def sha256(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as source:
        for chunk in iter(lambda: source.read(1024 * 1024), b""):
            digest.update(chunk)
    return digest.hexdigest()


def write_report(path: Path, report: dict) -> None:
    path.write_text(json.dumps(report, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")


def control(backend: str, route: str, **query: object) -> None:
    url = backend.rstrip("/") + "/debug/simulation/" + route + "?" + urlencode(query)
    with urlopen(Request(url, method="POST"), timeout=30) as response:
        body = response.read()
        assert response.status == 204 and not body, (route, response.status, body)


def source_point(raw: list[float]) -> list[int]:
    assert len(raw) == 2 and all(math.isfinite(value) for value in raw)
    return [int(math.floor(value + 0.5)) for value in raw]


def wait_actor(browser: GameBrowser, identity: str, point: list[int] | None = None) -> dict:
    browser.wait(
        "(()=>{const e=" + R + ".entities.find(e=>e.id===" + json.dumps(identity, ensure_ascii=False)
        + ");return e?.rendered_as==='sprite'&&e?.has_sprite&&Boolean(e?.frame_url)"
        + ("&&e.world_x===" + str(point[0]) + "&&e.world_y===" + str(point[1]) if point else "")
        + ";})()"
    )
    actor = browser.ev(R + ".entities.find(e=>e.id===" + json.dumps(identity, ensure_ascii=False) + ")")
    assert actor["rendered_as"] == "sprite" and actor["has_sprite"]
    if point is not None:
        assert [actor["world_x"], actor["world_y"]] == point, actor
    return actor


def walk_to_stage(browser: GameBrowser, stage: list[int], herb: list[int]) -> list[int]:
    # Ordinary source paths finish at the centre of a source cell. The real
    # combat showcase also snaps its NPC to that centre, where source
    # CheckObst rejects a zero-length assistant attack line. Walk normally
    # to the centre, then interrupt one ordinary Run a few world units into
    # the adjacent passable cell with another ordinary walk command. That
    # command sends the client's normal Move/Stand checkpoint, not a debug
    # player teleport or a fabricated assistant action.
    centre = [stage[0] - 22, stage[1]]
    assert centre == [herb[0] - 128, herb[1]]
    browser.ev(f"window.xlqy_cmd('walk {centre[0]} {centre[1]}');true")
    browser.wait(
        "(()=>{const p=" + R + ".player,c=p.confirmed;return !p.moving&&!p.path_waiting"
        "&&p.server_motion===null&&p.route_destination===null"
        f"&&Math.abs(c[0]-{centre[0]})<=1&&Math.abs(c[1]-{centre[1]})<=1;}})()"
    )
    assert source_point(browser.ev(R + ".player.confirmed")) == centre
    browser.ev(
        "new Promise((resolve,reject)=>{"
        "const deadline=performance.now()+12000;"
        f"const centreX={centre[0]},centreY={centre[1]};"
        f"window.xlqy_cmd('walk {centre[0] + 64} {centre[1]}');"
        "function sample(){const p=JSON.parse(window.xlqy_render()).player;"
        "const x=p.predicted[0],y=p.predicted[1],dx=x-centreX;"
        "if(dx>=18&&dx<=27&&Math.abs(y-centreY)<=2){"
        "window.xlqy_cmd('walk '+Math.round(x)+' '+Math.round(y));"
        "resolve({interrupted_at:[x,y],requested:[Math.round(x),Math.round(y)]});return;}"
        "if(performance.now()>deadline||dx>27){"
        "reject(Error('ordinary Run missed same-cell offset: '+JSON.stringify(p)));return;}"
        "requestAnimationFrame(sample);}requestAnimationFrame(sample);})"
    )
    browser.pw(
        "wait-until",
        "(()=>{const p=" + R + ".player,c=p.confirmed;return !p.moving&&!p.path_waiting"
        "&&p.server_motion===null&&p.route_destination===null"
        f"&&c[0]>={centre[0] + 17}&&c[0]<={centre[0] + 27}"
        f"&&Math.abs(c[1]-{centre[1]})<=2;}})()",
        "--timeout", "12000",
    )
    confirmed = source_point(browser.ev(R + ".player.confirmed"))
    assert confirmed != centre and confirmed[0] // 64 == centre[0] // 64
    assert confirmed[1] // 32 == centre[1] // 32
    assert math.isqrt((confirmed[0] - herb[0]) ** 2 + 4 * (confirmed[1] - herb[1]) ** 2) > 100
    # Source move-code 10 checks [2*speed,4*speed) on its first frame;
    # speed 16 and aoe half-width 16 must intersect the same-cell enemy.
    assert abs(32 - (confirmed[0] - centre[0])) <= 16
    browser.ready()
    return confirmed


def configure(browser: GameBrowser) -> dict:
    RESOURCES.window(browser, "Assistant", "hud.assistant-toggle")
    browser.click("assistant.tab.基本设置")
    browser.wait(C + ".initialized===true")
    for code, kind in enumerate(RESOURCES.ACTIVITIES):
        RESOURCES.set_flag(
            browser,
            f"draft_activities.find(row=>row.kind==='{kind}').enabled",
            f"assistant.activity.{code}.toggle",
            kind in ("gather", "combat"),
        )
    for expression, control_id in (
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
        RESOURCES.set_flag(browser, expression, control_id, False)
    browser.click("assistant.tab.保护助手")
    RESOURCES.set_flag(browser, "draft_efficiency.enabled", "assistant.efficiency.enabled", False)
    browser.click("assistant.tab.过滤助手")
    for code, kind, name in ((2, "gather", CONTRACT.HERB_NAME), (4, "combat", CONTRACT.ENEMY_NAME)):
        activity = C + f".draft_activities.find(row=>row.kind==='{kind}')"
        if not browser.ev(activity + ".name_filter_enabled"):
            browser.click(f"assistant.filters.{code}.enabled")
        RESOURCES.replace_memo(browser, f"assistant.filters.{code}.lines", [name])
        assert browser.ev(activity + ".include_exact_names") == [name]
    browser.click("assistant.tab.技能助手")
    if browser.ev(C + ".draft_attack_skills[0].quick_slot") != 0:
        browser.click("assistant.skill.attack.0.select")
        browser.wait(R + ".ui_trace.nodes.some(n=>n.id==='assistant.skill.attack.0.choice.0'&&n.visible&&n.rect)")
        browser.click("assistant.skill.attack.0.choice.0")
    for index in range(6):
        desired_disabled = index != 0
        if bool(browser.ev(C + f".draft_attack_skills[{index}].disabled")) != desired_disabled:
            browser.click(f"assistant.skill.attack.{index}.toggle")
    # The source UI permits 1–10 s. F1 remains empty for the fallback
    # callback, which consumes this slot timer; 1 s makes the newly assigned
    # real skill eligible at the next normal callback without another DoRun.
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
    master_bools = (
        "saved_auto_team", "saved_auto_open_package", "saved_auto_repair", "saved_auto_identify",
    )
    report = {
        "enabled_activities": [kind for kind in ("gather", "combat")
                               if any(row["kind"] == kind and row["enabled"] for row in activities)]
        + [row["kind"] for row in activities
           if row["enabled"] and row["kind"] not in ("gather", "combat")],
        "filters": {
            kind: next(row["include_exact_names"] for row in activities if row["kind"] == kind)
            for kind in ("gather", "combat")
        },
        "other_masters_disabled": (
            all(not saved[name]["enabled"] for name in master_records)
            and all(not saved[name] for name in master_bools)
            and not saved["saved_auto_mount"] and not saved["saved_efficiency"]["enabled"]
        ),
        "attack_slot_zero_enabled": (
            not saved["saved_attack_skills"][0]["disabled"]
            and saved["saved_attack_skills"][0]["quick_slot"] == 0
        ),
        "attack_slot_zero_interval_ms": saved["saved_attack_skills"][0]["min_interval_ms"],
        "other_attack_and_support_slots_disabled": (
            all(row["disabled"] for row in saved["saved_attack_skills"][1:])
            and all(row["disabled"] for row in saved["saved_support_skills"])
        ),
        "f1_before_fallback": view["hud"]["quick_skill_ids"][0],
        "f1_after_assign": "",
    }
    assert report["enabled_activities"] == ["gather", "combat"], report
    assert report["filters"] == {"gather": [CONTRACT.HERB_NAME], "combat": [CONTRACT.ENEMY_NAME]}, report
    assert report["other_masters_disabled"] and report["attack_slot_zero_enabled"]
    assert report["attack_slot_zero_interval_ms"] == 1000
    assert report["other_attack_and_support_slots_disabled"] and report["f1_before_fallback"] == "", report
    RESOURCES.window(browser, "Assistant", "assistant.close", False)
    return report


class Recorder:
    def __init__(self, browser: GameBrowser, log: Path, player: str):
        self.browser = browser
        self.log = log
        self.player = player
        self.log_offset = log.stat().st_size
        self.partial = ""
        self.action_cursor = browser.ev("JSON.parse(window.xlqy_action_history(0)).latest")
        self.transport_cursor = browser.ev("JSON.parse(window.xlqy_transport_history(0)).latest")
        self.actions: list[dict] = []
        self.warnings: list[dict] = []
        self.raw_log: list[str] = []
        self.fallback_gate: dict = {
            "first_navigation_clock_seconds": None,
            "enemy_hit_seq": None,
            "f1_assignment_clock_seconds": None,
            "second_dorun_running_ms": None,
            "steps": [],
        }

    def drain(self, stage: str) -> None:
        action = self.browser.ev(f"JSON.parse(window.xlqy_action_history({self.action_cursor}))")
        transport = self.browser.ev(f"JSON.parse(window.xlqy_transport_history({self.transport_cursor}))")
        assert action["gap"] is False and transport["gap"] is False, (stage, action, transport)
        self.action_cursor = action["latest"]
        self.transport_cursor = transport["latest"]
        self.actions.extend({**row, "stage": stage} for row in action["events"])
        assert self.log.stat().st_size >= self.log_offset, "server log rotated during one assistant run"
        with self.log.open("rb") as source:
            source.seek(self.log_offset)
            data = source.read()
            self.log_offset = source.tell()
        merged = self.partial + data.decode("utf-8", errors="replace")
        lines = merged.splitlines(keepends=True)
        self.partial = "" if not lines or lines[-1].endswith("\n") else lines.pop()
        for line in lines:
            if CONTRACT.REJECTION not in line or not CONTRACT._has_exact_field(line, "player", self.player):
                continue
            self.raw_log.append(line.rstrip())
            matches = [
                row
                for target in (CONTRACT.HERB_ID, CONTRACT.ENEMY_ID)
                for row in CONTRACT.parse_rejections(line, player=self.player, target=target, stage=stage)
            ]
            assert len(matches) == 1, f"unexpected assistant navigation target: {line}"
            self.warnings.extend(matches)


def refresh_statistics(browser: GameBrowser) -> dict:
    RESOURCES.window(browser, "Assistant", "hud.assistant-toggle")
    browser.click("assistant.tab.助手统计")
    previous = browser.ev(S + ".statistics.sequence")
    browser.click("assistant.statistics.refresh")
    browser.wait(S + f".statistics.sequence>{previous}")
    result = browser.ev(S + ".statistics")
    RESOURCES.window(browser, "Assistant", "assistant.close", False)
    return result


def snapshot(browser: GameBrowser, run_id: int, herb_point: list[int]) -> dict:
    browser.ready()
    statistics = refresh_statistics(browser)
    view = browser.ev(R)
    entities = view["entities"]
    herb = next((row for row in entities if row["id"] == CONTRACT.HERB_ID), None)
    enemy = next((row for row in entities if row["id"] == CONTRACT.ENEMY_ID), None)
    pet = next((row for row in entities if row["kind"] == "pet"), None)
    assert herb is not None and pet is not None, "resource or starter pet not rendered"
    assert [herb["world_x"], herb["world_y"]] == herb_point, herb
    status = view["assistant_status_ui"]
    assert status["run_id"] == run_id
    return {
        "running": status["running"], "run_id": status["run_id"],
        "map_name": view["map_name"], "map_ready": view["map"]["ready"],
        "background_ready": view["map"]["background"]["ready"],
        "player_sprite": view["player"]["sprite_drawn"],
        "actors": view["actor_sprites"], "actor_count": view["actor_count"],
        "unrendered": [row["id"] for row in entities if not row["has_sprite"] or row["rendered_as"] != "sprite"],
        "herb": {"id": herb["id"], "name": herb["name"], "rendered_as": herb["rendered_as"],
                 "hp": herb["hp"], "point": [herb["world_x"], herb["world_y"]]},
        "enemy": ({"id": enemy["id"], "rendered_as": enemy["rendered_as"],
                   "hp": enemy["hp"], "point": [enemy["world_x"], enemy["world_y"]]}
                  if enemy else None),
        "pet_rendered_as": pet["rendered_as"],
        "player_point": source_point(view["player"]["confirmed"]),
        "statistics": {"running_ms": statistics["running_ms"],
                       "gather_attempts": statistics["gather_attempts"]},
        "history_gap": False, "transport_gap": False,
        "target_entity_id": status.get("target_entity_id", ""),
    }


def advance_until(
    browser: GameBrowser, backend: str, recorder: Recorder, stage: str,
    predicate, *, maximum: int = MAX_STEPS,
) -> None:
    # Runtime::tick admits at most one source decision per 1 s boundary, even
    # after a clock jump. Use one second to reach a resource/fallback callback.
    # Finish the monster's delayed basic hit in 100 ms steps before the next
    # assistant callback. The counterattack callback then legitimately emits
    # exactly one second DoRun to the same monster, before its queued skill
    # resolves; split projectile resolution into half-seconds.
    elapsed_ms = 0
    for _ in range(maximum):
        step_ms = (500 if stage == "combat" else 100 if stage == "fallback"
                   and any(row["stage"] == "fallback" for row in recorder.warnings)
                   else 1_000)
        before = browser.ev(R + ".timeline.seconds") if stage == "fallback" else None
        if stage == "fallback" and step_ms == 100:
            first = recorder.fallback_gate["first_navigation_clock_seconds"]
            assert first is not None
            assert before + 0.1 < first + 1.0 - 0.0005, (
                "monster hit did not arrive within the current source callback window",
                recorder.fallback_gate,
            )
        RESOURCES.clock(browser, backend, "advance", step_ms)
        elapsed_ms += step_ms
        recorder.drain(stage)
        if stage == "fallback":
            after = browser.ev(R + ".timeline.seconds")
            warnings = [row for row in recorder.warnings if row["stage"] == "fallback"]
            if warnings and recorder.fallback_gate["first_navigation_clock_seconds"] is None:
                assert warnings[0]["navigation_id"] == 5, warnings
                recorder.fallback_gate["first_navigation_clock_seconds"] = after
            hits = [row for row in recorder.actions if row["stage"] == "fallback"
                    and row["actor_id"] == CONTRACT.ENEMY_ID
                    and row["target_id"] == "entity/player/" + recorder.player
                    and row["kind_code"] in (1, 2) and row["result_code"] in (3, 5)]
            if hits:
                recorder.fallback_gate["enemy_hit_seq"] = hits[0]["seq"]
            authoritative = refresh_statistics(browser)
            recorder.fallback_gate["steps"].append({
                "clock_before_seconds": before,
                "clock_after_seconds": after,
                "advanced_ms": step_ms,
                "assistant_running_ms": authoritative["running_ms"],
                "source_callback_count": authoritative["running_ms"] // 1000,
                "observed_navigation_count": len(recorder.warnings),
                "navigation_ids": [row["navigation_id"] for row in warnings],
                "monster_player_hit_seqs": [row["seq"] for row in hits],
            })
        if stage == "combat":
            retries = [row for row in recorder.warnings if row["stage"] == "combat"]
            assert len(retries) <= 1 and all(
                row["target_id"] == CONTRACT.ENEMY_ID
                and row["reason"] == "navigation-unreachable"
                and row["navigation_id"] == 6
                for row in retries
            ), ("unexpected combat DoRun beyond the source second attempt", recorder.warnings)
            if retries and recorder.fallback_gate["second_dorun_running_ms"] is None:
                recorder.fallback_gate["second_dorun_running_ms"] = refresh_statistics(browser)["running_ms"]
        if predicate(recorder):
            return
    raise AssertionError(f"{stage} evidence did not converge after {elapsed_ms} simulated ms")


def run(browser: GameBrowser, args, report: dict) -> None:
    player_name = RESOURCES.create_character(browser, report["account"])
    report["identity"] = {"player_id": "entity/player/" + player_name}
    initial = browser.ev(R)
    assert initial["map_name"] == GEOMETRY.CITY
    starter = source_point(initial["player"]["confirmed"])
    placement = GEOMETRY.plan(tuple(starter))
    report["placement"] = placement
    stage, herb, near, far, replacement = (
        placement[key] for key in ("stage", "herb", "near_enemy", "far_enemy", "replacement")
    )
    stage = walk_to_stage(browser, stage, herb)
    placement["stage_actual"] = stage
    RESOURCES.clock(browser, args.backend_url, "pause")
    report["clock_paused"] = True
    control(args.backend_url, "resources/showcase", map=GEOMETRY.CITY,
            x=herb[0], y=herb[1], mode="gather", index=0, at_origin="true", full="false")
    wait_actor(browser, CONTRACT.HERB_ID, herb)
    control(args.backend_url, "combat/showcase", map=GEOMETRY.CITY,
            name=CONTRACT.ENEMY_NAME, x=near[0] + 392, y=near[1], count=1, reset="true")
    spawned = wait_actor(browser, CONTRACT.ENEMY_ID, near)
    browser.ready(expect_enemy=True)
    hp_before = spawned["hp"]
    baseline = browser.ev("JSON.parse(window.xlqy_action_history(0)).latest")
    browser.ev("window.xlqy_cmd(" + json.dumps("attacknow " + CONTRACT.ENEMY_ID, ensure_ascii=False) + ");true")
    for _ in range(80):
        RESOURCES.clock(browser, args.backend_url, "advance", 100)
        events = browser.ev(f"JSON.parse(window.xlqy_action_history({baseline}))")
        assert events["gap"] is False
        hit = next((row for row in events["events"] if row["actor_id"] == report["identity"]["player_id"]
                    and row["target_id"] == CONTRACT.ENEMY_ID
                    and row["kind_code"] == 1 and row["result_code"] == 3), None)
        if hit is not None:
            after = wait_actor(browser, CONTRACT.ENEMY_ID)
            report["seed_attack"] = {
                **{key: hit[key] for key in ("actor_id", "target_id", "kind_code", "result_code")},
                "server_authoritative": True, "hp_before": hp_before, "hp_after": after["hp"],
            }
            assert hp_before > after["hp"] > 0, report["seed_attack"]
            break
    else:
        raise AssertionError("ordinary player attack did not seed a nonlethal authoritative hit")
    control(args.backend_url, "combat/relocate", map=GEOMETRY.CITY,
            name=CONTRACT.ENEMY_NAME, index=0, x=far[0], y=far[1])
    wait_actor(browser, CONTRACT.ENEMY_ID, far)
    report["config"] = configure(browser)
    report["herb_point"] = herb
    recorder = Recorder(browser, args.server_log, player_name)
    # Keep partial evidence reachable from the finally report on every gate.
    report["actions"] = recorder.actions
    report["warnings"] = recorder.warnings
    report["navigation_log"] = recorder.raw_log
    report["fallback_gate"] = recorder.fallback_gate
    report["snapshots"] = {"pre": [], "resume": []}
    RESOURCES.start(browser)
    run_id = browser.ev(S + ".run_id")
    assert type(run_id) is int and run_id > 0
    report["run_id"] = run_id

    for wanted in range(1, 5):
        # Relocation is a debug-only staging action while logical time is paused.
        control(args.backend_url, "combat/relocate", map=GEOMETRY.CITY,
                name=CONTRACT.ENEMY_NAME, index=0, x=far[0], y=far[1])
        wait_actor(browser, CONTRACT.ENEMY_ID, far)
        advance_until(browser, args.backend_url, recorder, "pre",
                      lambda rec: len([row for row in rec.warnings if row["stage"] == "pre"]) >= wanted)
        rows = [row for row in recorder.warnings if row["stage"] == "pre"]
        assert len(rows) == wanted and rows[-1]["target_id"] == CONTRACT.HERB_ID, rows
        report["snapshots"]["pre"].append(snapshot(browser, run_id, herb))

    control(args.backend_url, "combat/relocate", map=GEOMETRY.CITY,
            name=CONTRACT.ENEMY_NAME, index=0, x=near[0], y=near[1])
    wait_actor(browser, CONTRACT.ENEMY_ID, near)
    def fallback_ready(rec: Recorder) -> bool:
        hits = [row for row in rec.actions if row["stage"] == "fallback"
                and row["actor_id"] == CONTRACT.ENEMY_ID
                and row["target_id"] == report["identity"]["player_id"]
                and row["result_code"] in (3, 5)]
        warnings = [row for row in rec.warnings if row["stage"] == "fallback"]
        assert len(warnings) <= 1, warnings
        return bool(hits) and len(warnings) == 1
    advance_until(browser, args.backend_url, recorder, "fallback", fallback_ready)
    report["snapshots"]["fallback"] = snapshot(browser, run_id, herb)

    browser.ev("window.xlqy_cmd(" + json.dumps("assignskill " + CONTRACT.SKILL_ID + " 0", ensure_ascii=False) + ");true")
    browser.wait(R + ".hud.quick_skill_ids[0]===" + json.dumps(CONTRACT.SKILL_ID, ensure_ascii=False))
    report["config"]["f1_after_assign"] = browser.ev(R + ".hud.quick_skill_ids[0]")
    report["fallback_gate"]["f1_assignment_clock_seconds"] = browser.ev(R + ".timeline.seconds")
    assert report["fallback_gate"]["f1_assignment_clock_seconds"] < (
        report["fallback_gate"]["first_navigation_clock_seconds"] + 1.0 - 0.0005
    ), "F1 was not assigned before the next source assistant callback"
    assert browser.ev(S + ".run_id") == run_id and browser.ev(S + ".running") is True
    def skill_done(rec: Recorder) -> bool:
        events = [row for row in rec.actions if row["stage"] == "combat"
                  and row["actor_id"] == report["identity"]["player_id"]
                  and row["target_id"] == CONTRACT.ENEMY_ID
                  and row["kind_code"] == 2 and row["skill_id"] == CONTRACT.SKILL_ID]
        return any(row["result_code"] == 1 for row in events) and any(row["result_code"] in (3, 5) for row in events)
    advance_until(browser, args.backend_url, recorder, "combat", skill_done)
    report["snapshots"]["combat"] = snapshot(browser, run_id, herb)

    control(args.backend_url, "combat/showcase", map=GEOMETRY.CITY,
            name="花蝴蝶", x=replacement[0] + 392, y=replacement[1], count=1, reset="true")
    browser.wait("!" + R + ".entities.some(e=>e.id===" + json.dumps(CONTRACT.ENEMY_ID, ensure_ascii=False) + ")")
    wait_actor(browser, CONTRACT.HERB_ID, herb)
    for wanted in range(1, 4):
        advance_until(browser, args.backend_url, recorder, "resume",
                      lambda rec: len([row for row in rec.warnings if row["stage"] == "resume"]) >= wanted)
        rows = [row for row in recorder.warnings if row["stage"] == "resume"]
        assert len(rows) == wanted and rows[-1]["target_id"] == CONTRACT.HERB_ID, rows
        report["snapshots"]["resume"].append(snapshot(browser, run_id, herb))
    before = len(recorder.warnings)
    RESOURCES.clock(browser, args.backend_url, "advance", 1_000)
    recorder.drain("exhausted")
    assert len(recorder.warnings) == before, recorder.warnings[before:]
    report["snapshots"]["exhausted"] = snapshot(browser, run_id, herb)
    (args.out / "assistant-navigation.log").write_text("\n".join(recorder.raw_log) + "\n", encoding="utf-8")
    report["checks"] = CONTRACT.assess(report)


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--url", required=True, help="dedicated Chrome page URL bound to isolated backend")
    parser.add_argument("--backend-url", required=True, help="existing isolated debug-simulation backend")
    parser.add_argument("--server-log", type=Path, required=True, help="live isolated server stderr/log file")
    parser.add_argument("--server-binary", type=Path, required=True, help="release binary serving that isolated port")
    parser.add_argument("--work-dir", type=Path, required=True, help="new task-specific Pwright state directory")
    parser.add_argument("--out", type=Path, required=True, help="new evidence directory")
    args = parser.parse_args()
    RESOURCES.validate_urls(args.url, args.backend_url)
    for name in ("server_log", "server_binary", "work_dir", "out"):
        setattr(args, name, getattr(args, name).resolve())
    assert args.server_log.is_file() and args.server_binary.is_file()
    assert not args.work_dir.exists() and not args.out.exists(), "preserve previous browser evidence"
    assert SOURCE_FILE.is_file() and sha256(SOURCE_FILE) == CONTRACT.SOURCE_SHA256
    args.work_dir.mkdir(parents=True)
    args.out.mkdir(parents=True)
    report = {
        "status": "running", "browser_e2e": False,
        "scope": "source-shared-m-AttackCount-gather-combat-resume",
        "account": "sc" + uuid.uuid4().hex[:8],
        "source_sha256": sha256(SOURCE_FILE),
        "server_binary_sha256": sha256(args.server_binary),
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
                report["failure_render"] = browser.ev(R)
                browser.pw("screenshot", "--filename", str(args.out / "failure.png"))
            except Exception as diagnostic_error:  # noqa: BLE001
                report["diagnostic_error"] = repr(diagnostic_error)
        raise
    finally:
        if report["status"] == "running":
            report.update(status="aborted", browser_e2e=False,
                          error="runner interrupted before contract assessment")
        if opened:
            try:
                RESOURCES.stop(browser)
            except Exception as cleanup_error:  # noqa: BLE001
                report["cleanup_error"] = repr(cleanup_error)
            try:
                browser.pw("close")
            except Exception as close_error:  # noqa: BLE001
                report["close_error"] = repr(close_error)
        if report.get("clock_paused"):
            try:
                control(args.backend_url, "resume")
            except Exception as clock_error:  # noqa: BLE001
                report["clock_cleanup_error"] = repr(clock_error)
        if any(name in report for name in ("cleanup_error", "close_error", "clock_cleanup_error")):
            report.update(status="failed", browser_e2e=False)
        write_report(args.out / "report.json", report)
        print(json.dumps({"status": report["status"], "out": str(args.out)}), flush=True)
    if report["status"] != "passed":
        raise RuntimeError("shared-counter E2E cleanup failed; inspect report.json")


if __name__ == "__main__":
    main()
