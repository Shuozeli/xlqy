"""Six source actors by three resource actions and all eight directions."""

from __future__ import annotations

import argparse
import hashlib
import json
import subprocess
from pathlib import Path
from urllib.parse import parse_qs, urlencode, urlsplit
from urllib.request import Request, urlopen

from gameplay_browser import GameBrowser, static_asset_base
from gameplay_browser.driver import E2E_CHROME  # noqa: E402

PASSWORD = "resource-actor-dir-password"
MAP = "天乾"
R = "JSON.parse(window.xlqy_render())"
VARIANTS = (
    ("warrior-male", "showcase-warrior-male-acct", "资源武男"),
    ("warrior-female", "showcase-warrior-female-acct", "资源武女"),
    ("taoist-male", "showcase-taoist-male-acct", "资源道男"),
    ("taoist-female", "showcase-taoist-female-acct", "资源道女"),
    ("scholar-male", "showcase-scholar-male-acct", "资源儒男"),
    ("scholar-female", "showcase-scholar-female-acct", "资源儒女"),
)
MODES = {
    "dig": {"skill": "生活/挖矿", "action": "采矿"},
    "gather": {"skill": "生活/采集", "action": "采集"},
    "peel": {"skill": "生活/剥取", "action": "采集"},
}
DIRECTIONS = (
    (0, "南", 0, 32),
    (1, "西南", -64, 32),
    (2, "西", -64, 0),
    (3, "西北", -64, -32),
    (4, "北", 0, -32),
    (5, "东北", 64, -32),
    (6, "东", 64, 0),
    (7, "东南", 64, 32),
)


def sha256(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def build_url(
    base_url: str,
    backend_url: str,
    ws_url: str,
    account: str,
    character: str,
) -> str:
    return base_url.rstrip("/") + "/?" + urlencode(
        {
            "asset-base": static_asset_base(backend_url),
            "account": account,
            "password": PASSWORD,
            "char": character,
            "debug-simulation": "1",
            "ws-url": ws_url,
            "server-http-base": backend_url.rstrip("/"),
        }
    )


def post(url: str) -> int:
    with urlopen(Request(url, method="POST"), timeout=30) as response:
        response.read()
        return response.status


def settle(browser: GameBrowser) -> None:
    browser.ev("new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(()=>r(true))))")


def client_pause(browser: GameBrowser) -> None:
    browser.ev("window.xlqy_time('pause',0);true")
    browser.wait(R + ".timeline.paused===true")


def clock_advance(browser: GameBrowser, backend_url: str, milliseconds: int) -> None:
    before = browser.ev(R + ".timeline.seconds")
    browser.ev("window.xlqy_time('advance',0);true")
    assert (
        post(backend_url.rstrip("/") + f"/debug/simulation/advance/{milliseconds}")
        == 204
    )
    browser.ev(f"window.xlqy_time('advance',{milliseconds});true")
    expected = before + milliseconds / 1000
    browser.wait(f"Math.abs({R}.timeline.seconds-{expected})<0.0005")
    settle(browser)


def target_id(mode: str) -> str:
    return f"entity/npc-spawn/debug-resource-showcase/{mode}/000"


def arrange(
    browser: GameBrowser,
    backend_url: str,
    mode: str,
    direction: tuple[int, str, int, int],
    fixture_resets: list[dict],
) -> dict:
    direction_id, _, dx, dy = direction
    x, y = browser.ev(R + ".player.confirmed")
    clear_url = backend_url.rstrip("/") + "/debug/simulation/resources/clear?" + urlencode(
        {"map": MAP}
    )
    assert post(clear_url) == 204
    browser.wait(
        "!" + R + ".entities.some(e=>e.id.startsWith('entity/npc-spawn/debug-resource-showcase/'))"
    )
    fixture_resets.append(
        {
            "variant": browser.ev(R + ".player.frame_url").split("/player/")[1].split("?")[0],
            "mode": mode,
            "direction": direction_id,
            "confirmed_absent": True,
        }
    )
    url = backend_url.rstrip("/") + "/debug/simulation/resources/showcase?" + urlencode(
        {
            "map": MAP,
            "x": round(x),
            "y": round(y),
            "mode": mode,
            "index": 0,
            "direction": direction_id,
            "full": "false",
        }
    )
    assert post(url) == 204
    identifier = target_id(mode)
    browser.wait(
        "(()=>{const e="
        + R
        + ".entities.find(e=>e.id==="
        + json.dumps(identifier)
        + ");return e?.screen_x==="
        + str(dx)
        + "&&e?.screen_y==="
        + str(dy)
        + "&&e?.has_sprite&&e?.rendered_as==='sprite'&&Boolean(e?.frame_url);})()"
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


def click_resource(
    browser: GameBrowser,
    mode: str,
    target: dict,
    variant: str,
    direction: int,
    actions: list[dict],
) -> None:
    # Aim at the body: KmObj::PtInObj's box is m_Y-80..m_Y with strict bounds
    # (object_selection.rs), so the feet row itself can fall through to the ground.
    x, y = canvas_point(browser, 400 + target["screen_x"], 300 + target["screen_y"] - 24)
    browser.pw("hover-at", str(x), str(y))
    settle(browser)
    browser.pw("click-at", str(x), str(y), "--button", "left")
    settle(browser)
    actions.append(
        {
            "driver": "pwright-cdp",
            "kind": "resource-pointer",
            "variant": variant,
            "mode": mode,
            "direction": direction,
            "point": [x, y],
        }
    )


def inventory_counts(view: dict) -> dict[str, int]:
    counts: dict[str, int] = {}
    for item in (view.get("inventory_state") or {}).get("bag") or []:
        counts[item["name"]] = counts.get(item["name"], 0) + item["quantity"]
    return counts


def direction_from_url(frame_url: str) -> int:
    parts = urlsplit("http://" + frame_url)
    query = parse_qs(parts.query)
    if "d" in query:
        return int(query["d"][0])
    # Generated player frames are plain paths now:
    # generated/player/<archetype>/<appearance>/<direction>/<frame>/<a>/<b>.png
    return int(parts.path.split("/")[-4])


def reward_matches(row: dict) -> bool:
    action = row["terminal_action"]
    before = row["inventory_before"]
    after = row["inventory_after"]
    if action["result_code"] == 4:
        return before == after and not action.get("item_name")
    if action["result_code"] != 3:
        return False
    item = action["item_name"]
    return after.get(item, 0) - before.get(item, 0) == action["quantity"]


def assess(evidence: dict) -> dict[str, bool]:
    rows = evidence["observations"]
    combinations = {
        (row["variant"], row["mode"], row["direction"]) for row in rows
    }
    checks = {
        "all_144_combinations": len(rows) == 144 and len(combinations) == 144,
        "six_actors_three_modes_eight_directions": all(
            sum(
                row["variant"] == variant
                and row["mode"] == mode
                and row["direction"] == direction
                for row in rows
            )
            == 1
            for variant, _, _ in VARIANTS
            for mode in MODES
            for direction, _, _, _ in DIRECTIONS
        ),
        "target_vectors_match_source_directions": all(
            row["target"]["screen_x"] == row["expected_vector"][0]
            and row["target"]["screen_y"] == row["expected_vector"][1]
            for row in rows
        ),
        "player_direction_and_frame_url_match": all(
            row["player_direction"] == row["direction"]
            and row["frame_direction"] == row["direction"]
            for row in rows
        ),
        "source_actions_and_read_bars": all(
            row["preparing"]["skill_id"] == MODES[row["mode"]]["skill"]
            and row["preparing"]["actor_action"] == MODES[row["mode"]]["action"]
            and row["preparing"]["duration_ms"] == 5000
            and 0 < row["mid_fraction"] < 1
            and isinstance(row["action_frame"], int)
            for row in rows
        ),
        "all_actor_and_target_assets_loaded": all(
            row["player_sprite_drawn"]
            and row["target"]["has_sprite"]
            and row["target"]["rendered_as"] == "sprite"
            and row["asset_gate"]["failed"] == 0
            and row["asset_gate"]["loading"] == 0
            and row["asset_gate"]["not_loaded"] == 0
            for row in rows
        ),
        "all_rewards_reconcile": all(reward_matches(row) for row in rows),
        "all_actions_retire_cleanly": all(
            row["cast_after"] is None
            and row["player_after"]["action_phase"] != "resource-loop"
            for row in rows
        ),
        "distinct_actor_assets": len(
            {row["actor_asset"] for row in rows if row["direction"] == 0 and row["mode"] == "dig"}
        )
        == 6,
        "real_pointer_for_every_combination": len(evidence["actions"]) == 144
        and all(
            action["driver"] == "pwright-cdp"
            and action["kind"] == "resource-pointer"
            for action in evidence["actions"]
        ),
        "isolated_fixture_for_every_combination": len(evidence["fixture_resets"])
        == 144
        and all(reset["confirmed_absent"] for reset in evidence["fixture_resets"]),
    }
    if not all(checks.values()):
        raise AssertionError(checks)
    return checks


def target_projection(target: dict) -> dict:
    return {
        "id": target["id"],
        "name": target["name"],
        "screen_x": target["screen_x"],
        "screen_y": target["screen_y"],
        "has_sprite": target["has_sprite"],
        "rendered_as": target["rendered_as"],
        "frame_url": target["frame_url"],
    }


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
    assert not options.out.exists(), "preserve prior actor-direction evidence"
    options.work_dir.mkdir(parents=True)
    options.out.mkdir(parents=True)

    subprocess.run([E2E_CHROME, "start"], check=True, capture_output=True, text=True)
    chrome = subprocess.run(
        [E2E_CHROME, "status"], check=True, capture_output=True, text=True
    ).stdout.strip()
    browser = GameBrowser(options.work_dir)
    evidence: dict[str, object] = {
        "status": "running",
        "scenario": "six-actors-three-resources-eight-directions",
        "chrome": chrome,
        "actions": [],
        "fixture_resets": [],
        "observations": [],
        "screenshots": [],
    }
    opened = False
    try:
        assert post(options.backend_url.rstrip("/") + "/debug/simulation/pause") == 204
        for variant, account, character in VARIANTS:
            if opened:
                browser.pw("close")
                opened = False
            assert post(
                options.backend_url.rstrip("/")
                + "/debug/simulation/resources/showcase?"
                + urlencode(
                    {
                        "map": MAP,
                        "x": 1878,
                        "y": 892,
                        "mode": "dig",
                        "index": 0,
                        "direction": 0,
                        "full": "false",
                    }
                )
            ) == 204
            browser.pw(
                "open",
                build_url(options.base_url, options.backend_url, options.ws_url, account, character),
            )
            opened = True
            browser.wait("window.xlqy_ready===true&&document.visibilityState==='visible'")
            browser.wait(
                "(()=>{const s=JSON.parse(window.xlqy_session_state()),r="
                + R
                + ";return s.screen==='Game'&&s.account==="
                + json.dumps(account)
                + "&&r.hud?.name==="
                + json.dumps(character, ensure_ascii=False)
                + "&&r.player.sprite_drawn;})()"
            )
            browser.ready()
            browser.ev("window.xlqy_debug?.(true);true")
            client_pause(browser)

            for mode, contract in MODES.items():
                for direction in DIRECTIONS:
                    direction_id, direction_label, dx, dy = direction
                    target = arrange(
                        browser,
                        options.backend_url,
                        mode,
                        direction,
                        evidence["fixture_resets"],
                    )
                    before = browser.ev(R)
                    inventory_before = inventory_counts(before)
                    sequence_before = before["last_action_seq"]
                    click_resource(
                        browser,
                        mode,
                        target,
                        variant,
                        direction_id,
                        evidence["actions"],
                    )
                    browser.wait(
                        "(()=>{const r="
                        + R
                        + ";return r.last_action_seq>"
                        + str(sequence_before)
                        + "&&r.last_action?.reason==='preparing'"
                        "&&r.cast_preparation?.skill_id==="
                        + json.dumps(contract["skill"], ensure_ascii=False)
                        + "&&r.cast_preparation?.actor_action==="
                        + json.dumps(contract["action"], ensure_ascii=False)
                        + "&&r.player.direction==="
                        + str(direction_id)
                        + ";})()"
                    )
                    preparing = browser.ev(R + ".cast_preparation")
                    preparing_sequence = browser.ev(R + ".last_action_seq")
                    clock_advance(browser, options.backend_url, 1600)
                    mid = browser.ev(
                        "(()=>{const r="
                        + R
                        + ";return {fraction:r.cast_preparation?.fraction,"
                        "frame:r.player.action_frame,url:r.player.frame_url,"
                        "direction:r.player.direction,sprite:r.player.sprite_drawn,"
                        "actors:r.actor_sprites};})()"
                    )
                    if direction_id == 0:
                        screenshot = options.out / f"{variant}-{mode}.png"
                        browser.pw("screenshot", "--filename", str(screenshot))
                        evidence["screenshots"].append(
                            {"file": screenshot.name, "sha256": sha256(screenshot)}
                        )
                    clock_advance(browser, options.backend_url, 3400)
                    browser.wait(
                        "(()=>{const r="
                        + R
                        + ";return r.last_action_seq>"
                        + str(preparing_sequence)
                        + "&&[3,4].includes(r.last_action?.result_code)"
                        "&&r.cast_preparation===null;})()"
                    )
                    terminal_action = browser.ev(R + ".last_action")
                    if terminal_action["result_code"] == 3:
                        item_name = terminal_action["item_name"]
                        expected_quantity = inventory_before.get(item_name, 0) + terminal_action[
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
                    after = browser.ev(R)
                    row = {
                        "variant": variant,
                        "character": character,
                        "mode": mode,
                        "direction": direction_id,
                        "direction_label": direction_label,
                        "expected_vector": [dx, dy],
                        "target": target_projection(target),
                        "preparing": preparing,
                        "mid_fraction": mid["fraction"],
                        "action_frame": mid["frame"],
                        "actor_asset": mid["url"].split("?")[0],
                        "player_direction": mid["direction"],
                        "frame_direction": direction_from_url(mid["url"]),
                        "player_sprite_drawn": mid["sprite"],
                        "asset_gate": mid["actors"],
                        "terminal_action": terminal_action,
                        "inventory_before": inventory_before,
                        "inventory_after": inventory_counts(after),
                        "cast_after": after["cast_preparation"],
                        "player_after": after["player"],
                    }
                    assert reward_matches(row), row
                    evidence["observations"].append(row)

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
                {
                    "status": evidence["status"],
                    "observations": len(evidence["observations"]),
                },
                ensure_ascii=False,
            )
        )


if __name__ == "__main__":
    main()
