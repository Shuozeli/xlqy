"""Real-pointer E2E for bag -> quick bar -> use -> reconnect -> bag.

The test opens one isolated account in the dedicated Chrome CDP profile. It
never mutates browser state directly: every inventory change goes through the
visible bag and quick-bar controls and must be confirmed by server snapshots.
"""

import argparse
import json
import subprocess
from pathlib import Path
from gameplay_browser.driver import E2E_CHROME, DEFAULT_CDP_ENDPOINT  # noqa: E402


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--url", required=True)
    parser.add_argument("--account", required=True)
    parser.add_argument("--character", required=True)
    parser.add_argument("--item", default="馒头")
    parser.add_argument("--bag-slot", type=int, default=0)
    parser.add_argument("--quick-slot", type=int, default=3)
    parser.add_argument("--work-dir", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    options = parser.parse_args()
    assert 0 <= options.quick_slot < 5
    assert not options.out.exists(), "preserve old evidence"
    options.work_dir.mkdir(parents=True, exist_ok=True)

    def run(*command: str) -> str:
        return subprocess.run(
            [*command],
            cwd=options.work_dir,
            capture_output=True,
            text=True,
            check=True,
        ).stdout.strip()

    def pw(*command: str) -> str:
        return run("pwright", "--cdp", DEFAULT_CDP_ENDPOINT, *command)

    def evaluate(expression: str):
        return json.loads(pw("eval", expression))

    def wait(expression: str, timeout: str = "30000") -> None:
        pw("wait-until", expression, "--timeout", timeout)

    def click(identifier: str, *, secondary: bool = False) -> None:
        coordinates = evaluate(
            "(() => {"
            "const r=JSON.parse(window.xlqy_render());"
            f"const n=r.ui_trace.nodes.find(n=>n.id==={json.dumps(identifier)});"
            "if(!n?.visible||!n.rect)throw Error('missing visible control');"
            "const b=document.querySelector('#game').getBoundingClientRect();"
            "const s=Math.min(b.width/800,b.height/600);"
            "return [Math.round(b.left+(b.width-800*s)/2+(n.rect.x+n.rect.width/2)/100*s),"
            "Math.round(b.top+(b.height-600*s)/2+(n.rect.y+n.rect.height/2)/100*s)];"
            "})()"
        )
        x, y = map(str, coordinates)
        pw("hover-at", x, y)
        pw(
            "eval",
            "new Promise(resolve=>requestAnimationFrame(()=>requestAnimationFrame(()=>resolve(true))))",
        )
        command = ["click-at", x, y]
        if secondary:
            command += ["--button", "right"]
        pw(*command)

    def loaded_icon(identifier: str, expected_asset: str) -> dict:
        wait(
            "(()=>{const n=JSON.parse(window.xlqy_render()).ui_trace.nodes.find(n=>n.id==="
            + json.dumps(identifier)
            + ");return n?.visible===true&&n.components?.image_present===true"
            "&&n.components?.image_asset_state==='Loaded'"
            "&&decodeURIComponent(n.components?.image_path??'').endsWith("
            + json.dumps("/asset/" + expected_asset)
            + ")&&n.paint?.some(p=>p.asset_id==="
            + json.dumps(expected_asset)
            + ");})()"
        )
        return evaluate(
            "(()=>{const n=JSON.parse(window.xlqy_render()).ui_trace.nodes.find(n=>n.id==="
            + json.dumps(identifier)
            + ");return {id:n.id,visible:n.visible,image_present:n.components.image_present,"
            "image_asset_state:n.components.image_asset_state,image_path:n.components.image_path,"
            "rendered_asset:n.paint.find(p=>p.asset_id)?.asset_id??null};})()"
        )

    quick_node = f"hud.quick-item.{options.quick_slot}"
    quick_paint = (
        "JSON.parse(window.xlqy_render()).ui_trace.nodes"
        f".find(n=>n.id==={json.dumps(quick_node)}).paint"
        ".find(p=>p.kind==='item_slot')"
    )
    bag = "JSON.parse(window.xlqy_render()).inventory_state.bag"
    history = "JSON.parse(window.xlqy_action_history(0)).events"
    receipt = {
        "status": "running",
        "scenario": "real pointer bag-to-quick-use-reconnect-roundtrip",
        "steps": [],
    }

    run(E2E_CHROME, "start")
    run(E2E_CHROME, "status")
    try:
        pw("open", options.url)

        # Arrange: fail before interaction unless this exact declarative world,
        # rendered player and empty destination slot are authoritative.
        wait(
            "(() => {"
            "const s=JSON.parse(window.xlqy_session_state());"
            "const r=JSON.parse(window.xlqy_render());"
            f"return s.screen==='Game'&&s.account==={json.dumps(options.account)}"
            f"&&r.hud?.name==={json.dumps(options.character)}"
            "&&r.frame_rendered===true&&r.map?.ready===true"
            "&&r.map.background?.failed===0&&r.map.textures?.failed===0"
            "&&r.player?.sprite_drawn===true&&r.actor_sprites?.failed===0;"
            "})()",
            "120000",
        )
        assert evaluate(quick_paint + ".item_id") is None
        assert evaluate("JSON.parse(window.xlqy_render()).hud.thew") == 0
        if "Inventory" not in evaluate("JSON.parse(window.xlqy_ui_state()).open"):
            pw("press", "E")
        wait("JSON.parse(window.xlqy_ui_state()).open.includes('Inventory')")
        before = evaluate(bag)
        item = next(
            entry
            for entry in before
            if entry["index"] == options.bag_slot and entry["name"] == options.item
        )
        assert item["quantity"] == 3
        bag_icon_before = loaded_icon(
            f"inventory.bag.{options.bag_slot}.icon", item["icon"]
        )
        receipt.update(
            account=options.account,
            character=options.character,
            before=before,
            item=item,
            icons={"bag_before": bag_icon_before},
        )

        # Act: place the actual bag stack into the visible empty quick slot.
        click(f"inventory.bag.{options.bag_slot}")
        wait("JSON.parse(window.xlqy_ui_state()).carried!==null")
        click(quick_node)

        # Assert: the authoritative bag and quick containers agree on identity.
        wait(quick_paint + ".item_id===" + json.dumps(options.item))
        assert not any(entry["index"] == options.bag_slot for entry in evaluate(bag))
        assert evaluate(quick_paint + ".quantity") == 3
        assert evaluate(quick_paint + ".icon_id") == item["icon"]
        assert evaluate("JSON.parse(window.xlqy_ui_state()).carried") is None
        receipt["icons"]["quick_placed"] = loaded_icon(
            f"{quick_node}.icon", item["icon"]
        )
        receipt["steps"].append({"placed": evaluate(quick_paint)})

        # Act: the secondary button uses one quick item (Status.cpp
        # ItemMouseDown, b76947121); the primary button would pick it up.
        action_seq = evaluate("JSON.parse(window.xlqy_render()).last_action_seq")
        click(quick_node, secondary=True)

        # Assert: one authoritative unit was consumed and correlated as ItemUse.
        wait(
            "(() => {"
            "const r=JSON.parse(window.xlqy_render());"
            f"const q={quick_paint};"
            f"return r.last_action_seq>{action_seq}&&q.item_id==={json.dumps(options.item)}"
            "&&q.quantity===2"
            f"&&{history}.some(e=>e.kind==='item_use'&&e.result==='accepted'"
            f"&&e.item_name==={json.dumps(options.item)}&&e.quantity===1);"
            "})()"
        )
        used = evaluate(
            "(() => {const r=JSON.parse(window.xlqy_render());"
            f"return {{quick:{quick_paint},thew:r.hud.thew,"
            f"action:{history}.filter(e=>e.kind==='item_use').at(-1)}};}})()"
        )
        receipt["steps"].append({"used": used})

        # Act: a real browser reload creates a fresh client session.
        pw("reload")
        wait(
            "(() => {const s=JSON.parse(window.xlqy_session_state());"
            "const r=JSON.parse(window.xlqy_render());"
            f"return s.screen==='Game'&&s.account==={json.dumps(options.account)}"
            f"&&r.hud?.name==={json.dumps(options.character)}&&r.player?.sprite_drawn===true"
            f"&&{quick_paint}.item_id==={json.dumps(options.item)}"
            f"&&{quick_paint}.quantity===2;}})()",
            "120000",
        )
        if "Inventory" not in evaluate("JSON.parse(window.xlqy_ui_state()).open"):
            pw("press", "E")
        wait("JSON.parse(window.xlqy_ui_state()).open.includes('Inventory')")
        receipt["icons"]["quick_reconnected"] = loaded_icon(
            f"{quick_node}.icon", item["icon"]
        )

        # Act: pick the persisted quick stack up with a primary click and
        # return it to the original empty bag slot with a primary click.
        click(quick_node)
        wait("JSON.parse(window.xlqy_ui_state()).carried!==null")
        click(f"inventory.bag.{options.bag_slot}")

        # Assert: no duplicate or loss remains across either container.
        wait(quick_paint + ".item_id===null")
        after = evaluate(bag)
        returned = next(entry for entry in after if entry["index"] == options.bag_slot)
        assert returned["name"] == options.item
        assert returned["quantity"] == 2
        assert returned["icon"] == item["icon"]
        assert sum(entry["quantity"] for entry in after if entry["name"] == options.item) == 2
        receipt["icons"]["bag_returned"] = loaded_icon(
            f"inventory.bag.{options.bag_slot}.icon", item["icon"]
        )
        receipt["steps"].append({"reconnected_and_returned": returned})

        screenshot = options.out.with_suffix(".png")
        pw("screenshot", "--filename", str(screenshot))
        receipt.update(
            status="passed",
            after=after,
            screenshot=str(screenshot),
            wasm=evaluate(
                "performance.getEntriesByType('resource').map(r=>r.name)"
                ".filter(n=>n.endsWith('.wasm'))"
            ),
        )
    except Exception as error:
        receipt.update(status="failed", error=str(error))
        try:
            receipt["failure_state"] = evaluate(
                "(()=>{const r=JSON.parse(window.xlqy_render());"
                "return {session:JSON.parse(window.xlqy_session_state()),"
                "quick:r.ui_trace.nodes.filter(n=>/^hud\\.quick-item\\.[0-4]$/.test(n.id))"
                ".map(n=>n.paint),bag:r.inventory_state?.bag,"
                # A hint card over the slot would take the click.
                "slot_and_hint:r.ui_trace.nodes.filter(n=>/^hud\\.quick-item\\.[0-4](\\.tooltip)?$/.test(n.id))"
                ".map(n=>[n.id,n.rect]),"
                "carried:JSON.parse(window.xlqy_ui_state()).carried,"
                "last:r.last_action,history:JSON.parse(window.xlqy_action_history(0))};})()"
            )
        except Exception:
            pass
        raise
    finally:
        options.out.parent.mkdir(parents=True, exist_ok=True)
        options.out.write_text(json.dumps(receipt, ensure_ascii=False, indent=2) + "\n")
        try:
            pw("close")
        except Exception:
            pass
        print(json.dumps({"status": receipt["status"], "steps": receipt["steps"]}, ensure_ascii=False))


if __name__ == "__main__":
    main()
