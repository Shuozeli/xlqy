"""Dig, gather and peel movement interruption plus reward integrity proof."""

from __future__ import annotations

import argparse
import hashlib
import json
import subprocess
from pathlib import Path
from urllib.parse import urlencode
from urllib.request import Request, urlopen

from gameplay_browser import GameBrowser, static_asset_base
from gameplay_browser.driver import E2E_CHROME  # noqa: E402

ACCOUNT = "showcase-warrior-male-acct"
PASSWORD = "resource-interruption-password"
CHARACTER = "资源武男"
MAP = "天乾"
R = "JSON.parse(window.xlqy_render())"
MODES = (
    {"id": "dig", "title": "挖矿", "skill": "生活/挖矿", "action": "采矿"},
    {"id": "gather", "title": "摘取", "skill": "生活/采集", "action": "采集"},
    {"id": "peel", "title": "剥取", "skill": "生活/剥取", "action": "采集"},
)


def sha256(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def build_url(base_url: str, backend_url: str, ws_url: str) -> str:
    return base_url.rstrip("/") + "/?" + urlencode(
        {
            "asset-base": static_asset_base(backend_url),
            "account": ACCOUNT,
            "password": PASSWORD,
            "char": CHARACTER,
            "debug-simulation": "1",
            "ws-url": ws_url,
            "server-http-base": backend_url.rstrip("/"),
        }
    )


def request(url: str, method: str = "POST") -> int:
    with urlopen(Request(url, method=method), timeout=30) as response:
        response.read()
        return response.status


def settle(browser: GameBrowser) -> None:
    browser.ev("new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(()=>r(true))))")


def clock_pause(browser: GameBrowser, backend_url: str) -> None:
    assert request(backend_url.rstrip("/") + "/debug/simulation/pause") == 204
    browser.ev("window.xlqy_time('pause',0);true")
    browser.wait(R + ".timeline.paused===true")


def clock_advance(browser: GameBrowser, backend_url: str, milliseconds: int) -> None:
    before = browser.ev(R + ".timeline.seconds")
    browser.ev("window.xlqy_time('advance',0);true")
    assert (
        request(
            backend_url.rstrip("/") + f"/debug/simulation/advance/{milliseconds}"
        )
        == 204
    )
    browser.ev(f"window.xlqy_time('advance',{milliseconds});true")
    expected = before + milliseconds / 1000
    browser.wait(f"Math.abs({R}.timeline.seconds-{expected})<0.0005")
    settle(browser)


def finish_interrupting_walk(browser: GameBrowser, backend_url: str) -> None:
    """Let the interrupting ground walk arrive on the paused clock.

    One large debug-clock jump reaches the walker as a single frame, and the
    route frame carries at most five 40 ms source ticks per frame (the
    suspended-tab cap in route_frame.rs). A walk longer than five ticks (the
    gather case: 32 units at speed 4) therefore stops mid-route until more
    frames run, so advance in source ticks until the walker stands.
    """
    for _ in range(100):
        if not browser.ev("JSON.parse(window.xlqy_render()).player.moving"):
            return
        clock_advance(browser, backend_url, 40)
    browser.wait("!" + R + ".player.moving")


CAMERA_SETTLED = (
    "(()=>{const c=" + R + ".camera;"
    "return Math.abs(c.x-c.player_x)<=10&&Math.abs(c.y-c.player_y)<=5;})()"
)


def settle_camera(browser: GameBrowser, backend_url: str) -> None:
    """Advance the paused clock in source ticks until MoveMap rests."""
    for _ in range(150):
        if browser.ev(CAMERA_SETTLED):
            return
        clock_advance(browser, backend_url, 40)


def inventory_counts(view: dict) -> dict[str, int]:
    inventory = view.get("inventory_state") or view.get("inventory") or view
    counts: dict[str, int] = {}
    for item in inventory.get("bag") or []:
        counts[item["name"]] = counts.get(item["name"], 0) + item["quantity"]
    return counts


def target_id(mode: str) -> str:
    return f"entity/npc-spawn/debug-resource-showcase/{mode}/000"


def arrange(browser: GameBrowser, backend_url: str, mode: str) -> dict:
    x, y = browser.ev(R + ".player.confirmed")
    url = backend_url.rstrip("/") + "/debug/simulation/resources/showcase?" + urlencode(
        {
            "map": MAP,
            "x": round(x),
            "y": round(y),
            "mode": mode,
            "index": 0,
            "direction": 6,
            "full": "false",
        }
    )
    assert request(url) == 204
    identifier = target_id(mode)
    # Since 06f3af28c the smooth-scroll camera steps on the same source game
    # ticks as the hero (KmGame::Activate), not on wall time, so on the
    # paused clock it only settles while game time advances.
    settle_camera(browser, backend_url)
    # The node stands one source cell east of the actor (direction 6). The
    # screen offset is judged against the camera, not the actor. Since the
    # zoom camera-follow fix (design decision 39) the view rides with the
    # walking hero, so after the interrupting walk it rests on the actor; the
    # 10x5 bound is the source MoveMap dead zone, which now only applies to a
    # non-walk displacement and is in source-plane pixels (camera.rs).
    browser.wait(
        "(()=>{const r="
        + R
        + ",e=r.entities.find(e=>e.id==="
        + json.dumps(identifier)
        + "),p=r.player.confirmed,c=r.camera;"
        "return e?.world_x===p[0]+64&&e?.world_y===p[1]"
        "&&Math.abs(c.x-c.player_x)<=10&&Math.abs(c.y-c.player_y)<=5"
        "&&Math.abs(e.screen_x-(e.world_x-c.x)*c.world_zoom)<1"
        "&&Math.abs(e.screen_y-(e.world_y-c.y)*c.world_zoom)<1&&e?.has_sprite"
        "&&e?.rendered_as==='sprite'&&Boolean(e?.frame_url);})()"
    )
    return browser.ev(
        R + ".entities.find(e=>e.id===" + json.dumps(identifier) + ")"
    )


def canvas_point(browser: GameBrowser, logical_x: int, logical_y: int) -> tuple[int, int]:
    return tuple(
        browser.ev(
            "(()=>{const c=document.querySelector('#game').getBoundingClientRect(),"
            "s=Math.min(c.width/800,c.height/600);return ["
            f"Math.round(c.left+(c.width-800*s)/2+{logical_x}*s),"
            f"Math.round(c.top+(c.height-600*s)/2+{logical_y}*s)];}})()"
        )
    )


def click_resource(browser: GameBrowser, mode: str, actions: list[dict]) -> None:
    identifier = target_id(mode)
    # Aim at the body: KmObj::PtInObj's box is m_Y-80..m_Y with strict bounds
    # (object_selection.rs), so the feet row itself can fall through to the ground.
    logical = browser.ev(
        "(()=>{const e="
        + R
        + ".entities.find(e=>e.id==="
        + json.dumps(identifier)
        + ");if(!e)throw Error('missing resource target');return [400+e.screen_x,300+e.screen_y-24];})()"
    )
    x, y = canvas_point(browser, logical[0], logical[1])
    browser.activate()
    browser.pw("hover-at", str(x), str(y))
    settle(browser)
    browser.pw("click-at", str(x), str(y), "--button", "left")
    settle(browser)
    actions.append(
        {
            "driver": "pwright-cdp",
            "kind": "resource-pointer",
            "mode": mode,
            "target": identifier,
            "point": [x, y],
        }
    )


def click_ground_to_interrupt(browser: GameBrowser, mode: str, actions: list[dict]) -> None:
    x, y = canvas_point(browser, 400, 332)
    browser.activate()
    browser.pw("hover-at", str(x), str(y))
    settle(browser)
    browser.pw("click-at", str(x), str(y), "--button", "left")
    settle(browser)
    actions.append(
        {
            "driver": "pwright-cdp",
            "kind": "map-ground-pointer",
            "mode": mode,
            "point": [x, y],
        }
    )


def sprite_gate(view: dict) -> dict:
    gate = {
        "player": view["player"]["sprite_drawn"],
        "map": view["map"]["ready"],
        "map_failed": view["map"]["textures"]["failed"],
        "actors": view["actor_sprites"],
        "unavailable": [
            {"id": entity["id"], "name": entity["name"]}
            for entity in view["entities"]
            if not entity["has_sprite"] or entity["rendered_as"] != "sprite"
        ],
    }
    assert gate["player"] and gate["map"] and gate["map_failed"] == 0, gate
    assert gate["actors"]["failed"] == 0 and not gate["unavailable"], gate
    return gate


def reward_catalogue(root: Path) -> dict[str, list[str]]:
    gathering = json.loads((root / "data/gathering/catalogue.json").read_text())
    peeling = json.loads((root / "data/gathering/peeling.json").read_text())
    categories = {row["id"]: row for row in gathering["categories"]}
    tables = {
        "dig": categories["dig"]["tables"][0],
        "gather": categories["gather"]["tables"][0],
        "peel": peeling["category"]["tables"][0],
    }
    return {
        mode: [row["name"] for row in table["entries"] if not row.get("is_level")]
        for mode, table in tables.items()
    }


def reward_matches(case: dict) -> bool:
    completed = case["completion"]["last_action"]
    before = case["completion"]["inventory_before"]
    after = case["completion"]["inventory_after"]
    if completed["result_code"] == 4:
        return before == after and not completed.get("item_name")
    if completed["result_code"] != 3:
        return False
    item = completed["item_name"]
    quantity = completed["quantity"]
    return (
        item in case["expected_rewards"]
        and after.get(item, 0) - before.get(item, 0) == quantity
    )


def assess(evidence: dict) -> dict[str, bool]:
    cases = {row["mode"]: row for row in evidence["cases"]}
    actions = evidence["actions"]
    expected_modes = {row["id"] for row in MODES}
    checks = {
        "all_three_resource_modes": set(cases) == expected_modes,
        "source_actor_actions": all(
            row["id"] in cases
            and cases[row["id"]]["interruption"]["preparing"]["cast"]["skill_id"]
            == row["skill"]
            and cases[row["id"]]["interruption"]["preparing"]["cast"][
                "actor_action"
            ]
            == row["action"]
            for row in MODES
        ),
        "movement_interrupts_all_modes": all(
            case["interruption"]["interrupted"]["last_action"]["result_code"] == 2
            and case["interruption"]["interrupted"]["last_action"]["reason"]
            == "interrupted-by-movement"
            for case in cases.values()
        ),
        "interruption_clears_pose_and_bar": all(
            case["interruption"]["after_deadline"]["cast"] is None
            and case["interruption"]["after_deadline"]["player"]["action_phase"]
            != "resource-loop"
            for case in cases.values()
        ),
        "interruption_awards_nothing": all(
            case["interruption"]["inventory_before"]
            == case["interruption"]["after_deadline"]["inventory"]
            for case in cases.values()
        ),
        "completion_uses_five_second_source_bar": all(
            case["completion"]["preparing"]["duration_ms"] == 5000
            and case["completion"]["mid_fraction"] > 0
            and case["completion"]["mid_fraction"] < 1
            for case in cases.values()
        ),
        "completion_reward_matches_backpack": all(
            reward_matches(case) for case in cases.values()
        ),
        "completion_clears_pose_and_bar": all(
            case["completion"]["cast_after"] is None
            and case["completion"]["player_after"]["action_phase"] != "resource-loop"
            for case in cases.values()
        ),
        "real_pointer_only": len(actions) == 9
        and all(row.get("driver") == "pwright-cdp" for row in actions)
        and all(
            sum(row.get("mode") == mode and row.get("kind") == "resource-pointer" for row in actions)
            == 2
            and sum(
                row.get("mode") == mode and row.get("kind") == "map-ground-pointer"
                for row in actions
            )
            == 1
            for mode in expected_modes
        ),
        "assets_healthy": len(evidence["sprite_gates"]) == 6
        and all(
            gate["player"]
            and gate["map"]
            and gate["map_failed"] == 0
            and gate["actors"]["failed"] == 0
            and not gate["unavailable"]
            for gate in evidence["sprite_gates"]
        ),
    }
    if not all(checks.values()):
        raise AssertionError(checks)
    return checks


def snapshot(browser: GameBrowser) -> dict:
    return browser.ev(
        "(()=>{const r="
        + R
        + ";return {player:r.player,cast:r.cast_preparation,last_action:r.last_action,"
        "last_action_seq:r.last_action_seq,inventory:r.inventory_state};})()"
    )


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
    assert not options.work_dir.exists(), "preserve prior Pwright state"
    assert not options.out.exists(), "preserve prior resource-interruption evidence"
    options.work_dir.mkdir(parents=True)
    options.out.mkdir(parents=True)

    subprocess.run([E2E_CHROME, "start"], check=True, capture_output=True, text=True)
    chrome = subprocess.run(
        [E2E_CHROME, "status"], check=True, capture_output=True, text=True
    ).stdout.strip()
    browser = GameBrowser(options.work_dir)
    repo_root = Path(__file__).resolve().parents[2]
    rewards = reward_catalogue(repo_root)
    evidence: dict[str, object] = {
        "status": "running",
        "scenario": "resource-movement-interruption-and-rewards",
        "chrome": chrome,
        "actions": [],
        "cases": [],
        "sprite_gates": [],
    }
    opened = False
    try:
        url = build_url(options.base_url, options.backend_url, options.ws_url)
        assert request(
            options.backend_url.rstrip("/")
            + "/debug/simulation/resources/showcase?"
            + urlencode(
                {
                    "map": MAP,
                    "x": 1878,
                    "y": 892,
                    "mode": "dig",
                    "index": 0,
                    "direction": 6,
                    "full": "false",
                }
            )
        ) == 204
        browser.pw("open", url)
        opened = True
        browser.wait("window.xlqy_ready===true&&document.visibilityState==='visible'")
        browser.wait(
            "(()=>{const s=JSON.parse(window.xlqy_session_state()),r="
            + R
            + ";return s.screen==='Game'&&s.account==="
            + json.dumps(ACCOUNT)
            + "&&r.hud?.name==="
            + json.dumps(CHARACTER, ensure_ascii=False)
            + "&&r.map_name==="
            + json.dumps(MAP, ensure_ascii=False)
            + "&&r.player.sprite_drawn;})()"
        )
        browser.ready()
        evidence["websocket_preflight"] = browser.websocket_preflight()
        browser.ev("window.xlqy_debug?.(true);true")
        clock_pause(browser, options.backend_url)

        for mode in MODES:
            case = {
                "mode": mode["id"],
                "title": mode["title"],
                "expected_rewards": rewards[mode["id"]],
            }

            # Arrange/Act: start the source action, then interrupt by real map input.
            target = arrange(browser, options.backend_url, mode["id"])
            evidence["sprite_gates"].append(sprite_gate(browser.ev(R)))
            before = snapshot(browser)
            inventory_before = inventory_counts(before)
            click_resource(browser, mode["id"], evidence["actions"])
            browser.wait(
                "(()=>{const r="
                + R
                + ";return r.last_action_seq>"
                + str(before["last_action_seq"])
                + "&&r.last_action?.reason==='preparing'&&r.cast_preparation?.skill_id==="
                + json.dumps(mode["skill"], ensure_ascii=False)
                + "&&r.cast_preparation?.actor_action==="
                + json.dumps(mode["action"], ensure_ascii=False)
                + ";})()"
            )
            preparing = snapshot(browser)
            click_ground_to_interrupt(browser, mode["id"], evidence["actions"])
            browser.wait(
                "(()=>{const r="
                + R
                + ";return r.last_action_seq>"
                + str(preparing["last_action_seq"])
                + "&&r.last_action?.reason==='interrupted-by-movement'"
                "&&r.cast_preparation===null;})()"
            )
            interrupted = snapshot(browser)
            clock_advance(browser, options.backend_url, 6000)
            finish_interrupting_walk(browser, options.backend_url)
            after_deadline = snapshot(browser)
            assert inventory_counts(after_deadline) == inventory_before
            case["interruption"] = {
                "target": target,
                "inventory_before": inventory_before,
                "preparing": {
                    "cast": preparing["cast"],
                    "player": preparing["player"],
                    "last_action": preparing["last_action"],
                },
                "interrupted": interrupted,
                "after_deadline": {
                    "cast": after_deadline["cast"],
                    "player": after_deadline["player"],
                    "last_action": after_deadline["last_action"],
                    "inventory": inventory_counts(after_deadline),
                },
            }

            # Arrange/Act: repeat without interruption and reconcile the reward.
            target = arrange(browser, options.backend_url, mode["id"])
            evidence["sprite_gates"].append(sprite_gate(browser.ev(R)))
            before = snapshot(browser)
            completion_inventory_before = inventory_counts(before)
            click_resource(browser, mode["id"], evidence["actions"])
            browser.wait(
                R
                + ".last_action_seq>"
                + str(before["last_action_seq"])
                + "&&"
                + R
                + ".last_action?.reason==='preparing'"
            )
            preparing_cast = browser.ev(R + ".cast_preparation")
            clock_advance(browser, options.backend_url, 1800)
            mid_fraction = browser.ev(R + ".cast_preparation.fraction")
            screenshot = options.out / f"{mode['id']}-preparing.png"
            browser.pw("screenshot", "--filename", str(screenshot))
            clock_advance(browser, options.backend_url, 3200)
            browser.wait(
                "(()=>{const r="
                + R
                + ";return r.last_action_seq>"
                + str(before["last_action_seq"] + 1)
                + "&&[3,4].includes(r.last_action?.result_code)"
                "&&r.cast_preparation===null;})()"
            )
            terminal_action = browser.ev(R + ".last_action")
            if terminal_action["result_code"] == 3:
                item_name = terminal_action["item_name"]
                expected_quantity = completion_inventory_before.get(item_name, 0) + terminal_action[
                    "quantity"
                ]
                browser.wait(
                    "(()=>{const r="
                    + R
                    + ";return r.inventory_state.bag.filter(i=>i.name==="
                    + json.dumps(item_name, ensure_ascii=False)
                    + ").reduce((n,i)=>n+i.quantity,0)>="
                    + str(expected_quantity)
                    + ";})()"
                )
            completed = snapshot(browser)
            case["completion"] = {
                "target": target,
                "preparing": preparing_cast,
                "mid_fraction": mid_fraction,
                "last_action": completed["last_action"],
                "inventory_before": completion_inventory_before,
                "inventory_after": inventory_counts(completed),
                "cast_after": completed["cast"],
                "player_after": completed["player"],
                "screenshot": {"file": screenshot.name, "sha256": sha256(screenshot)},
            }
            assert reward_matches(case), case
            evidence["cases"].append(case)

        checks = assess(evidence)
        evidence.update(status="passed", passed=True, checks=checks)
    except Exception as error:
        evidence.update(status="failed", passed=False, error=str(error))
        try:
            evidence["failure"] = {
                "render": browser.ev(R),
                "ui": browser.ev("JSON.parse(window.xlqy_ui_state())"),
            }
            failure = options.out / "failure.png"
            browser.pw("screenshot", "--filename", str(failure))
            evidence["failure_screenshot"] = {
                "file": failure.name,
                "sha256": sha256(failure),
            }
        except Exception:  # noqa: BLE001, S110 - retain the primary failure
            pass
        raise
    finally:
        (options.out / "report.json").write_text(
            json.dumps(evidence, ensure_ascii=False, indent=2) + "\n"
        )
        if opened:
            try:
                browser.pw("close")
            except Exception:  # noqa: BLE001, S110 - retain the primary result
                pass
        print(
            json.dumps(
                {"status": evidence["status"], "cases": len(evidence["cases"])},
                ensure_ascii=False,
            )
        )


if __name__ == "__main__":
    main()
