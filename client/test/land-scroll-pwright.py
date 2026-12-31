"""Original two-stage 土地卷轴 flow through real Chrome and the live server."""

import argparse
import json
from pathlib import Path
import uuid

from gameplay_browser import GameBrowser


def inventory_open(browser: GameBrowser) -> bool:
    return browser.ev("JSON.parse(window.xlqy_render()).window.open.includes('Inventory')")


def open_inventory(browser: GameBrowser) -> None:
    if not inventory_open(browser):
        browser.pw("press", "E")
    browser.wait("JSON.parse(window.xlqy_render()).window.open.includes('Inventory')")


def item(browser: GameBrowser, name: str) -> dict:
    return browser.ev(
        "JSON.parse(window.xlqy_render()).inventory_state.bag.find(item=>item.name==="
        + json.dumps(name, ensure_ascii=False)
        + ")"
    )


def use_item(browser: GameBrowser, name: str) -> dict:
    open_inventory(browser)
    selected = item(browser, name)
    assert selected, f"missing bag item: {name}"
    icon_id = f"inventory.bag.{selected['index']}.icon"
    browser.wait(
        "(()=>{const n=JSON.parse(window.xlqy_render()).ui_trace.nodes.find(n=>n.id==="
        + json.dumps(icon_id)
        + ");return n?.components?.image_asset_state==='Loaded';})()"
    )
    browser.click(f"inventory.bag.{selected['index']}", secondary=True)
    browser.wait(
        "JSON.parse(window.xlqy_render()).semantic_ids.includes('inventory.item-menu.action.0')"
    )
    browser.click("inventory.item-menu.action.0")
    return selected


def choice_observation(browser: GameBrowser, prefix: str, labels: list[str]) -> list[dict]:
    return browser.ev(
        "(()=>{const r=JSON.parse(window.xlqy_render());const labels="
        + json.dumps(labels, ensure_ascii=False)
        + ";return labels.map((label,index)=>{const id="
        + json.dumps(prefix)
        + "+index;const node=r.ui_trace.nodes.find(node=>node.id===id);return {id,label,node};});})()"
    )


def assert_painted_choices(observations: list[dict]) -> None:
    for observation in observations:
        node = observation["node"]
        label = observation["label"]
        assert node, observation
        assert any(
            paint.get("kind") == "text"
            and paint.get("role") == "dialogue.choice"
            and paint.get("value") == label
            for paint in node["paint"]
        ), observation
        assert node["components"]["text_present"] is True, observation
        assert node["components"]["text_value"] == label, observation
        assert node["components"]["resolved_paint_rect"] == node["rect"], observation
        assert node["components"]["resolved_hit_rect"] == node["rect"], observation


def create_character(browser: GameBrowser, account: str) -> None:
    browser.ev("location.reload();true")
    browser.pw("press", "Shift")
    browser.wait("window.xlqy_ready===true && document.visibilityState==='visible'")
    browser.forget_remembered_login()
    browser.click("session.login.clear")
    for field, value in (("account", account), ("password", "playpass")):
        browser.click(f"session.login.{field}")
        for character in value:
            browser.pw("press", character)
    browser.register(account, "playpass")
    browser.wait("JSON.parse(window.xlqy_session_state()).screen==='CharacterSelect'")
    browser.click("session.character-select.create")
    browser.wait("JSON.parse(window.xlqy_session_state()).screen==='CharacterCreate'")
    browser.click("session.character-create.choice.taoist-female")
    browser.click("session.character-create.name")
    for character in "Land" + account[2:]:
        browser.pw("press", character)
    browser.click("session.character-create.confirm")
    browser.wait("JSON.parse(window.xlqy_session_state()).screen==='Game'")
    browser.ready()


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--work-dir", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    args = parser.parse_args()
    assert not args.out.exists(), "preserve previous evidence"

    browser = GameBrowser(args.work_dir)
    account = "ls" + uuid.uuid4().hex[:8]
    report = {"status": "running", "account": account}
    try:
        # Arrange: register a fresh source-default character; no inventory or
        # map state is injected by the test.
        create_character(browser, account)
        report["starter"] = browser.ev(
            "(()=>{const r=JSON.parse(window.xlqy_render());return {map:r.map,player:r.player,"
            "bag:r.inventory_state.bag,actors:r.actor_sprites};})()"
        )
        assert item(browser, "试炼卷轴")["quantity"] == 1
        assert item(browser, "土地卷轴")["quantity"] == 1

        # Act 1: enter the source trial map through the real retained scroll.
        use_item(browser, "试炼卷轴")
        browser.wait(
            "(()=>{const r=JSON.parse(window.xlqy_render());return r.map.name==='试炼幻境'"
            "&&r.dialogue===null&&r.last_action?.kind==='teleport'"
            "&&r.last_action?.result==='accepted';})()"
        )
        browser.ready()
        assert item(browser, "试炼卷轴")["quantity"] == 1
        report["trial"] = browser.ev(
            "(()=>{const r=JSON.parse(window.xlqy_render());return {map:r.map,player:r.player,"
            "last:r.last_action,actors:r.actor_sprites};})()"
        )

        # Act 2: use 土地卷轴 and traverse both original client-script menus.
        use_item(browser, "土地卷轴")
        browser.wait(
            "(()=>{const d=JSON.parse(window.xlqy_render()).dialogue;return d?.kind===2"
            "&&JSON.stringify(d.options)===JSON.stringify(['我要去华东','我要去华中']);})()"
        )
        first_labels = ["我要去华东", "我要去华中"]
        first_choices = choice_observation(browser, "dialogue.choice.", first_labels)
        assert_painted_choices(first_choices)
        report["region_choice"] = browser.ev("JSON.parse(window.xlqy_render()).dialogue")
        browser.click("dialogue.choice.0")

        browser.wait(
            "(()=>{const d=JSON.parse(window.xlqy_render()).dialogue;return d?.kind===6"
            "&&d.text==='选择要去的地点'&&d.options[0]==='杭州城';})()"
        )
        destination_labels = browser.ev(
            "JSON.parse(window.xlqy_render()).dialogue.options.slice(0,11)"
        )
        destination_choices = choice_observation(
            browser, "dialogue.table.row.", destination_labels
        )
        assert_painted_choices(destination_choices)
        report["destination_choice"] = browser.ev(
            "JSON.parse(window.xlqy_render()).dialogue"
        )
        browser.click("dialogue.table.row.0")
        browser.click("dialogue.table.confirm")

        # Assert: the source special-item script owns travel only after the two
        # selections. The retained item and all render gates remain healthy.
        browser.wait(
            "(()=>{const r=JSON.parse(window.xlqy_render());return r.map.name==='杭州城'"
            "&&r.dialogue===null&&r.last_action?.kind==='teleport'"
            "&&r.last_action?.result==='accepted';})()"
        )
        browser.ready()
        final_state = browser.ev(
            "(()=>{const r=JSON.parse(window.xlqy_render());return {map:r.map,player:r.player,"
            "last:r.last_action,dialogue:r.dialogue,open:r.window.open,bag:r.inventory_state.bag,"
            "actors:r.actor_sprites};})()"
        )
        assert final_state["player"]["confirmed"] == [8350, 11517], final_state
        assert final_state["player"]["direction"] == 7, final_state
        assert item(browser, "土地卷轴")["quantity"] == 1

        # Assert the former apparent "lock" is gone with the dialogue: the
        # ordinary inventory hotkey closes and reopens its window.
        if inventory_open(browser):
            browser.pw("press", "E")
        browser.wait("!JSON.parse(window.xlqy_render()).window.open.includes('Inventory')")
        browser.pw("press", "E")
        browser.wait("JSON.parse(window.xlqy_render()).window.open.includes('Inventory')")

        report.update(status="passed", final=final_state)
    except Exception as error:
        report.update(status="failed", error=str(error))
        try:
            report["failure"] = browser.ev(
                "(()=>{const r=JSON.parse(window.xlqy_render());return {session:JSON.parse("
                "window.xlqy_session_state()),dialogue:r.dialogue,map:r.map,player:r.player,"
                "last:r.last_action,nodes:r.ui_trace.nodes.filter(n=>n.id.startsWith('dialogue'))};})()"
            )
        except Exception as diagnostic_error:
            report["diagnostic_error"] = str(diagnostic_error)
        raise
    finally:
        args.out.parent.mkdir(parents=True, exist_ok=True)
        args.out.write_text(json.dumps(report, ensure_ascii=False, indent=2) + "\n")
        print(json.dumps({"status": report["status"], "account": account}))


if __name__ == "__main__":
    main()
