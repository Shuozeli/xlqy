"""Run the first source daily-loop task through Pwright and real Chrome."""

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

ACCOUNT = "daily-loop-account"
PASSWORD = "dev"
CHARACTER = "循环任务甲"
PROVIDER = "钟步庭"
SCENARIOS = {
    "blood-butterflies": {
        "id": "daily-loop-01-clear-blood-butterflies-pwright",
        "task": "清除赤血蝶",
        "targets": {"赤血蝶": 30},
        "combat_map": "杭州城",
        "accept_option": "愿意.",
        "reward": {"gold": 40, "exp": 450, "numen": 0, "fame": 0},
    },
    "flower-demons": {
        "id": "daily-loop-02-clear-flower-demons-pwright",
        "task": "清除花妖",
        "targets": {"食人草": 10, "毒刺兰": 10, "食人花": 10, "血祭葵": 10},
        "combat_map": "仙霞岭",
        "accept_option": "接受",
        "reward": {"gold": 40, "exp": 900, "numen": 0, "fame": 0},
    },
    "evil-bees": {
        "id": "daily-loop-03-eliminate-evil-bees-pwright",
        "task": "消灭恶蜂",
        "targets": {"毒蜂": 17, "剧毒蜂": 17, "杀人蜂": 17},
        "combat_map": "天台山",
        "accept_option": "接受",
        "reward": {"gold": 50, "exp": 1350, "numen": 0, "fame": 0},
    },
    "ant-infestation": {
        "id": "daily-loop-04-ant-infestation-pwright",
        "task": "蚂蚁之祸",
        "targets": {"白蚂蚁": 25, "黑蚂蚁": 25},
        "combat_map": "天目山",
        "accept_option": "接受",
        "reward": {"gold": 50, "exp": 1800, "numen": 0, "fame": 0},
    },
    "ecological-balance": {
        "id": "daily-loop-05-ecological-balance-pwright",
        "task": "生态平衡",
        "targets": {"土狼": 18, "影狼": 18, "白狼": 18},
        "combat_map": "雁荡山",
        "accept_option": "接受",
        "reward": {"gold": 60, "exp": 2250, "numen": 0, "fame": 0},
    },
    "bandit-eradication": {
        "id": "daily-loop-06-bandit-eradication-pwright",
        "task": "消灭盗贼",
        "targets": {
            "金匙盗贼": 15,
            "独眼盗贼": 15,
            "石锤盗贼": 15,
            "金锤盗贼": 15,
        },
        # The task prose writes 密道, while the canonical map and land-scroll
        # choice use the original map identifier 仙霞岭秘道.
        "combat_map": "仙霞岭秘道",
        "accept_option": "接受",
        "reward": {"gold": 60, "exp": 4500, "numen": 0, "fame": 0},
    },
}


def configure_scenario(name: str) -> dict:
    scenario = SCENARIOS[name]
    global TASK, TARGET_REQUIREMENTS, TARGET, REQUIRED, COMBAT_MAP, ACCEPT_OPTION
    global EXPECTED_REWARD
    TASK = scenario["task"]
    TARGET_REQUIREMENTS = scenario["targets"]
    TARGET = next(iter(TARGET_REQUIREMENTS))
    REQUIRED = sum(TARGET_REQUIREMENTS.values())
    COMBAT_MAP = scenario["combat_map"]
    ACCEPT_OPTION = scenario["accept_option"]
    EXPECTED_REWARD = scenario["reward"]
    return scenario


configure_scenario("blood-butterflies")
SOURCE_BASIC_ATTACK_APPROACH_X = 64
SOURCE_BASIC_ATTACK_APPROACH_Y = 32
# The server validates the first swing against the source 128x64 physical-hit
# rectangle (RecvSpcAttack has no range check; c42495fa8, a59c1c278). The
# client swings from outside the strict 64x32 box when the authoritative route
# ends next to an occupied or blocked target cell (8233fb767, source KmNpc
# DoRun -> DoWithObject), so the strict box is reported, not required.
SOURCE_PHYSICAL_HIT_X = 128
SOURCE_PHYSICAL_HIT_Y = 64
NPC_TALK_RANGE_X = 200
NPC_TALK_RANGE_Y = 100
# The walk itself runs on browser frames, so how far one advanced second gets
# depends on the host: a loaded machine covered the 192-cell route from the
# 土地卷轴 landing (8350,11517) only to its last 42 cells within 240 s.
RETURN_WALK_BUDGET_MS = 480_000
R = "JSON.parse(window.xlqy_render())"


def sha256(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def build_url(base_url: str, ws_url: str, backend_url: str) -> str:
    query = urlencode(
        {
            # The production server owns map cells, actor sheets, item icons,
            # and other runtime assets. The serve-lib route owns only the
            # compiled browser shell. Keeping these bases separate is part of
            # the deployment contract exercised by this gate.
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
    return base_url.rstrip("/") + "/?" + query


def post(endpoint: str, params: dict[str, object] | None = None) -> int:
    suffix = "?" + urlencode(params) if params else ""
    with urlopen(Request(endpoint + suffix, method="POST"), timeout=30) as response:
        response.read()
        return response.status


def render(browser: GameBrowser) -> dict:
    return browser.ev(R)


def task(rendered: dict) -> dict | None:
    return next(
        (candidate for candidate in rendered.get("tasks", []) if candidate["title"] == TASK),
        None,
    )


def objective(rendered: dict) -> dict | None:
    current = task(rendered)
    if current is None:
        return None
    return next(
        (
            candidate
            for candidate in current.get("objectives", [])
            if candidate["kind"] == "kill" and candidate["target"] == TARGET
        ),
        None,
    )


def task_objectives(rendered: dict) -> list[dict]:
    current = task(rendered)
    if current is None:
        return []
    by_target = {
        candidate["target"]: candidate
        for candidate in current.get("objectives", [])
        if candidate["kind"] == "kill"
    }
    return [by_target[target] for target in TARGET_REQUIREMENTS if target in by_target]


def currencies(rendered: dict) -> dict[str, int]:
    state = rendered["character_state"]
    return {name: state[name] for name in ("gold", "exp", "numen", "fame")}


def sprite_gate(rendered: dict) -> dict:
    gate = {
        "player_sprite_drawn": rendered["player"]["sprite_drawn"],
        "actor_sprites": rendered["actor_sprites"],
        "map_ready": rendered["map"]["ready"],
        "failed_textures": rendered["map"]["textures"]["failed"],
    }
    assert gate["player_sprite_drawn"] is True, gate
    assert gate["actor_sprites"]["failed"] == 0, gate
    assert gate["map_ready"] is True and gate["failed_textures"] == 0, gate
    return gate


def click_dialogue(browser: GameBrowser, identifier: str, actions: list[dict]) -> None:
    browser.activate()
    before = render(browser).get("dialogue")
    assert before and before["requires_response"], before
    x, y = browser.ev(
        "(()=>{const n="
        + R
        + ".ui_trace.nodes.find(n=>n.id==="
        + json.dumps(identifier)
        + ");if(!n?.visible||!n.rect)throw Error('missing visible dialogue control');"
        "const r=n.rect,c=document.querySelector('#game').getBoundingClientRect(),"
        "s=Math.min(c.width/800,c.height/600);"
        "return [Math.round(c.left+(c.width-800*s)/2+(r.x+r.width/2)/100*s),"
        "Math.round(c.top+(c.height-600*s)/2+(r.y+r.height/2)/100*s)];})()"
    )
    browser.pw("hover-at", str(x), str(y))
    browser.wait(
        "(()=>{const n="
        + R
        + ".ui_trace.nodes.find(n=>n.id==="
        + json.dumps(identifier)
        + ");return n?.components?.button_present===true"
        "&&n.components.interaction_state==='Hovered'"
        "&&n.components.resolved_hit_rect!=null;})()"
    )
    hovered = browser.ev(
        "(()=>{const n="
        + R
        + ".ui_trace.nodes.find(n=>n.id==="
        + json.dumps(identifier)
        + ");return {point:"
        + json.dumps([x, y])
        + ",interaction_state:n.components.interaction_state,"
        "resolved_hit_rect:n.components.resolved_hit_rect};})()"
    )
    browser.pw("click-at", str(x), str(y), "--button", "left")
    browser.ev("new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(()=>r(true))))")
    after_click = render(browser).get("dialogue")
    actions.append(
        {
            "driver": "real-pointer",
            "target": identifier,
            "interaction_id": before["interaction_id"],
            "node_id": before["node_id"],
            "page": before["page"],
            "hover": hovered,
            "response_pending_after_click": (
                after_click.get("response_pending") if after_click else None
            ),
        }
    )
    browser.wait(
        "(()=>{const d="
        + R
        + ".dialogue;return !d||d.interaction_id!=="
        + json.dumps(before["interaction_id"])
        + "||d.node_id!=="
        + json.dumps(before["node_id"])
        + "||d.page!=="
        + str(before["page"])
        + ";})()"
    )


def select_table_row(
    browser: GameBrowser, row_index: int, actions: list[dict]
) -> None:
    dialogue = render(browser).get("dialogue")
    assert dialogue and dialogue["kind"] == 6, dialogue
    identifier = f"dialogue.table.row.{row_index}"
    browser.click(identifier)
    actions.append(
        {
            "driver": "real-pointer",
            "target": identifier,
            "interaction_id": dialogue["interaction_id"],
            "node_id": dialogue["node_id"],
            "page": dialogue["page"],
        }
    )
    click_dialogue(browser, "dialogue.table.confirm", actions)


def visible_control(browser: GameBrowser, identifier: str) -> bool:
    return browser.ev(
        "JSON.parse(window.xlqy_render()).ui_trace.nodes.some(n=>n.id==="
        + json.dumps(identifier)
        + "&&n.visible&&n.rect)"
    )


def choose_option(
    browser: GameBrowser, text: str, actions: list[dict], *, exact: bool = True
) -> None:
    for _ in range(24):
        dialogue = render(browser).get("dialogue")
        assert dialogue and dialogue["requires_response"], (
            f"dialogue closed before option appeared: {text}"
        )
        matches = [
            index
            for index, option in enumerate(dialogue.get("options", []))
            if (option == text if exact else text in option)
        ]
        if len(matches) == 1:
            if dialogue["kind"] == 6:
                select_table_row(browser, matches[0], actions)
            else:
                click_dialogue(browser, f"dialogue.choice.{matches[0]}", actions)
            return
        assert not matches, f"ambiguous dialogue option {text}: {dialogue['options']}"
        assert len(dialogue.get("options", [])) <= 1, (
            f"dialogue option not found: {text}; options={dialogue['options']}"
        )
        identifier = (
            "dialogue.choice.0"
            if visible_control(browser, "dialogue.choice.0")
            else "dialogue.continue"
        )
        click_dialogue(browser, identifier, actions)
    raise AssertionError(f"dialogue option did not appear: {text}")


def complete_dialogue(browser: GameBrowser, actions: list[dict]) -> None:
    for _ in range(32):
        dialogue = render(browser).get("dialogue")
        if not dialogue or not dialogue["requires_response"]:
            return
        identifier = (
            "dialogue.choice.0"
            if visible_control(browser, "dialogue.choice.0")
            else "dialogue.continue"
        )
        click_dialogue(browser, identifier, actions)
    raise AssertionError("dialogue did not close")


def inventory_item(browser: GameBrowser, name: str) -> dict | None:
    return browser.ev(
        R
        + ".inventory_state.bag.find(item=>item.name==="
        + json.dumps(name, ensure_ascii=False)
        + ")??null"
    )


def open_inventory(browser: GameBrowser) -> None:
    if "Inventory" not in render(browser)["window"]["open"]:
        browser.pw("press", "E")
    browser.wait(R + ".window.open.includes('Inventory')")


def travel_with_land_scroll(
    browser: GameBrowser, destination: str, actions: list[dict]
) -> dict:
    before = render(browser)
    retained = inventory_item(browser, "土地卷轴")
    assert retained and retained["quantity"] == 1, retained
    open_inventory(browser)
    icon_id = f"inventory.bag.{retained['index']}.icon"
    browser.wait(
        "(()=>{const n="
        + R
        + ".ui_trace.nodes.find(n=>n.id==="
        + json.dumps(icon_id)
        + ");return n?.components?.image_asset_state==='Loaded'"
        "&&n.paint?.some(p=>p.asset_id==="
        + json.dumps(retained["icon"])
        + ");})()"
    )
    browser.click(f"inventory.bag.{retained['index']}", secondary=True)
    actions.append(
        {
            "driver": "real-pointer",
            "target": f"inventory.bag.{retained['index']}",
            "button": "right",
        }
    )
    browser.wait(
        R + ".semantic_ids.includes('inventory.item-menu.action.0')"
    )
    browser.click("inventory.item-menu.action.0")
    actions.append(
        {"driver": "real-pointer", "target": "inventory.item-menu.action.0"}
    )
    # The item click only sends the typed use command. Wait for the
    # authoritative item script to open its first response node instead of
    # treating the immediately following pre-response frame as a closed
    # dialogue.
    browser.wait(R + ".dialogue?.requires_response===true")
    choose_option(browser, "我要去华东", actions)
    choose_option(browser, destination, actions)
    browser.wait(
        "(()=>{const r="
        + R
        + ";return r.map.name==="
        + json.dumps(destination, ensure_ascii=False)
        + "&&r.dialogue===null&&r.last_action?.kind==='teleport'"
        "&&r.last_action?.result==='accepted';})()"
    )
    browser.ready()
    after = render(browser)
    retained_after = inventory_item(browser, "土地卷轴")
    assert retained_after and retained_after["quantity"] == 1, retained_after
    return {
        "driver": "real-pointer",
        "item": "土地卷轴",
        "from": before["map"]["name"],
        "to": after["map"]["name"],
        "retained_quantity": retained_after["quantity"],
        "render_gate": sprite_gate(after),
    }


def talk_to_provider(browser: GameBrowser) -> dict:
    provider = browser.ev(
        "(()=>{const e="
        + R
        + ".entities.find(e=>e.name==="
        + json.dumps(PROVIDER, ensure_ascii=False)
        + "&&e.kind==='npc');if(!e)throw Error('provider missing');return e;})()"
    )
    browser.ev(
        "window.xlqy_cmd("
        + json.dumps("clickid " + provider["id"], ensure_ascii=False)
        + ");true"
    )
    browser.ev("window.xlqy_time('advance',1);true")
    browser.wait(
        R + ".dialogue?.speaker===" + json.dumps(PROVIDER, ensure_ascii=False)
    )
    return provider


def open_player(browser: GameBrowser, url: str, *, first: bool) -> None:
    browser.pw("open" if first else "goto", url)
    browser.wait(
        "(()=>{const s=JSON.parse(window.xlqy_session_state()),r="
        + R
        + ";return s.screen==='Game'&&r.hud?.name==="
        + json.dumps(CHARACTER, ensure_ascii=False)
        + ";})()"
    )
    browser.ready()
    browser.ev("window.xlqy_debug?.(true);true")


def inside_source_basic_attack_approach(position: list[int], enemy: dict) -> bool:
    """Match the original client's strict pre-AttackObject approach rectangle."""
    return (
        abs(enemy["authoritative_world_x"] - position[0])
        < SOURCE_BASIC_ATTACK_APPROACH_X
        and abs(enemy["authoritative_world_y"] - position[1])
        < SOURCE_BASIC_ATTACK_APPROACH_Y
    )


def inside_source_physical_hit_box(position: list[int], enemy: dict) -> bool:
    """Match the server's 128x64 physical-hit check for the first swing."""
    return (
        abs(enemy["authoritative_world_x"] - position[0]) < SOURCE_PHYSICAL_HIT_X
        and abs(enemy["authoritative_world_y"] - position[1]) < SOURCE_PHYSICAL_HIT_Y
    )


def inside_npc_talk_range(position: list[int], provider: dict) -> bool:
    return (
        abs(provider["authoritative_world_x"] - position[0]) < NPC_TALK_RANGE_X
        and abs(provider["authoritative_world_y"] - position[1]) < NPC_TALK_RANGE_Y
    )


def advance(browser: GameBrowser, backend_url: str, milliseconds: int) -> None:
    assert (
        post(
            backend_url.rstrip("/")
            + f"/debug/simulation/advance/{milliseconds}"
        )
        == 204
    )
    browser.ev(f"window.xlqy_time('advance',{milliseconds});true")


def showcase_enemy_id(target: str, index: int) -> str:
    assert 0 <= index < 128, index
    return f"entity/npc-spawn/debug-combat-showcase/{target}/{index:03d}"


# The 土地卷轴 / 杭州城 gate lands on 仙霞岭 at 25247,11263, inside 仙霞岭's own
# 杭州城 trap quad (x 25201..25513). KmNpc::OnRun runs a trap at a reached path
# point, so a walk east from the landing goes straight back to 杭州城. Step out
# west first, and lay the showcase grid out west of the player.
ARRIVAL_EXITS = {"仙霞岭": (25056, 11248)}
SHOWCASE_DX = {"仙霞岭": -300}


def leave_arrival_trap(browser: GameBrowser, backend_url: str, combat_map: str) -> None:
    exit_point = ARRIVAL_EXITS.get(combat_map)
    if exit_point is None:
        return
    browser.ev(
        "window.xlqy_cmd(" + json.dumps(f"walk {exit_point[0]} {exit_point[1]}") + ");true"
    )
    for _ in range(30):
        player = render(browser)["player"]
        if player["confirmed"] == list(exit_point) and not player["moving"]:
            return
        advance(browser, backend_url, 1_000)
    raise AssertionError(("could not leave the arrival trap", render(browser)["player"]))


def prepare_target_showcase(
    backend_url: str, target: str, combat_map: str, count: int, position: list[int]
) -> None:
    status = post(
        backend_url.rstrip("/") + "/debug/simulation/combat/showcase",
        {
            "map": combat_map,
            "name": target,
            "x": position[0] + SHOWCASE_DX.get(combat_map, 96),
            "y": position[1],
            "count": count,
            "reset": "true",
        },
    )
    assert status in (200, 204), status


def return_to_provider(
    browser: GameBrowser, backend_url: str, provider: dict
) -> dict:
    destination = [
        provider["authoritative_world_x"],
        provider["authoritative_world_y"],
    ]
    browser.ev(
        "window.xlqy_cmd("
        + json.dumps(f"walk {destination[0]} {destination[1]}")
        + ");true"
    )
    provider_visible = False
    inside_talk_range = False
    elapsed_ms = 0
    # The source land-scroll landing is about 9,000 world units from the
    # provider along the production path. Keep a bounded budget, but cover the
    # observed full route instead of declaring a still-advancing walk stuck.
    for elapsed_ms in range(0, RETURN_WALK_BUDGET_MS + 1, 1_000):
        view = render(browser)
        current_provider = next(
            (
                entity
                for entity in view["entities"]
                if entity["kind"] == "npc" and entity["name"] == PROVIDER
            ),
            None,
        )
        provider_visible = current_provider is not None
        inside_talk_range = current_provider is not None and inside_npc_talk_range(
            view["player"]["confirmed"], current_provider
        )
        if inside_talk_range:
            break
        advance(browser, backend_url, 1_000)
    assert provider_visible and inside_talk_range, (
        destination,
        render(browser)["player"],
    )
    return {
        "command": "walk",
        "destination": destination,
        "elapsed_ms": elapsed_ms,
        "provider_visible": True,
        "inside_talk_range": True,
    }


def kill_target_once(
    browser: GameBrowser,
    backend_url: str,
    action_baseline: int,
    target: str,
    combat_map: str,
    spawn_index: int,
) -> tuple[int, dict, dict]:
    position = render(browser)["player"]["confirmed"]
    enemy_id = showcase_enemy_id(target, spawn_index)
    status = post(
        backend_url.rstrip("/") + "/debug/simulation/combat/relocate",
        {
            "map": combat_map,
            "name": target,
            "index": spawn_index,
            "x": position[0] + 64,
            "y": position[1],
        },
    )
    assert status in (200, 204), status
    browser.wait(
        "(()=>{const e="
        + R
        + ".entities.find(e=>e.kind==='enemy'&&e.id==="
        + json.dumps(enemy_id, ensure_ascii=False)
        + "),p="
        + R
        + ".player.confirmed;return e?.rendered_as==='sprite'&&e.source_hp>0"
        + "&&Math.abs(e.authoritative_world_x-p[0])<128"
        + "&&Math.abs(e.authoritative_world_y-p[1])<64;})()"
    )
    enemy = browser.ev(
        "(()=>{const e="
        + R
        + ".entities.find(e=>e.kind==='enemy'&&e.id==="
        + json.dumps(enemy_id, ensure_ascii=False)
        + ");return e;})()"
    )
    assert enemy["rendered_as"] == "sprite", enemy
    # xlqy_cmd is an asynchronous queue ingress. A successful JavaScript eval
    # proves only that the command was enqueued, so enqueue and cross a real
    # Bevy frame boundary in one CDP evaluation before advancing the controlled
    # server clock. The caller keeps the task-owned tab active for this target
    # batch. Combining these operations avoids several new Pwright/CDP attach
    # cycles per monster, which otherwise overload long 60-kill observations.
    browser.ev(
        "new Promise(resolve=>{window.xlqy_cmd("
        + json.dumps("clickid " + enemy["id"], ensure_ascii=False)
        + ");requestAnimationFrame(()=>requestAnimationFrame(()=>resolve(true)));})"
    )
    accepted = False
    accepted_seq: int | None = None
    approach_elapsed_ms = 0
    accepted_position: list[int] | None = None
    accepted_enemy: dict | None = None
    for approach_elapsed_ms in range(0, 45_001, 500):
        current = render(browser)
        current_enemy = next(
            (
                candidate
                for candidate in current["entities"]
                if candidate["id"] == enemy["id"]
            ),
            None,
        )
        assert current_enemy, (enemy, current["entities"])
        history = browser.ev(
            "JSON.parse(window.xlqy_action_history("
            + str(action_baseline)
            + ")).events"
        )
        accepted_event = next(
            (
                event
                for event in history
                if event["kind"] == "basic_attack"
                and event["target_id"] == enemy["id"]
                and event["result"] == "accepted"
            ),
            None,
        )
        if accepted_event is not None:
            accepted = True
            accepted_seq = accepted_event["seq"]
            # The client applies the typed ActionResult and the MoveResult of
            # the approach checkpoint that preceded it in different frames,
            # so the same poll can still show the pre-step confirmation (the
            # subdue-flower gate read 22112 beside the target at 22176 while
            # the server had already accepted the Move to 22113 and validated
            # the swing from there). Judge the approach once the local
            # prediction has no unconfirmed checkpoint left.
            browser.wait(
                "(()=>{const p="
                + R
                + ".player;return p.confirmed[0]===p.predicted[0]"
                "&&p.confirmed[1]===p.predicted[1];})()"
            )
            current = render(browser)
            accepted_position = current["player"]["confirmed"]
            accepted_enemy = next(
                (
                    candidate
                    for candidate in current["entities"]
                    if candidate["id"] == enemy["id"]
                ),
                current_enemy,
            )
            break
        advance(browser, backend_url, 500)
    if not (
        accepted
        and accepted_seq is not None
        and accepted_position is not None
        and accepted_enemy is not None
    ):
        current = render(browser)
        current_enemy = next(
            (
                candidate
                for candidate in current["entities"]
                if candidate["id"] == enemy["id"]
            ),
            None,
        )
        raise AssertionError(
            {
                "target": enemy["id"],
                "target_name": target,
                "spawn_index": spawn_index,
                "action_baseline": action_baseline,
                "approach_elapsed_ms": approach_elapsed_ms,
                "player": current["player"],
                "enemy": current_enemy,
                "last_action": current.get("last_action"),
                "action_history": browser.ev(
                    "JSON.parse(window.xlqy_action_history("
                    + str(action_baseline)
                    + "))"
                ),
            }
        )
    strict_source_approach = inside_source_basic_attack_approach(
        accepted_position, accepted_enemy
    )
    source_hit_box_approach = inside_source_physical_hit_box(
        accepted_position, accepted_enemy
    )
    assert source_hit_box_approach, (accepted_position, accepted_enemy)
    advance(browser, backend_url, 2000)
    browser.wait(
        "(()=>{const h=JSON.parse(window.xlqy_action_history("
        + str(accepted_seq)
        + "));return h.events.some(e=>e.kind==='basic_attack'&&e.target_id==="
        + json.dumps(enemy["id"])
        + "&&e.result==='killed');})()"
    )
    history = browser.ev(
        "JSON.parse(window.xlqy_action_history(" + str(accepted_seq) + "))"
    )
    killed_event = next(
        event
        for event in history["events"]
        if event["kind"] == "basic_attack"
        and event["target_id"] == enemy["id"]
        and event["result"] == "killed"
    )
    return (
        history["latest"],
        enemy,
        {
            "command": "clickid",
            "target_id": enemy["id"],
            "spawn_index": spawn_index,
            "approach_elapsed_ms": approach_elapsed_ms,
            "strict_source_approach": strict_source_approach,
            "source_hit_box_approach": source_hit_box_approach,
            "accepted": True,
            "accepted_seq": accepted_seq,
            "killed_seq": killed_event["seq"],
        },
    )


def assess_daily_loop(evidence: dict) -> dict[str, object]:
    accepted = evidence["accepted_task"]
    completed = evidence["objective_complete"]
    expected_accepted = [
        {
            "kind": "kill",
            "target": target,
            "progress": 0,
            "required": required,
            "complete": False,
        }
        for target, required in TARGET_REQUIREMENTS.items()
    ]
    expected_completed = [
        {
            "kind": "kill",
            "target": target,
            "progress": required,
            "required": required,
            "complete": True,
        }
        for target, required in TARGET_REQUIREMENTS.items()
    ]
    if len(expected_accepted) == 1:
        expected_accepted = expected_accepted[0]
        expected_completed = expected_completed[0]
    delta = {
        key: evidence["after_turn_in"][key] - evidence["before_turn_in"][key]
        for key in EXPECTED_REWARD
    }
    travels = evidence.get("map_travel", [])
    checks = {
        "task_absent_initially": evidence["initial_task"] is None,
        "source_objectives_accepted_at_zero": accepted == expected_accepted,
        "required_real_kills": evidence["killed_events"] == REQUIRED,
        "production_click_path_for_every_kill": len(evidence["combat_actions"])
        == REQUIRED
        and all(
            action["command"] == "clickid"
            and action["accepted"] is True
            and action["source_hit_box_approach"] is True
            for action in evidence["combat_actions"]
        ),
        "accepted_killed_sequence_for_every_kill": len(evidence["combat_actions"])
        == REQUIRED
        and all(
            action["killed_seq"] > action["accepted_seq"]
            for action in evidence["combat_actions"]
        ),
        "production_return_to_provider": evidence["return_navigation"]["command"]
        == "walk"
        and evidence["return_navigation"]["provider_visible"] is True
        and evidence["return_navigation"]["inside_talk_range"] is True,
        "source_objectives_completed": completed == expected_completed,
        "turn_in_reward_exact": delta == EXPECTED_REWARD,
        "task_cleared_after_turn_in": evidence["after_turn_in_task"] is None,
        "task_cleared_after_reconnect": evidence["reconnected_task"] is None,
        "reward_persisted_after_reconnect": evidence["reconnected_currencies"]
        == evidence["after_turn_in"],
        "real_pointer_dialogue": len(evidence["dialogue_actions"]) >= 7
        and all(
            action["driver"] == "real-pointer"
            for action in evidence["dialogue_actions"]
        ),
        "render_gate_healthy": all(
            gate["player_sprite_drawn"]
            and gate["actor_sprites"]["failed"] == 0
            and gate["map_ready"]
            and gate["failed_textures"] == 0
            for gate in evidence["sprite_gates"]
        ),
        "source_map_travel": COMBAT_MAP == "杭州城"
        or (
            len(travels) == 2
            and all(travel["driver"] == "real-pointer" for travel in travels)
            and all(travel["item"] == "土地卷轴" for travel in travels)
            and all(travel["retained_quantity"] == 1 for travel in travels)
            and travels[0]["from"] == "杭州城"
            and travels[0]["to"] == COMBAT_MAP
            and travels[1]["from"] == COMBAT_MAP
            and travels[1]["to"] == "杭州城"
        ),
    }
    if not all(checks.values()):
        raise AssertionError(checks)
    return {"passed": True, "checks": checks, "reward_delta": delta}


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--base-url", required=True)
    parser.add_argument("--ws-url", required=True)
    parser.add_argument("--backend-url", required=True)
    parser.add_argument("--work-dir", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument(
        "--scenario", choices=tuple(SCENARIOS), default="blood-butterflies"
    )
    options = parser.parse_args()
    scenario = configure_scenario(options.scenario)
    options.work_dir = options.work_dir.resolve()
    options.out = options.out.resolve()
    assert not options.work_dir.exists(), "preserve task-specific Pwright state"
    assert not options.out.exists(), "preserve prior daily-loop evidence"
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
        "scenario": scenario["id"],
        "url": url,
        "backend_url": options.backend_url,
        "chrome": chrome,
    }
    actions: list[dict] = []
    evidence: dict[str, object] = {
        "dialogue_actions": actions,
        "sprite_gates": [],
    }
    try:
        # Arrange
        open_player(browser, url, first=True)
        browser.websocket_preflight()
        assert post(options.backend_url.rstrip("/") + "/debug/simulation/pause") == 204
        browser.ev("window.xlqy_time('pause');true")
        initial = render(browser)
        evidence["initial_task"] = task(initial)
        evidence["sprite_gates"].append(sprite_gate(initial))
        initial_currencies = currencies(initial)
        action_baseline = browser.ev("JSON.parse(window.xlqy_action_history(0)).latest")

        # Act: receive the task through the source dialogue and real pointer input.
        provider = talk_to_provider(browser)
        choose_option(browser, "开始下一步", actions)
        choose_option(browser, "需要.", actions)
        choose_option(browser, TASK, actions, exact=False)
        choose_option(browser, ACCEPT_OPTION, actions)
        complete_dialogue(browser, actions)
        browser.wait(
            "(()=>{const t="
            + R
            + ".tasks.find(t=>t.title==="
            + json.dumps(TASK, ensure_ascii=False)
            + ");return t?.status==='进行中'&&t.objectives[0]?.progress===0;})()"
        )
        accepted = render(browser)
        accepted_objectives = task_objectives(accepted)
        evidence["accepted_task"] = (
            accepted_objectives[0]
            if len(accepted_objectives) == 1
            else accepted_objectives
        )
        evidence["sprite_gates"].append(sprite_gate(accepted))
        browser.pw(
            "screenshot", "--filename", str(options.out / "01-task-accepted.png")
        )

        # Act: reach the source map through the retained source scroll, then
        # make every count a real in-range production basic attack and death.
        evidence["map_travel"] = []
        if COMBAT_MAP != "杭州城":
            travel = travel_with_land_scroll(browser, COMBAT_MAP, actions)
            evidence["map_travel"].append(travel)
            evidence["sprite_gates"].append(travel["render_gate"])
            leave_arrival_trap(browser, options.backend_url, COMBAT_MAP)
        latest = action_baseline
        enemies = []
        combat_actions = []
        evidence["combat_actions"] = combat_actions
        evidence["killed_events"] = 0
        for target, required in TARGET_REQUIREMENTS.items():
            browser.activate()
            prepare_target_showcase(
                options.backend_url,
                target,
                COMBAT_MAP,
                required,
                render(browser)["player"]["confirmed"],
            )
            for count in range(1, required + 1):
                latest, enemy, combat_action = kill_target_once(
                    browser,
                    options.backend_url,
                    latest,
                    target,
                    COMBAT_MAP,
                    count - 1,
                )
                enemies.append(enemy)
                combat_actions.append(combat_action)
                evidence["killed_events"] = len(combat_actions)
                evidence["last_combat_progress"] = {
                    "target": target,
                    "progress": count,
                    "required": required,
                    "total_kills": len(combat_actions),
                }
                browser.wait(
                    "(()=>{const t="
                    + R
                    + ".tasks.find(t=>t.title==="
                    + json.dumps(TASK, ensure_ascii=False)
                    + ");return t?.objectives.find(o=>o.kind==='kill'&&o.target==="
                    + json.dumps(target, ensure_ascii=False)
                    + ")?.progress==="
                    + str(count)
                    + ";})()"
                )
            browser.pw(
                "screenshot",
                "--filename",
                str(options.out / f"02-{len(enemies):02d}-{target}-complete.png"),
            )
        ready = render(browser)
        completed_objectives = task_objectives(ready)
        evidence["objective_complete"] = (
            completed_objectives[0]
            if len(completed_objectives) == 1
            else completed_objectives
        )
        evidence["before_turn_in"] = currencies(ready)
        evidence["sprite_gates"].append(sprite_gate(ready))
        history = browser.ev(
            "JSON.parse(window.xlqy_action_history(" + str(action_baseline) + "))"
        )
        # The in-browser observation ring is intentionally bounded. A 60-kill
        # scenario can evict early actions, so the authoritative count comes
        # from the killed event correlated inside every individual attack.
        evidence["killed_events"] = sum(
            action["killed_seq"] > action["accepted_seq"]
            for action in combat_actions
        )
        evidence["action_history_tail"] = {
            "latest": history["latest"],
            "gap": history["gap"],
            "event_count": len(history["events"]),
        }

        # Act: turn in through the source provider and reconnect the same fixture.
        if COMBAT_MAP != "杭州城":
            travel = travel_with_land_scroll(browser, "杭州城", actions)
            evidence["map_travel"].append(travel)
            evidence["sprite_gates"].append(travel["render_gate"])
        evidence["return_navigation"] = return_to_provider(
            browser, options.backend_url, provider
        )
        talk_to_provider(browser)
        choose_option(browser, "开始下一步", actions)
        choose_option(browser, "提交.", actions)
        complete_dialogue(browser, actions)
        browser.wait(
            "!JSON.parse(window.xlqy_render()).tasks.some(t=>t.title==="
            + json.dumps(TASK, ensure_ascii=False)
            + ")"
        )
        after = render(browser)
        evidence["after_turn_in"] = currencies(after)
        evidence["after_turn_in_task"] = task(after)
        evidence["sprite_gates"].append(sprite_gate(after))
        browser.pw(
            "screenshot", "--filename", str(options.out / "03-task-turned-in.png")
        )

        browser.pw("goto", "about:blank")
        open_player(browser, url, first=False)
        reconnected = render(browser)
        evidence["reconnected_task"] = task(reconnected)
        evidence["reconnected_currencies"] = currencies(reconnected)
        evidence["sprite_gates"].append(sprite_gate(reconnected))
        assert initial_currencies["gold"] <= evidence["after_turn_in"]["gold"]

        result = assess_daily_loop(evidence)
        report.update(status="passed", **result, evidence=evidence)
    except Exception as error:
        report.update(status="failed", passed=False, error=repr(error), evidence=evidence)
        try:
            report["failure_session"] = browser.ev(
                "JSON.parse(window.xlqy_session_state())"
            )
            report["failure_render"] = render(browser)
            browser.pw(
                "screenshot", "--filename", str(options.out / "failure.png")
            )
        except Exception as capture_error:  # noqa: BLE001 - retain primary failure
            report["capture_error"] = repr(capture_error)
        raise
    finally:
        report_path = options.out / "report.json"
        report_path.write_text(
            json.dumps(report, ensure_ascii=False, indent=2) + "\n", encoding="utf-8"
        )
        report["report_sha256"] = sha256(report_path)
        try:
            browser.pw("close")
        except subprocess.CalledProcessError:
            pass
        print(json.dumps({"status": report["status"]}, ensure_ascii=False))


if __name__ == "__main__":
    main()
