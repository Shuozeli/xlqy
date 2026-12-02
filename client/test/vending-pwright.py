"""Two-player vending journey through dedicated Chrome CDP and Pwright."""

from __future__ import annotations

import argparse
import json
import subprocess
from pathlib import Path

from gameplay_browser import GameBrowser
from gameplay_browser.driver import E2E_CHROME  # noqa: E402


def inventory_has(render: dict, name: str, quantity: int) -> bool:
    inventory = render.get("inventory_state") or render
    return any(
        item.get("name") == name and item.get("quantity") == quantity
        for item in inventory.get("bag") or []
    )


def assess(checkpoints: dict, actions: list[dict]) -> dict:
    listed = checkpoints.get("listed") or {}
    started = checkpoints.get("started") or {}
    buyer_view = checkpoints.get("buyer_view") or {}
    modal = checkpoints.get("purchase_modal") or {}
    purchased = checkpoints.get("purchased") or {}
    backpack = checkpoints.get("backpack") or {}
    stopped = checkpoints.get("stopped") or {}
    modal_nodes = {node["id"]: node for node in modal.get("nodes") or []}
    modal_panel = modal_nodes.get("modal") or {}
    modal_input = modal_nodes.get("modal.input") or {}
    confirm = modal_nodes.get("modal.confirm") or {}
    cancel = modal_nodes.get("modal.cancel") or {}
    seller_purchase = purchased.get("seller") or {}
    buyer_purchase = purchased.get("buyer") or {}
    checks = {
        "two_source_listings": len((listed.get("vending") or {}).get("sale") or []) == 2,
        "source_prices_and_advertisement": {
            item.get("slot"): item.get("unit_price")
            for item in ((buyer_view.get("seller") or {}).get("listings") or [])
        }
        == {0: 5000, 5: 120000}
        and (buyer_view.get("seller") or {}).get("advertisement") == "HAOHUO"
        and (listed.get("vending") or {}).get("advertisement") == "HAOHUO",
        "seller_enters_source_vending_pose": started.get("player_action") == "打坐"
        and (started.get("local_sign") or {}).get("advertisement") == "HAOHUO",
        "buyer_observes_source_sign": any(
            sign.get("name") == "摊主甲"
            and sign.get("background_visible")
            and sign.get("text_visible")
            and (sign.get("logical_rect") or {}).get("width") == 119
            and (sign.get("logical_rect") or {}).get("height") == 19
            for sign in started.get("buyer_signs") or []
        ),
        "source_purchase_modal_geometry": modal_panel.get("image_asset_state") == "Loaded"
        and "panel-input_f000.png" in (modal_panel.get("image_path") or "")
        and modal_panel.get("paint_rect")
        == {"x": 30000, "y": 25000, "width": 20100, "height": 10900}
        and modal_input.get("paint_rect")
        == {"x": 34300, "y": 28400, "width": 10800, "height": 1300}
        and confirm.get("image_asset_state") == "Loaded"
        and cancel.get("image_asset_state") == "Loaded",
        "partial_stack_purchase_is_atomic": buyer_purchase.get("gold") == 40000
        and buyer_purchase.get("cursor") is None
        and inventory_has(buyer_purchase, "馒头", 2)
        and any(
            item.get("slot") == 0 and item.get("quantity") == 1
            for item in (buyer_purchase.get("seller_listings") or [])
        )
        and 19998 <= (seller_purchase.get("gold") or -1) <= 20000
        and any(
            item.get("name") == "馒头" and item.get("quantity") == 1
            for item in (seller_purchase.get("sale") or [])
        ),
        "purchased_item_visible_in_backpack": backpack.get("inventory_open") is True
        and backpack.get("bag_semantic") is True
        and inventory_has(backpack, "馒头", 2),
        "stall_stop_removes_world_sign": stopped.get("seller_local_sign") is None
        and not any(
            sign.get("name") == "摊主甲" for sign in stopped.get("buyer_signs") or []
        ),
        "real_pointer_and_keyboard_only": len(actions) >= 15
        and all(action.get("driver") == "pwright-cdp" for action in actions)
        and any(action.get("button") == "right" for action in actions)
        and sum("typed" in action for action in actions) >= 4,
    }
    return {"passed": all(checks.values()), "checks": checks}


def render(browser: GameBrowser) -> dict:
    return browser.ev("JSON.parse(window.xlqy_render())")


def transport(browser: GameBrowser) -> dict:
    return json.loads(browser.ev("window.xlqy_transport_history(0)"))


def ready(browser: GameBrowser, character: str) -> None:
    browser.wait(
        "(()=>{const s=JSON.parse(window.xlqy_session_state()),"
        "r=JSON.parse(window.xlqy_render());"
        f"return window.xlqy_ready===true&&s.screen==='Game'&&r.hud?.name==={json.dumps(character)};}})()"
    )
    browser.ready()


def activate(browser: GameBrowser) -> None:
    browser.activate()


def click(
    browser: GameBrowser,
    identifier: str,
    actions: list[dict],
    *,
    button: str = "left",
) -> None:
    activate(browser)
    browser.click(identifier, secondary=button == "right")
    actions.append(
        {
            "driver": "pwright-cdp",
            "kind": "semantic-pointer",
            "target": identifier,
            "button": button,
        }
    )


def type_modal(
    browser: GameBrowser, value: str, actions: list[dict], *, confirm: bool = True
) -> None:
    browser.wait(
        "JSON.parse(window.xlqy_render()).semantic_ids.includes('modal.input')"
    )
    click(browser, "modal.input", actions)
    for _ in range(24):
        browser.pw("press", "Backspace")
    for character in value:
        browser.pw("press", character)
    actions.append(
        {
            "driver": "pwright-cdp",
            "kind": "keyboard",
            "target": "modal.input",
            "typed": value,
        }
    )
    if confirm:
        click(browser, "modal.confirm", actions)


def click_world_sign(
    browser: GameBrowser, seller_name: str, actions: list[dict]
) -> None:
    activate(browser)
    x, y = browser.ev(
        "(()=>{const r=JSON.parse(window.xlqy_render()),s=(r.vending_signs??[])"
        ".find(v=>v.name==="
        + json.dumps(seller_name)
        + ");if(!s?.logical_rect)throw Error('missing vending sign');"
        "const q=s.logical_rect,c=document.querySelector('#game').getBoundingClientRect(),"
        "z=Math.min(c.width/800,c.height/600);return [Math.round(c.left+(c.width-800*z)/2+"
        "(q.x+q.width/2)*z),Math.round(c.top+(c.height-600*z)/2+(q.y+q.height/2)*z)];})()"
    )
    browser.pw("hover-at", str(x), str(y))
    browser.ev(
        "new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(()=>r(true))))"
    )
    browser.wait(
        "(JSON.parse(window.xlqy_render()).vending_signs??[]).some(v=>v.name==="
        + json.dumps(seller_name)
        + "&&v.hovered&&v.text_color==='yellow')"
    )
    browser.pw("click-at", str(x), str(y), "--button", "left")
    actions.append(
        {
            "driver": "pwright-cdp",
            "kind": "world-sign-pointer",
            "target": seller_name,
            "button": "left",
            "point": [x, y],
        }
    )


def screenshot(browser: GameBrowser, folder: Path, name: str) -> None:
    activate(browser)
    browser.pw("screenshot", "--filename", str((folder / f"{name}.png").resolve()))


def inventory_projection(value: dict) -> dict:
    inventory = value.get("inventory_state") or {}
    return {
        "bag": inventory.get("bag") or [],
        "cursor": inventory.get("cursor"),
    }


def purchase_projection(value: dict, *, seller: bool) -> dict:
    projection = inventory_projection(value)
    projection["gold"] = (value.get("hud") or {}).get("gold")
    vending = value.get("vending_state") or {}
    if seller:
        projection["sale"] = (value.get("inventory_state") or {}).get("sale") or []
    else:
        projection["seller_listings"] = (vending.get("seller") or {}).get(
            "listings"
        ) or []
    return projection


def modal_projection(value: dict) -> dict:
    nodes = []
    for node in (value.get("ui_trace") or {}).get("nodes") or []:
        if node.get("id") == "modal" or (node.get("id") or "").startswith("modal."):
            components = node.get("components") or {}
            nodes.append(
                {
                    "id": node.get("id"),
                    "rect": node.get("rect"),
                    "image_path": components.get("image_path"),
                    "image_asset_state": components.get("image_asset_state"),
                    "paint_rect": components.get("resolved_paint_rect"),
                    "hit_rect": components.get("resolved_hit_rect"),
                    "text": components.get("text_value"),
                }
            )
    return {"nodes": nodes}


def close(browser: GameBrowser) -> None:
    try:
        activate(browser)
        browser.pw("close")
    except Exception:  # noqa: BLE001, S110 - retain the primary result
        pass


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--seller-url", required=True)
    parser.add_argument("--buyer-url", required=True)
    parser.add_argument("--work-dir", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    options = parser.parse_args()
    assert not options.out.exists(), "preserve prior vending evidence"
    options.out.parent.mkdir(parents=True, exist_ok=True)
    seller_dir = options.work_dir / "seller"
    buyer_dir = options.work_dir / "buyer"
    seller_dir.mkdir(parents=True, exist_ok=True)
    buyer_dir.mkdir(parents=True, exist_ok=True)
    subprocess.run([E2E_CHROME, "start"], check=True, capture_output=True, text=True)
    subprocess.run([E2E_CHROME, "status"], check=True, capture_output=True, text=True)

    seller = GameBrowser(seller_dir)
    buyer = GameBrowser(buyer_dir)
    checkpoints: dict = {}
    actions: list[dict] = []
    report = {"status": "running", "scenario": "vending-two-player-purchase"}
    try:
        seller.pw("open", options.seller_url)
        ready(seller, "摊主甲")
        buyer.pw("open", options.buyer_url)
        ready(buyer, "买家乙")

        click(seller, "hud.action.inventory", actions)
        click(seller, "inventory.bag.0", actions)
        click(seller, "inventory.vending", actions)
        click(seller, "vending.slot.0", actions)
        click(seller, "inventory.bag.1", actions)
        click(seller, "vending.slot.5", actions)
        seller.wait(
            "(JSON.parse(window.xlqy_render()).inventory_state?.sale??[]).length===2"
        )
        click(seller, "vending.slot.0", actions, button="right")
        type_modal(seller, "5000", actions)
        click(seller, "vending.slot.5", actions, button="right")
        type_modal(seller, "120000", actions)
        click(seller, "vending.advertisement", actions)
        type_modal(seller, "HAOHUO", actions)
        # The advertisement is server-authoritative: read it after the reply.
        seller.wait(
            "JSON.parse(window.xlqy_render()).vending_state?.advertisement==='HAOHUO'"
        )
        listed_render = render(seller)
        checkpoints["listed"] = {
            "vending": {
                "sale": (listed_render.get("inventory_state") or {}).get("sale") or [],
                "advertisement": (listed_render.get("vending_state") or {}).get(
                    "advertisement"
                ),
            }
        }
        screenshot(seller, options.out.parent, "00-listed")

        click(seller, "vending.toggle", actions)
        seller.wait(
            "(()=>{const r=JSON.parse(window.xlqy_render());return "
            "r.vending_state?.on_sale===true&&r.player?.action==='打坐'&&"
            "r.local_vending_sign?.advertisement==='HAOHUO';})()"
        )
        # Chrome suspends requestAnimationFrame for a background tab even
        # though its WebSocket callback continues to update the typed world.
        # Bring the observing client forward before asserting rendered state.
        activate(buyer)
        buyer.wait(
            "(JSON.parse(window.xlqy_render()).vending_signs??[]).some(v=>"
            "v.name==='摊主甲'&&v.background_visible&&v.text_visible&&"
            "v.advertisement==='HAOHUO')"
        )
        seller_started = render(seller)
        buyer_started = render(buyer)
        checkpoints["started"] = {
            "player_action": (seller_started.get("player") or {}).get("action"),
            "local_sign": seller_started.get("local_vending_sign"),
            "buyer_signs": buyer_started.get("vending_signs") or [],
        }
        screenshot(buyer, options.out.parent, "01-stall-started")

        click_world_sign(buyer, "摊主甲", actions)
        buyer.wait(
            "(JSON.parse(window.xlqy_render()).vending_state?.seller?.listings??[])"
            ".length===2"
        )
        checkpoints["buyer_view"] = {
            "seller": (render(buyer).get("vending_state") or {}).get("seller")
        }
        click(buyer, "vending.slot.0", actions)
        buyer.wait(
            "['modal','modal.input','modal.confirm','modal.cancel'].every(id=>"
            "JSON.parse(window.xlqy_render()).semantic_ids.includes(id))"
        )
        checkpoints["purchase_modal"] = modal_projection(render(buyer))
        screenshot(buyer, options.out.parent, "02-purchase-modal")
        type_modal(buyer, "2", actions)
        buyer.wait(
            "(()=>{const r=JSON.parse(window.xlqy_render()),i=r.inventory_state;return "
            "r.hud?.gold===40000&&i?.cursor==null&&(i?.bag??[]).some(v=>"
            "v.name==='馒头'&&v.quantity===2)&&(r.vending_state?.seller?.listings??[])"
            ".some(v=>v.slot===0&&v.quantity===1);})()"
        )
        activate(seller)
        seller.wait(
            "(()=>{const r=JSON.parse(window.xlqy_render()),g=r.hud?.gold;return "
            "g>=19998&&g<=20000&&(r.inventory_state?.sale??[]).some(v=>"
            "v.name==='馒头'&&v.quantity===1);})()"
        )
        activate(buyer)
        checkpoints["purchased"] = {
            "buyer": purchase_projection(render(buyer), seller=False),
            "seller": purchase_projection(render(seller), seller=True),
        }
        screenshot(buyer, options.out.parent, "03-purchased")

        click(buyer, "vending.close", actions)
        click(buyer, "hud.action.inventory", actions)
        buyer.wait(
            "(()=>{const r=JSON.parse(window.xlqy_render());return "
            "r.window?.open?.includes('Inventory')&&r.semantic_ids?.includes('inventory.bag.0')&&"
            "(r.inventory_state?.bag??[]).some(v=>v.name==='馒头'&&v.quantity===2);})()"
        )
        backpack_render = render(buyer)
        checkpoints["backpack"] = {
            **inventory_projection(backpack_render),
            "inventory_open": "Inventory"
            in ((backpack_render.get("window") or {}).get("open") or []),
            "bag_semantic": "inventory.bag.0"
            in (backpack_render.get("semantic_ids") or []),
        }
        screenshot(buyer, options.out.parent, "04-backpack")

        click(seller, "vending.toggle", actions)
        seller.wait("JSON.parse(window.xlqy_render()).vending_state?.on_sale===false")
        activate(buyer)
        buyer.wait(
            "!(JSON.parse(window.xlqy_render()).vending_signs??[])"
            ".some(v=>v.name==='摊主甲')"
        )
        checkpoints["stopped"] = {
            "seller_local_sign": render(seller).get("local_vending_sign"),
            "buyer_signs": render(buyer).get("vending_signs") or [],
        }
        screenshot(seller, options.out.parent, "05-stopped")

        result = assess(checkpoints, actions)
        report.update(
            status="passed" if result["passed"] else "failed",
            passed=result["passed"],
            checks=result["checks"],
            checkpoints=checkpoints,
            actions=actions,
        )
        assert result["passed"], result["checks"]
    except Exception as error:
        report.update(
            status="failed",
            passed=False,
            error=repr(error),
            checkpoints=checkpoints,
            actions=actions,
        )
        for role, browser in (("seller", seller), ("buyer", buyer)):
            try:
                report[f"failure_{role}"] = render(browser)
                report[f"failure_{role}_transport"] = transport(browser)
                screenshot(browser, options.out.parent, f"failure-{role}")
            except Exception as capture_error:  # noqa: BLE001
                report[f"failure_{role}_capture_error"] = repr(capture_error)
        raise
    finally:
        options.out.write_text(
            json.dumps(report, ensure_ascii=False, indent=2) + "\n"
        )
        close(seller)
        close(buyer)
        print(
            json.dumps(
                {"status": report["status"], "checks": report.get("checks")},
                ensure_ascii=False,
            )
        )


if __name__ == "__main__":
    main()
