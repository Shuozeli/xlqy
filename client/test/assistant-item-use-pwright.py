"""Use both retained travel scrolls through the source Assistant item page."""

from __future__ import annotations

import argparse
import json
import subprocess
import uuid
from pathlib import Path

from gameplay_browser import GameBrowser
from gameplay_browser.driver import E2E_CHROME  # noqa: E402

R = "JSON.parse(window.xlqy_render())"


def create_character(browser: GameBrowser, account: str) -> None:
    browser.ev("location.reload();true")
    browser.pw("press", "Shift")
    browser.wait("window.xlqy_ready===true && document.visibilityState==='visible'")
    browser.websocket_preflight()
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
    for character in "It" + account[2:]:
        browser.pw("press", character)
    browser.click("session.character-create.confirm")
    browser.wait("JSON.parse(window.xlqy_session_state()).screen==='Game'")
    browser.ready()


def bag_item(browser: GameBrowser, name: str) -> dict:
    result = browser.ev(
        f"{R}.inventory_state.bag.find(item=>item.name==="
        + json.dumps(name, ensure_ascii=False)
        + ")"
    )
    assert result, f"missing starter bag item: {name}"
    return result


def assistant_items(browser: GameBrowser) -> None:
    if "Assistant" not in browser.ev("JSON.parse(window.xlqy_ui_state()).open"):
        browser.pw("press", "K")
    browser.wait(f"{R}.ui_trace.nodes.some(n=>n.id==='window.Assistant'&&n.visible)")
    browser.click("assistant.tab.物品助手")
    browser.wait(
        f"{R}.ui_trace.nodes.some(n=>n.id==='assistant.items.container'&&n.visible)"
    )
    browser.click("assistant.items.container")
    browser.click("assistant.items.container.1")
    browser.wait(
        f"{R}.ui_trace.nodes.some(n=>n.id==='assistant.items.container'"
        "&&n.paint?.some(p=>p.kind==='text'&&p.value==='包裹栏'))"
    )


def assistant_use(browser: GameBrowser, name: str) -> dict:
    assistant_items(browser)
    selected = bag_item(browser, name)
    row = browser.ev(
        "(()=>{const nodes="
        + R
        + ".ui_trace.nodes;const wanted="
        + json.dumps(name, ensure_ascii=False)
        + ";const node=nodes.find(n=>n.id.startsWith('assistant.items.row.')"
        "&&n.id.endsWith('.column.0')"
        "&&n.paint?.some(p=>p.kind==='text'&&p.value===wanted));"
        "if(!node)throw Error('assistant item row missing: '+wanted);return node.id;})()"
    )
    browser.click(row)
    browser.wait(
        f"{R}.ui_trace.nodes.some(n=>n.id==='assistant.items.use'"
        "&&n.visible&&n.interaction!=='disabled'"
        "&&!n.components?.interaction_disabled)"
    )
    browser.click("assistant.items.use")
    return {"item": selected, "row": row}


def render_gate(browser: GameBrowser) -> dict:
    result = browser.ev(
        "(()=>{const r="
        + R
        + ";return {map:r.map.name,map_ready:r.map.ready,player_sprite:r.player.sprite_drawn,"
        "actor_count:r.actor_count,actors:r.actor_sprites,failed:r.entities.filter(e=>"
        "!e.has_sprite||e.rendered_as!=='sprite').map(e=>({id:e.id,name:e.name,url:e.frame_url}))};})()"
    )
    assert result["map_ready"] and result["player_sprite"], result
    assert result["actors"]["failed"] == 0 and not result["failed"], result
    return result


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--work-dir", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--url", required=True)
    args = parser.parse_args()
    assert not args.out.exists(), "preserve previous evidence"
    assert not args.work_dir.exists(), "preserve task-specific browser state"
    args.out.mkdir(parents=True)
    args.work_dir.mkdir(parents=True)

    subprocess.run([E2E_CHROME, "start"], check=True, capture_output=True, text=True)
    subprocess.run([E2E_CHROME, "status"], check=True, capture_output=True, text=True)

    browser = GameBrowser(args.work_dir.resolve())
    account = "iu" + uuid.uuid4().hex[:8]
    report: dict = {
        "passed": False,
        "status": "running",
        "scope": "assistant-items-use-trial-and-land-scrolls",
        "account": account,
        "full_assistant_e2e": False,
        "runtime_approved": False,
    }
    try:
        # Arrange: an ordinary fresh account owns the starter scrolls and starts
        # in Hangzhou; no inventory, position, or map state is injected.
        browser.pw("open", args.url)
        create_character(browser, account)
        assert bag_item(browser, "试炼卷轴")["quantity"] == 1
        assert bag_item(browser, "土地卷轴")["quantity"] == 1
        report["hangzhou_before"] = render_gate(browser)

        # Act 1: select the source row and click the Assistant's 使用物品 button.
        report["trial_use"] = assistant_use(browser, "试炼卷轴")
        browser.wait(
            f"(()=>{{const r={R};return r.map.name==='试炼幻境'&&r.dialogue===null"
            "&&r.last_action?.kind==='teleport'&&r.last_action?.result==='accepted';})()"
        )
        browser.ready(expect_enemy=True)

        # Assert: the retained scroll is reusable, and the destination renders.
        assert bag_item(browser, "试炼卷轴")["quantity"] == 1
        report["trial_after"] = render_gate(browser)
        browser.pw("screenshot", "--filename", str(args.out / "01-trial-scroll.png"))

        # Act 2: use 土地卷轴 from the same source Assistant page and traverse
        # its two original dialogue stages with real pointer input.
        report["land_use"] = assistant_use(browser, "土地卷轴")
        browser.wait(
            f"(()=>{{const d={R}.dialogue;return d?.kind===2&&JSON.stringify(d.options)==="
            "JSON.stringify(['我要去华东','我要去华中']);})()"
        )
        browser.click("dialogue.choice.0")
        browser.wait(
            f"(()=>{{const d={R}.dialogue;return d?.kind===6&&d.text==='选择要去的地点'"
            "&&d.options[0]==='杭州城';})()"
        )
        browser.click("dialogue.table.row.0")
        browser.click("dialogue.table.confirm")

        # Assert: the authoritative travel result returns to the exact starter
        # position and all actor/image gates remain healthy.
        browser.wait(
            f"(()=>{{const r={R};return r.map.name==='杭州城'&&r.dialogue===null"
            "&&r.last_action?.kind==='teleport'&&r.last_action?.result==='accepted';})()"
        )
        browser.ready()
        final = browser.ev(
            f"(()=>{{const r={R};return {{map:r.map,player:r.player,last:r.last_action,"
            f"bag:r.inventory_state.bag,open:r.window.open}};}})()"
        )
        assert final["player"]["confirmed"] == [8350, 11517], final
        assert final["player"]["direction"] == 7, final
        assert bag_item(browser, "土地卷轴")["quantity"] == 1
        report["hangzhou_after"] = render_gate(browser)
        browser.pw("screenshot", "--filename", str(args.out / "02-land-scroll.png"))
        report.update(passed=True, status="passed", final=final, use_item_verified=True)
    except Exception as error:
        report.update(status="failed", error=repr(error), use_item_verified=False)
        try:
            report["failure"] = browser.ev(
                f"(()=>{{const r={R};return {{session:JSON.parse(window.xlqy_session_state()),"
                f"map:r.map,player:r.player,dialogue:r.dialogue,last:r.last_action,"
                f"items:r.ui_trace.nodes.filter(n=>n.id.startsWith('assistant.items.'))}};}})()"
            )
            browser.pw("screenshot", "--filename", str(args.out / "failure.png"))
        except Exception as diagnostic_error:  # noqa: BLE001
            report["diagnostic_error"] = repr(diagnostic_error)
        raise
    finally:
        (args.out / "report.json").write_text(
            json.dumps(report, ensure_ascii=False, indent=2) + "\n", encoding="utf-8"
        )
        try:
            browser.pw("close")
        except subprocess.CalledProcessError:
            pass
        print(json.dumps({"status": report["status"], "account": account}))


if __name__ == "__main__":
    main()
