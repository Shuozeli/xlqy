"""All 86 source dig, gather and peel rows through Pwright and FlatBuffers."""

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
from gameplay_browser.resource_aim import body_point  # noqa: E402

ACCOUNT = "showcase-warrior-male-acct"
PASSWORD = "resource-catalogue-password"
CHARACTER = "资源武男"
MAP = "天乾"
R = "JSON.parse(window.xlqy_render())"
MODE_CONTRACTS = {
    "dig": {"skill": "生活/挖矿", "action": "采矿", "interaction": "dig"},
    "gather": {"skill": "生活/采集", "action": "采集", "interaction": "gather"},
    "peel": {"skill": "生活/剥取", "action": "采集", "interaction": "item"},
}
EXPECTED_COUNTS = {"dig": 18, "gather": 23, "peel": 45}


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


def post(url: str) -> int:
    with urlopen(Request(url, method="POST"), timeout=30) as response:
        response.read()
        return response.status


def settle(browser: GameBrowser) -> None:
    browser.ev("new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(()=>r(true))))")


def clock_pause(browser: GameBrowser, backend_url: str) -> None:
    assert post(backend_url.rstrip("/") + "/debug/simulation/pause") == 204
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


def catalogue(root: Path) -> dict[str, list[dict]]:
    gathering = json.loads((root / "data/gathering/catalogue.json").read_text())
    peeling = json.loads((root / "data/gathering/peeling.json").read_text())
    categories = {row["id"]: row["tables"] for row in gathering["categories"]}
    # data/gathering/herb_additions.json (9fb043cd7) adds the orphan herbs to
    # the 六级/七级药草 tables, and 3.0 the ore a vein is named after, so they
    # are valid rewards of those nodes too.
    additions = json.loads((root / "data/gathering/herb_additions.json").read_text())
    for table in categories["gather"] + categories["dig"]:
        for row in additions["additions"]:
            if row["table"] == table["name"]:
                table["entries"].append({"name": row["item"], "value": row["value"]})
    rows = {
        "dig": categories["dig"],
        "gather": categories["gather"],
        "peel": peeling["category"]["tables"],
    }
    assert {mode: len(values) for mode, values in rows.items()} == EXPECTED_COUNTS
    return rows


def rewards(table: dict) -> list[str]:
    return [entry["name"] for entry in table["entries"] if not entry.get("is_level")]


def inventory_counts(view: dict) -> dict[str, int]:
    inventory = view.get("inventory_state") or view.get("inventory") or view
    counts: dict[str, int] = {}
    for item in inventory.get("bag") or []:
        counts[item["name"]] = counts.get(item["name"], 0) + item["quantity"]
    return counts


def target_id(mode: str, index: int) -> str:
    return f"entity/npc-spawn/debug-resource-showcase/{mode}/{index:03}"


def arrange(
    browser: GameBrowser,
    backend_url: str,
    mode: str,
    index: int,
    expected_name: str,
) -> dict:
    x, y = browser.ev(R + ".player.confirmed")
    url = backend_url.rstrip("/") + "/debug/simulation/resources/showcase?" + urlencode(
        {
            "map": MAP,
            "x": round(x),
            "y": round(y),
            "mode": mode,
            "index": index,
            "direction": 6,
            "full": "false",
        }
    )
    assert post(url) == 204
    identifier = target_id(mode, index)
    browser.wait(
        "(()=>{const e="
        + R
        + ".entities.find(e=>e.id==="
        + json.dumps(identifier)
        + ");return e?.name==="
        + json.dumps(expected_name, ensure_ascii=False)
        + "&&e?.screen_x===64&&e?.screen_y===0&&e?.has_sprite"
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


def click_resource(
    browser: GameBrowser,
    mode: str,
    index: int,
    actions: list[dict],
) -> None:
    identifier = target_id(mode, index)
    target = browser.ev(R + ".entities.find(e=>e.id===" + json.dumps(identifier) + ")")
    x, y = canvas_point(browser, *body_point(target))
    browser.pw("hover-at", str(x), str(y))
    settle(browser)
    browser.pw("click-at", str(x), str(y), "--button", "left")
    settle(browser)
    actions.append(
        {
            "driver": "pwright-cdp",
            "kind": "resource-pointer",
            "mode": mode,
            "index": index,
            "target": identifier,
            "point": [x, y],
        }
    )


def reward_matches(row: dict) -> bool:
    action = row["terminal_action"]
    before = row["inventory_before"]
    after = row["inventory_after"]
    if action["result_code"] == 4:
        return before == after and not action.get("item_name")
    if action["result_code"] != 3:
        return False
    item = action["item_name"]
    return (
        item in row["expected_rewards"]
        and after.get(item, 0) - before.get(item, 0) == action["quantity"]
    )


def assess(evidence: dict) -> dict[str, bool]:
    rows = evidence["resources"]
    counts = {
        mode: sum(row["mode"] == mode for row in rows) for mode in EXPECTED_COUNTS
    }
    checks = {
        "all_86_source_rows": len(rows) == 86 and counts == EXPECTED_COUNTS,
        "unique_source_names_per_mode": all(
            len({row["name"] for row in rows if row["mode"] == mode}) == expected
            for mode, expected in EXPECTED_COUNTS.items()
        ),
        "all_original_sprites_loaded": all(
            row["target"]["has_sprite"]
            and row["target"]["rendered_as"] == "sprite"
            and row["target"]["frame_url"]
            and row["asset_gate"]["failed"] == 0
            and row["asset_gate"]["loading"] == 0
            and row["asset_gate"]["not_loaded"] == 0
            for row in rows
        ),
        "typed_interactions_match": all(
            (
                row["target"]["kind"] == "corpse"
                and row["target"]["interaction"]
                in {"passive_attack", "active_attack"}
            )
            if row["mode"] == "peel"
            else row["target"]["interaction"]
            == MODE_CONTRACTS[row["mode"]]["interaction"]
            for row in rows
        ),
        "all_five_second_source_actions": all(
            row["preparing"]["skill_id"] == MODE_CONTRACTS[row["mode"]]["skill"]
            and row["preparing"]["actor_action"]
            == MODE_CONTRACTS[row["mode"]]["action"]
            and row["preparing"]["duration_ms"] == 5000
            and 0 < row["mid_fraction"] < 1
            for row in rows
        ),
        "all_terminal_results_and_rewards_reconcile": all(
            row["terminal_action"]["result_code"] in {3, 4}
            and reward_matches(row)
            for row in rows
        ),
        "all_actions_retire_cleanly": all(
            row["cast_after"] is None
            and row["player_after"]["action_phase"] != "resource-loop"
            for row in rows
        ),
        "at_least_one_reward_per_mode": all(
            any(
                row["mode"] == mode and row["terminal_action"]["result_code"] == 3
                for row in rows
            )
            for mode in EXPECTED_COUNTS
        ),
        "real_pointer_for_every_row": len(evidence["actions"]) == 86
        and all(
            action["driver"] == "pwright-cdp"
            and action["kind"] == "resource-pointer"
            for action in evidence["actions"]
        ),
    }
    if not all(checks.values()):
        raise AssertionError(checks)
    return checks


def target_projection(entity: dict) -> dict:
    return {
        "id": entity["id"],
        "name": entity["name"],
        "kind": entity["kind"],
        "interaction": entity["interaction"],
        "screen_x": entity["screen_x"],
        "screen_y": entity["screen_y"],
        "has_sprite": entity["has_sprite"],
        "rendered_as": entity["rendered_as"],
        "frame_url": entity["frame_url"],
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
    assert not options.out.exists(), "preserve prior resource catalogue evidence"
    options.work_dir.mkdir(parents=True)
    options.out.mkdir(parents=True)

    subprocess.run([E2E_CHROME, "start"], check=True, capture_output=True, text=True)
    chrome = subprocess.run(
        [E2E_CHROME, "status"], check=True, capture_output=True, text=True
    ).stdout.strip()
    browser = GameBrowser(options.work_dir)
    rows = catalogue(Path(__file__).resolve().parents[2])
    evidence: dict[str, object] = {
        "status": "running",
        "scenario": "all-source-resource-catalogue-pwright-flatbuffers",
        "chrome": chrome,
        "actions": [],
        "resources": [],
        "screenshots": [],
    }
    opened = False
    try:
        first = rows["dig"][0]
        browser.pw("open", build_url(options.base_url, options.backend_url, options.ws_url))
        opened = True
        browser.wait("window.xlqy_ready===true&&document.visibilityState==='visible'")
        browser.wait(
            "(()=>{const s=JSON.parse(window.xlqy_session_state()),r="
            + R
            + ";return s.screen==='Game'&&s.account==="
            + json.dumps(ACCOUNT)
            + "&&r.hud?.name==="
            + json.dumps(CHARACTER, ensure_ascii=False)
            + ";})()"
        )
        # A map is populated when the first player enters it
        # (World::ensure_map_populated), which would drop a resource that was
        # arranged before that.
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
                    "direction": 6,
                    "full": "false",
                }
            )
        ) == 204
        browser.wait(
            R
            + ".entities.some(e=>e.name==="
            + json.dumps(first["name"], ensure_ascii=False)
            + ")"
        )
        browser.ready()
        evidence["websocket_preflight"] = browser.websocket_preflight()
        browser.ev("window.xlqy_debug?.(true);true")
        clock_pause(browser, options.backend_url)

        for mode, tables in rows.items():
            contract = MODE_CONTRACTS[mode]
            for index, table in enumerate(tables):
                target = arrange(
                    browser,
                    options.backend_url,
                    mode,
                    index,
                    table["name"],
                )
                before = browser.ev(R)
                inventory_before = inventory_counts(before)
                sequence_before = before["last_action_seq"]
                click_resource(browser, mode, index, evidence["actions"])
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
                    + ";})()"
                )
                preparing = browser.ev(R + ".cast_preparation")
                preparing_sequence = browser.ev(R + ".last_action_seq")
                clock_advance(browser, options.backend_url, 1800)
                mid = browser.ev(
                    "(()=>{const r="
                    + R
                    + ";return {fraction:r.cast_preparation?.fraction,frame:r.player.action_frame};})()"
                )
                if index in {0, len(tables) - 1}:
                    screenshot = options.out / f"{mode}-{index:03}.png"
                    browser.pw("screenshot", "--filename", str(screenshot))
                    evidence["screenshots"].append(
                        {"file": screenshot.name, "sha256": sha256(screenshot)}
                    )
                clock_advance(browser, options.backend_url, 3200)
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
                result = {
                    "mode": mode,
                    "index": index,
                    "name": table["name"],
                    "required_level": table["required_level"],
                    "expected_rewards": rewards(table),
                    "target": target_projection(target),
                    "asset_gate": after["actor_sprites"],
                    "preparing": preparing,
                    "mid_fraction": mid["fraction"],
                    "mid_action_frame": mid["frame"],
                    "terminal_action": terminal_action,
                    "inventory_before": inventory_before,
                    "inventory_after": inventory_counts(after),
                    "cast_after": after["cast_preparation"],
                    "player_after": after["player"],
                }
                assert reward_matches(result), result
                evidence["resources"].append(result)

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
                    "resources": len(evidence["resources"]),
                    "actions": len(evidence["actions"]),
                },
                ensure_ascii=False,
            )
        )


if __name__ == "__main__":
    main()
