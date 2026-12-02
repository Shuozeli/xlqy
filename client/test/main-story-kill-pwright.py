"""Prove one complete main-story kill/drop/turn-in slice through Pwright."""

from __future__ import annotations

import argparse
import hashlib
import importlib.util
import json
import subprocess
from pathlib import Path
from urllib.parse import urlencode

from gameplay_browser import GameBrowser, static_asset_base
from gameplay_browser.driver import E2E_CHROME  # noqa: E402

DAILY_PATH = Path(__file__).with_name("daily-loop-first-pwright.py")
DAILY_SPEC = importlib.util.spec_from_file_location("daily_loop_pwright", DAILY_PATH)
assert DAILY_SPEC is not None and DAILY_SPEC.loader is not None
DAILY = importlib.util.module_from_spec(DAILY_SPEC)
DAILY_SPEC.loader.exec_module(DAILY)

ACCOUNT = "main-story-immortal-account"
PASSWORD = "dev"
CHARACTER = "主线仙甲"
TASK = "收服花魔"
NEXT_TASK = "月光宝盒"
MAP = "仙霞岭"
R = "JSON.parse(window.xlqy_render())"
DROP_POLICIES = {
    "粉红色花粉": {"enemy": "三叶花魔", "denominator": 1, "max_attempts": 1},
    # Original TaskItem.txt row 31: 食人花 drops 三叶圣食 at 1/3.  A main-story
    # browser test must therefore keep playing the source loop rather than
    # treating one legitimate miss as a product failure.
    "三叶圣食": {"enemy": "食人花", "denominator": 3, "max_attempts": 48},
}


def sha256(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def dump(path: Path, value: object) -> None:
    path.write_text(
        json.dumps(value, ensure_ascii=False, indent=2) + "\n", encoding="utf-8"
    )


def build_url(base_url: str, ws_url: str, backend_url: str) -> str:
    return base_url.rstrip("/") + "/?" + urlencode(
        {
            "asset-base": static_asset_base(backend_url),
            "account": ACCOUNT,
            "password": PASSWORD,
            "char": CHARACTER,
            "profession": "2",
            "debug-simulation": "1",
            "ws-url": ws_url,
            "server-http-base": backend_url.rstrip("/"),
        }
    )


def render(browser: GameBrowser) -> dict:
    return browser.ev(R)


def task(view: dict, title: str) -> dict | None:
    return next((row for row in view.get("tasks", []) if row["title"] == title), None)


def item_quantity(view: dict, name: str) -> int:
    return sum(
        item["quantity"]
        for item in view["inventory_state"]["bag"]
        if item["name"] == name
    )


def snapshot(browser: GameBrowser) -> dict:
    view = render(browser)
    return {
        "map": view["map"]["name"],
        "player": view["player"]["confirmed"],
        "actor_sprites": view["actor_sprites"],
        "failed_textures": view["map"]["textures"]["failed"],
        "task": task(view, TASK),
        "next_task": task(view, NEXT_TASK),
        "items": {
            name: item_quantity(view, name)
            for name in ("粉红色花粉", "三叶圣食")
        },
    }


def wait_task(browser: GameBrowser, title: str, status: str, step: int | None) -> None:
    step_check = "true" if step is None else f"t.step_index==={step}"
    browser.wait(
        "(()=>{const t="
        + R
        + ".tasks.find(t=>t.title==="
        + json.dumps(title, ensure_ascii=False)
        + ");return t?.status==="
        + json.dumps(status, ensure_ascii=False)
        + "&&"
        + step_check
        + ";})()"
    )


def screenshot(browser: GameBrowser, path: Path) -> str:
    browser.activate()
    browser.pw("screenshot", "--filename", str(path))
    return sha256(path)


def pickup_task_item(
    browser: GameBrowser,
    backend_url: str,
    name: str,
    action_baseline: int,
) -> dict:
    browser.wait(
        "(()=>{const e="
        + R
        + ".entities.find(e=>(e.kind==='item'||e.kind==='floor_item')&&e.name==="
        + json.dumps(name, ensure_ascii=False)
        + ");return e?.rendered_as==='sprite'&&e.id;})()"
    )
    floor_item = browser.ev(
        "(()=>{return "
        + R
        + ".entities.find(e=>(e.kind==='item'||e.kind==='floor_item')&&e.name==="
        + json.dumps(name, ensure_ascii=False)
        + ");})()"
    )
    before = item_quantity(render(browser), name)
    browser.ev(
        "new Promise(resolve=>{window.xlqy_cmd("
        + json.dumps("clickid " + floor_item["id"], ensure_ascii=False)
        + ");requestAnimationFrame(()=>requestAnimationFrame(()=>resolve(true)));})"
    )
    DAILY.advance(browser, backend_url, 2_000)
    browser.wait(
        "(()=>{const r="
        + R
        + ",t=r.tasks.find(t=>t.title==="
        + json.dumps(TASK, ensure_ascii=False)
        + ");return t?.objectives.some(o=>o.kind==='item'&&o.target==="
        + json.dumps(name, ensure_ascii=False)
        + "&&o.progress===1)&&r.inventory_state.bag.some(i=>i.name==="
        + json.dumps(name, ensure_ascii=False)
        + "&&i.quantity>="
        + str(before + 1)
        + ");})()"
    )
    history = browser.ev(
        "JSON.parse(window.xlqy_action_history(" + str(action_baseline) + "))"
    )
    accepted = next(
        (
            event
            for event in history["events"]
            if event["kind"] == "pickup"
            and event["target_id"] == floor_item["id"]
            and event["result"] == "accepted"
        ),
        None,
    )
    assert accepted is not None, history
    return {
        "driver": "typed-client-clickid",
        "item": name,
        "floor_item": floor_item,
        "before": before,
        "after": item_quantity(render(browser), name),
        "accepted": accepted,
        "latest": history["latest"],
    }


def floor_item(browser: GameBrowser, name: str) -> dict | None:
    return browser.ev(
        "(()=>"
        "{return "
        + R
        + ".entities.find(e=>(e.kind==='item'||e.kind==='floor_item')&&e.name==="
        + json.dumps(name, ensure_ascii=False)
        + ")??null;})()"
    )


def kill_until_task_drop(
    browser: GameBrowser,
    backend_url: str,
    latest: int,
    item_name: str,
) -> tuple[int, list[dict], int]:
    policy = DROP_POLICIES[item_name]
    combat: list[dict] = []
    for attempt in range(1, policy["max_attempts"] + 1):
        browser.activate()
        DAILY.prepare_target_showcase(
            backend_url,
            policy["enemy"],
            MAP,
            1,
            render(browser)["player"]["confirmed"],
        )
        latest, _, action = DAILY.kill_target_once(
            browser, backend_url, latest, policy["enemy"], MAP, 0
        )
        action.update(
            drop_item=item_name,
            drop_denominator=policy["denominator"],
            drop_attempt=attempt,
        )
        combat.append(action)
        dropped = floor_item(browser, item_name)
        if dropped is not None:
            # Item visuals stream on demand (22dd8fa1c non-blocking web
            # loading): the drop is a placeholder dot until its icon decodes.
            browser.wait(
                "(()=>{const e="
                + R
                + ".entities.find(e=>(e.kind==='item'||e.kind==='floor_item')&&e.name==="
                + json.dumps(item_name, ensure_ascii=False)
                + ");return e?.rendered_as==='sprite';})()"
            )
            dropped = floor_item(browser, item_name)
            assert dropped is not None and dropped["rendered_as"] == "sprite", dropped
            return latest, combat, attempt
    raise AssertionError(
        {
            "item": item_name,
            "enemy": policy["enemy"],
            "source_denominator": policy["denominator"],
            "attempts": policy["max_attempts"],
            "last_action": render(browser).get("last_action"),
        }
    )


def talk_and_complete(
    browser: GameBrowser, backend_url: str, actions: list[dict]
) -> dict:
    browser.activate()
    view = render(browser)
    npc = browser.ev(
        "(()=>{const e="
        + R
        + ".entities.find(e=>e.kind==='npc'&&e.name==='苦道人');"
        "if(!e)throw Error('苦道人 is not visible');return e;})()"
    )
    player = view["player"]["confirmed"]
    assert DAILY.inside_npc_talk_range(player, npc), (player, npc)
    baseline = browser.ev("JSON.parse(window.xlqy_action_history(0)).latest")
    browser.ev(
        "new Promise(resolve=>{window.xlqy_cmd("
        + json.dumps("talknow " + npc["id"], ensure_ascii=False)
        + ");requestAnimationFrame(()=>requestAnimationFrame(()=>resolve(true)));})"
    )
    browser.wait(
        "(()=>JSON.parse(window.xlqy_action_history("
        + str(baseline)
        + ")).events.some(e=>e.kind==='interact'&&e.target_id==="
        + json.dumps(npc["id"], ensure_ascii=False)
        + "&&e.result==='accepted'))()"
    )
    accepted = next(
        event
        for event in browser.ev(
            "JSON.parse(window.xlqy_action_history(" + str(baseline) + ")).events"
        )
        if event["kind"] == "interact"
        and event["target_id"] == npc["id"]
        and event["result"] == "accepted"
    )
    for _ in range(20):
        if render(browser).get("dialogue"):
            break
        DAILY.advance(browser, backend_url, 250)
    browser.wait(R + ".dialogue?.requires_response===true")
    opened = render(browser)["dialogue"]
    DAILY.complete_dialogue(browser, actions)
    return {
        "driver": "typed-client-talknow",
        "target_id": npc["id"],
        "strict_source_range": True,
        "accepted": accepted,
        "opened": {
            "interaction_id": opened["interaction_id"],
            "node_id": opened["node_id"],
            "speaker": opened["speaker"],
            "text": opened["text"],
        },
    }


def assess(evidence: dict) -> dict[str, bool]:
    combat = evidence["combat"]
    drop_trials = evidence["drop_trials"]
    checks = {
        "initial_source_step": evidence["initial"]["task"].get("step_index") == 0,
        "source_production_kills": len(combat) >= 2
        and all(
            row["source_hit_box_approach"]
            and row["accepted"]
            and row["killed_seq"] > row["accepted_seq"]
            for row in combat
        )
        and combat[0]["drop_item"] == "粉红色花粉"
        and all(row["drop_item"] == "三叶圣食" for row in combat[1:]),
        "source_drop_probabilities_observed": drop_trials["粉红色花粉"] == 1
        and 1
        <= drop_trials["三叶圣食"]
        <= DROP_POLICIES["三叶圣食"]["max_attempts"]
        and len(combat) == 1 + drop_trials["三叶圣食"],
        "two_authoritative_pickups": len(evidence["pickups"]) == 2
        and all(row["after"] == row["before"] + 1 for row in evidence["pickups"]),
        "pink_pollen_consumed": evidence["after_pollen_turn_in"]["items"]["粉红色花粉"]
        == 0,
        "sacred_food_consumed": evidence["final"]["items"]["三叶圣食"] == 0,
        "source_steps_advanced": evidence["after_pollen_turn_in"]["task"].get(
            "step_index"
        )
        == 1
        and evidence["before_food_combat"]["task"].get("step_index") == 2,
        "story_task_completed": evidence["final"]["task"]["status"] == "已完成",
        "next_story_task_active": evidence["final"]["next_task"]["status"] == "进行中"
        and evidence["final"]["next_task"].get("step_index") == 0,
        "real_pointer_dialogue": len(evidence["dialogue_actions"]) >= 3
        and all(row["driver"] == "real-pointer" for row in evidence["dialogue_actions"]),
        "three_authoritative_talks": len(evidence["npc_talks"]) == 3
        and all(
            row["strict_source_range"] and row["accepted"]["result"] == "accepted"
            for row in evidence["npc_talks"]
        )
        and [row["opened"]["speaker"] for row in evidence["npc_talks"]]
        == ["苦道人", "主角", "苦道人"],
        "render_gates_healthy": all(
            gate["actor_sprites"]["failed"] == 0 and gate["failed_textures"] == 0
            for gate in evidence["gates"]
        ),
    }
    if not all(checks.values()):
        raise AssertionError(checks)
    return checks


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--base-url", required=True)
    parser.add_argument("--backend-url", required=True)
    parser.add_argument("--ws-url", required=True)
    parser.add_argument("--work-dir", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    options = parser.parse_args()
    options.work_dir = options.work_dir.resolve()
    options.out = options.out.resolve()
    assert not options.work_dir.exists() and not options.out.exists()
    options.work_dir.mkdir(parents=True)
    options.out.mkdir(parents=True)
    url = build_url(options.base_url, options.ws_url, options.backend_url)
    subprocess.run([E2E_CHROME, "start"], check=True, capture_output=True, text=True)
    chrome = subprocess.run(
        [E2E_CHROME, "status"], check=True, capture_output=True, text=True
    ).stdout.strip()
    browser = GameBrowser(options.work_dir)
    report: dict[str, object] = {
        "status": "running",
        "scenario": "main-story-subdue-flower-pwright",
        "url": url,
        "backend_url": options.backend_url,
        "chrome": chrome,
    }
    actions: list[dict] = []
    evidence: dict[str, object] = {
        "dialogue_actions": actions,
        "npc_talks": [],
        "combat": [],
        "pickups": [],
        "drop_trials": {},
        "gates": [],
        "screenshots": {},
    }
    try:
        browser.pw("open", url)
        browser.wait(
            "(()=>{const s=JSON.parse(window.xlqy_session_state()),r="
            + R
            + ";return s.screen==='Game'&&r.hud?.name==='主线仙甲';})()"
        )
        browser.ready()
        report["websocket"] = browser.websocket_preflight()
        assert DAILY.post(options.backend_url.rstrip("/") + "/debug/simulation/pause") == 204
        browser.ev("window.xlqy_time('pause');true")
        initial = snapshot(browser)
        assert initial["map"] == MAP and initial["task"]["status"] == "进行中", initial
        evidence["initial"] = initial
        evidence["gates"].append(initial)
        latest = browser.ev("JSON.parse(window.xlqy_action_history(0)).latest")
        evidence["screenshots"]["initial"] = screenshot(
            browser, options.out / "01-subdue-flower-active.png"
        )

        for index, (enemy_name, item_name) in enumerate(
            (("三叶花魔", "粉红色花粉"), ("食人花", "三叶圣食"))
        ):
            assert DROP_POLICIES[item_name]["enemy"] == enemy_name
            if index == 1:
                evidence["before_food_combat"] = snapshot(browser)
            latest, combat, attempts = kill_until_task_drop(
                browser, options.backend_url, latest, item_name
            )
            evidence["combat"].extend(combat)
            evidence["drop_trials"][item_name] = attempts
            pickup = pickup_task_item(browser, options.backend_url, item_name, latest)
            latest = pickup["latest"]
            evidence["pickups"].append(pickup)
            evidence["screenshots"][item_name] = screenshot(
                browser, options.out / f"0{index + 2}-{item_name}-ready.png"
            )
            evidence["npc_talks"].append(
                talk_and_complete(browser, options.backend_url, actions)
            )
            if index == 0:
                wait_task(browser, TASK, "进行中", 1)
                evidence["after_pollen_turn_in"] = snapshot(browser)
                DAILY.advance(browser, options.backend_url, 250)
                evidence["npc_talks"].append(
                    talk_and_complete(browser, options.backend_url, actions)
                )
                wait_task(browser, TASK, "进行中", 2)
                evidence["before_food_combat"] = snapshot(browser)
            else:
                wait_task(browser, TASK, "已完成", None)
                wait_task(browser, NEXT_TASK, "进行中", 0)

        final = snapshot(browser)
        evidence["final"] = final
        evidence["gates"].append(final)
        evidence["screenshots"]["final"] = screenshot(
            browser, options.out / "04-subdue-flower-completed.png"
        )
        report.update(status="passed", passed=True, checks=assess(evidence), evidence=evidence)
    except Exception as error:
        report.update(status="failed", passed=False, error=repr(error), evidence=evidence)
        try:
            report["failure_context"] = {
                "session": browser.ev("JSON.parse(window.xlqy_session_state())"),
                "snapshot": snapshot(browser),
                "last_action": render(browser).get("last_action"),
                "action_history": browser.ev(
                    "JSON.parse(window.xlqy_action_history(0))"
                ),
            }
            browser.pw("screenshot", "--filename", str(options.out / "failure.png"))
        except RuntimeError as diagnostic_error:
            report["diagnostic_error"] = repr(diagnostic_error)
        raise
    finally:
        dump(options.out / "report.json", report)
        try:
            browser.pw("close")
        except RuntimeError as cleanup_error:
            report.update(status="failed", passed=False, cleanup_error=repr(cleanup_error))
            dump(options.out / "report.json", report)


if __name__ == "__main__":
    main()
