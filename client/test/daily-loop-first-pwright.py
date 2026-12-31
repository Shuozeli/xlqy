"""Dialogue, travel and fight helpers that the Pwright suites share."""

from __future__ import annotations

import json
from urllib.parse import urlencode
from urllib.request import Request, urlopen

from gameplay_browser import GameBrowser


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
R = "JSON.parse(window.xlqy_render())"


def post(endpoint: str, params: dict[str, object] | None = None) -> int:
    suffix = "?" + urlencode(params) if params else ""
    with urlopen(Request(endpoint + suffix, method="POST"), timeout=30) as response:
        response.read()
        return response.status


def render(browser: GameBrowser) -> dict:
    return browser.ev(R)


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
SHOWCASE_DX = {"仙霞岭": -300}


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
