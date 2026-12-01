"""Current-source browser proof for the original Assistant pickup ladder."""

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
ITEMS = {
    "铁矿石": {"quantity": 2, "icon": "item-visual/128a83047b4c68d9"},
    "孔雀石": {"quantity": 3, "icon": "item-visual/48cb5ded8b6f56bf"},
}


def dump(path: Path, value: object) -> None:
    path.write_text(
        json.dumps(value, ensure_ascii=False, indent=2) + "\n", encoding="utf-8"
    )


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


def create_character(browser: GameBrowser, account: str) -> str:
    name = "Art" + account[-7:]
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
    for character in name:
        browser.pw("press", character)
    browser.click("session.character-create.confirm")
    browser.wait("JSON.parse(window.xlqy_session_state()).screen==='Game'")
    browser.ready()
    return name


def set_flag(browser: GameBrowser, expression: str, control: str, enabled: bool) -> None:
    if bool(browser.ev(C + "." + expression)) != enabled:
        browser.click(control)


def configure_pickup(
    browser: GameBrowser, *, filter_enabled: bool, lines: list[str]
) -> dict:
    window(browser, "Assistant", "hud.assistant-toggle")
    browser.click("assistant.tab.基本设置")
    activities = {row["kind"]: row for row in browser.ev(C + ".draft_activities")}
    for code, kind in enumerate(("pickup", "skin", "gather", "mine", "combat")):
        if bool(activities[kind]["enabled"]) != (kind == "pickup"):
            browser.click(f"assistant.activity.{code}.toggle")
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
        set_flag(browser, expression, control, False)
    browser.click("assistant.tab.保护助手")
    set_flag(browser, "draft_efficiency.enabled", "assistant.efficiency.enabled", False)
    browser.click("assistant.tab.过滤助手")
    browser.click("assistant.filters.0.lines")
    browser.pw("press", "Meta+a")
    browser.pw("press", "Backspace")
    for index, line in enumerate(lines):
        if index:
            browser.pw("press", "Enter")
        browser.pw("type", line)
    pickup = next(
        row for row in browser.ev(C + ".draft_activities") if row["kind"] == "pickup"
    )
    if bool(pickup["name_filter_enabled"]) != filter_enabled:
        browser.click("assistant.filters.0.enabled")
    browser.click("assistant.save")
    browser.wait("!" + C + ".dirty&&!" + C + ".saving")
    saved = next(
        row for row in browser.ev(C + ".saved_activities") if row["kind"] == "pickup"
    )
    assert saved["enabled"] is True, saved
    assert saved["name_filter_enabled"] is filter_enabled, saved
    assert saved["include_exact_names"] == lines, saved
    window(browser, "Assistant", "assistant.close", False)
    return saved


def post_fixture(
    backend: str, player: str, batch: int, *, corner: bool = False
) -> dict:
    query = urlencode(
        {"player": player, "batch": batch, "corner": str(corner).lower()}
    )
    with urlopen(
        Request(
            backend + "/debug/simulation/pickup/showcase?" + query, method="POST"
        ),
        timeout=30,
    ) as response:
        if response.status != 204:
            raise ValueError(f"pickup fixture returned HTTP {response.status}")
        return {"status": response.status, "content_type": response.headers.get("Content-Type")}


def quantities(browser: GameBrowser) -> dict[str, int]:
    return browser.ev(
        "(()=>{const bag="
        + R
        + ".inventory_state.bag;return Object.fromEntries("
        + json.dumps(list(ITEMS), ensure_ascii=False)
        + ".map(name=>[name,bag.filter(i=>i.name===name).reduce((n,i)=>n+i.quantity,0)]));})()"
    )


def start(browser: GameBrowser) -> None:
    window(browser, "Assistant", "hud.assistant-toggle")
    browser.click("assistant.start")
    browser.wait(R + ".assistant_status_ui.running")
    window(browser, "Assistant", "assistant.close", False)


def stop(browser: GameBrowser) -> None:
    if not browser.ev(R + ".assistant_status_ui.running"):
        return
    window(browser, "Assistant", "hud.assistant-toggle")
    browser.click("assistant.stop")
    browser.wait("!" + R + ".assistant_status_ui.running")
    window(browser, "Assistant", "assistant.close", False)


def assert_loaded_inventory_icons(browser: GameBrowser, names: set[str]) -> dict:
    if not names:
        return {}
    window(browser, "Inventory", "hud.action.inventory")
    result = {}
    for name in sorted(names):
        item = browser.ev(
            R
            + ".inventory_state.bag.find(i=>i.name==="
            + json.dumps(name, ensure_ascii=False)
            + ")"
        )
        assert item and item["icon"] == ITEMS[name]["icon"], item
        node = f"inventory.bag.{item['index']}.icon"
        browser.wait(
            "(()=>{const n="
            + R
            + ".ui_trace.nodes.find(n=>n.id==="
            + json.dumps(node)
            + ");return n?.components?.image_asset_state==='Loaded';})()"
        )
        result[name] = {"index": item["index"], "icon": item["icon"], "state": "Loaded"}
    return result


def run_scenario(
    browser: GameBrowser,
    backend: str,
    output: Path,
    player: str,
    *,
    label: str,
    batch: int,
    filter_enabled: bool,
    lines: list[str],
    expected: set[str],
    corner: bool = False,
) -> dict:
    scenario_dir = output / label
    scenario_dir.mkdir()

    # Arrange: use visible UI for the complete saved pickup policy, then let the
    # debug route add only ordinary source-backed floor items near this player.
    saved = configure_pickup(browser, filter_enabled=filter_enabled, lines=lines)
    before_quantity = quantities(browser)
    before_position = browser.ev(R + ".player.confirmed")
    action_baseline = browser.ev("JSON.parse(window.xlqy_action_history(0))")
    motion_baseline = browser.ev("JSON.parse(window.xlqy_transport_history(0))")
    fixture = post_fixture(backend, player, batch, corner=corner)
    prefix = f"debug-pickup/{player}/{batch}/"
    browser.wait(
        "(()=>{const r="
        + R
        + ",p="
        + json.dumps(prefix)
        + ";const rows=r.entities.filter(e=>e.id.startsWith(p));return rows.length===2"
        "&&rows.every(e=>e.rendered_as==='sprite'&&e.item_icon&&e.frame_url)"
        "&&r.actor_sprites.failed===0;})()"
    )
    ground = browser.ev(
        R
        + ".entities.filter(e=>e.id.startsWith("
        + json.dumps(prefix)
        + ")).map(e=>({id:e.id,name:e.name,item_icon:e.item_icon,x:e.authoritative_world_x,y:e.authoritative_world_y,rendered_as:e.rendered_as,frame_url:e.frame_url}))"
    )
    assert {row["name"] for row in ground} == set(ITEMS), ground
    for row in ground:
        assert row["item_icon"] == ITEMS[row["name"]]["icon"], row
    browser.pw("screenshot", "--filename", str(scenario_dir / "01-ground.png"))

    # Act: run the production Assistant. A mismatch case intentionally observes
    # several admitted one-second callbacks rather than waiting for a pickup.
    start(browser)
    if expected:
        condition = "&&".join(
            f"({quantities_expression(name)})>={before_quantity[name] + ITEMS[name]['quantity']}"
            for name in sorted(expected)
        )
        browser.wait(condition)
    else:
        browser.ev("new Promise(resolve=>setTimeout(()=>resolve(true),3600))")
    stop(browser)

    # Assert: accepted pickup receipts, exact ore deltas, source filter result,
    # and (for the corner) a player motion plan before the accepted pickup.
    after_quantity = quantities(browser)
    after_position = browser.ev(R + ".player.confirmed")
    action_history = browser.ev(
        f"JSON.parse(window.xlqy_action_history({action_baseline['latest']}))"
    )
    motion_history = browser.ev(
        f"JSON.parse(window.xlqy_transport_history({motion_baseline['latest']}))"
    )
    dump(
        scenario_dir / "raw-history.json",
        {
            "action_baseline": action_baseline,
            "action_history": action_history,
            "motion_baseline": motion_baseline,
            "motion_history": motion_history,
            "before_position": before_position,
            "after_position": after_position,
        },
    )
    assert not action_history["gap"] and not motion_history["gap"]
    pickups = [
        event
        for event in action_history["events"]
        if event.get("kind") == "pickup"
        and event.get("target_id", "").startswith(prefix)
        and event.get("result") == "accepted"
    ]
    assert [event["item_name"] for event in pickups] == [
        name for name in ITEMS if name in expected
    ], pickups
    deltas = {
        name: after_quantity[name] - before_quantity[name] for name in ITEMS
    }
    assert deltas == {
        name: ITEMS[name]["quantity"] if name in expected else 0 for name in ITEMS
    }, deltas
    movement = []
    if corner:
        pickup_index = next(
            index
            for index, event in enumerate(motion_history["events"])
            if event.get("event") == "action"
            and event.get("kind") == "pickup"
            and event.get("target_id", "").startswith(prefix)
        )
        movement = [
            event
            for event in motion_history["events"][:pickup_index]
            if event.get("id") == "entity/player/" + player
            and event.get("event") in ("motion_plan", "motion_stopped")
        ]
        assert any(event["event"] == "motion_plan" for event in movement), movement
        assert any(event["event"] == "motion_stopped" for event in movement), movement
        assert before_position != after_position, (before_position, after_position)
    icons = assert_loaded_inventory_icons(browser, expected)
    browser.pw("screenshot", "--filename", str(scenario_dir / "02-result.png"))
    if "Inventory" in browser.ev("JSON.parse(window.xlqy_ui_state()).open"):
        window(browser, "Inventory", "hud.action.inventory", False)
    result = {
        "status": "passed",
        "saved": saved,
        "fixture": fixture,
        "ground": ground,
        "before_quantity": before_quantity,
        "after_quantity": after_quantity,
        "deltas": deltas,
        "pickups": pickups,
        "before_position": before_position,
        "after_position": after_position,
        "pickup_navigation": movement,
        "inventory_icons": icons,
    }
    dump(scenario_dir / "report.json", result)
    return result


def quantities_expression(name: str) -> str:
    return (
        R
        + ".inventory_state.bag.filter(i=>i.name==="
        + json.dumps(name, ensure_ascii=False)
        + ").reduce((n,i)=>n+i.quantity,0)"
    )


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--url", required=True)
    parser.add_argument("--backend-url", required=True)
    parser.add_argument("--work-dir", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    args = parser.parse_args()
    args.work_dir = args.work_dir.resolve()
    args.out = args.out.resolve()
    assert not args.work_dir.exists(), "preserve task-specific browser state"
    assert not args.out.exists(), "preserve prior evidence"
    args.work_dir.mkdir(parents=True)
    args.out.mkdir(parents=True)

    url = urlsplit(args.url)
    backend = urlsplit(args.backend_url)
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

    subprocess.run([E2E_CHROME, "start"], check=True, capture_output=True, text=True)
    subprocess.run([E2E_CHROME, "status"], check=True, capture_output=True, text=True)
    browser = GameBrowser(args.work_dir)
    account = "ap" + uuid.uuid4().hex[:8]
    report = {
        "status": "running",
        "scope": "current-source-original-assistant-pickup",
        "account": account,
        "full_assistant_e2e": False,
        "runtime_approved": False,
        "cases": {},
    }
    try:
        browser.pw("open", args.url)
        player = create_character(browser, account)
        report["player"] = player
        cases = (
            ("exact", True, ["铁矿石"], {"铁矿石"}, False),
            ("mismatch", True, ["铁矿"], set(), False),
            ("disabled", False, ["不是来源物品"], set(ITEMS), False),
            ("corner", True, ["铁矿石"], {"铁矿石"}, True),
        )
        batch_base = int(time.time()) % 1_000_000
        for index, (label, enabled, lines, expected, corner) in enumerate(cases):
            report["cases"][label] = run_scenario(
                browser,
                args.backend_url.rstrip("/"),
                args.out,
                player,
                label=label,
                batch=batch_base + index,
                filter_enabled=enabled,
                lines=lines,
                expected=expected,
                corner=corner,
            )
            print(f"{label}: passed", flush=True)
        report.update(status="passed", passed=True)
    except Exception as error:
        report.update(status="failed", passed=False, error=repr(error))
        try:
            report["failure"] = browser.ev(
                "(()=>{const r="
                + R
                + ";return {session:JSON.parse(window.xlqy_session_state()),player:r.player,"
                "status:r.assistant_status_ui,config:r.assistant_config_ui,inventory:r.inventory_state,"
                "entities:r.entities.filter(e=>e.kind==='item'),last:r.last_action};})()"
            )
            browser.pw("screenshot", "--filename", str(args.out / "failure.png"))
        except Exception as diagnostic_error:  # noqa: BLE001
            report["diagnostic_error"] = repr(diagnostic_error)
        raise
    finally:
        try:
            stop(browser)
        except Exception as cleanup_error:  # noqa: BLE001
            report.update(status="failed", passed=False, cleanup_error=repr(cleanup_error))
        dump(args.out / "report.json", report)
        try:
            browser.pw("close")
        except subprocess.CalledProcessError:
            pass
        print(json.dumps({"status": report["status"], "account": account}))


if __name__ == "__main__":
    main()
