"""Prove a real equipped pet consumes its own namespaced sheet route.

The source pet 大猩猩 and enemy 无支祁 share a legacy sheet stem. This test
buys the pet from the original 杭州城 shop, equips it through ordinary UI, and
requires the rendered Bevy sprite to use the pet route rather than the enemy
route. It never injects a pet into game state.
"""

from __future__ import annotations

import argparse
import hashlib
import importlib.util
import json
import subprocess
import uuid
from pathlib import Path
from urllib.parse import parse_qs, urlsplit
from urllib.request import urlopen

from gameplay_browser import GameBrowser
from gameplay_browser.driver import E2E_CHROME  # noqa: E402


STEM = "00baff85d5a8acab5b70"
PET_ITEM_ID = "item/7b474d964c3e0514"
PET_CHR = "/char/动物/092.chr"
R = "JSON.parse(window.xlqy_render())"


def load_module(filename: str, name: str):
    path = Path(__file__).with_name(filename)
    spec = importlib.util.spec_from_file_location(name, path)
    if spec is None or spec.loader is None:
        raise RuntimeError(f"cannot load {path}")
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def verified_sheet(asset_base: str, category: str, expected_path: Path) -> dict:
    expected = expected_path.read_bytes()
    url = f"{asset_base.rstrip('/')}/sheet/{category}/{STEM}"
    with urlopen(url, timeout=30) as response:
        served = response.read()
        content_type = response.headers.get_content_type()
        status = response.status
    assert status == 200 and content_type == "image/png", (url, status, content_type)
    assert served == expected, f"{url} does not serve {expected_path}"
    return {
        "url": url,
        "sha256": hashlib.sha256(served).hexdigest(),
        "bytes": len(served),
        "content_type": content_type,
    }


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--url", required=True)
    parser.add_argument("--asset-base", required=True)
    parser.add_argument("--bundle", type=Path, required=True)
    parser.add_argument("--work-dir", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    args = parser.parse_args()
    bundle = args.bundle.resolve()
    work_dir = args.work_dir.resolve()
    out = args.out.resolve()
    assert bundle.is_dir() and not work_dir.exists() and not out.exists()
    work_dir.mkdir(parents=True)
    out.parent.mkdir(parents=True, exist_ok=True)

    catalogue = json.loads(
        (bundle / "server-root/data/pets/catalogue.json").read_text()
    )
    matches = [pet for pet in catalogue["pets"] if pet["id"] == PET_ITEM_ID]
    assert len(matches) == 1 and matches[0]["character"]["virtual_path"] == PET_CHR
    pet_sheet = verified_sheet(
        args.asset_base,
        "pets",
        bundle / f"server-root/assets/pets/sheets/{STEM}.png",
    )
    enemy_sheet = verified_sheet(
        args.asset_base,
        "enemies",
        bundle / f"server-root/assets/enemies/sheets/{STEM}.png",
    )
    assert pet_sheet["sha256"] != enemy_sheet["sha256"], "collision fixture lost"

    subprocess.run([E2E_CHROME, "start"], check=True, capture_output=True, text=True)
    chrome_status = subprocess.run(
        [E2E_CHROME, "status"], check=True, capture_output=True, text=True
    ).stdout.strip()
    browser = GameBrowser(work_dir)
    shop_test = load_module("assistant-item-operations-pwright.py", "pet_shop_flow")
    selection = load_module("asset-selection-pwright.py", "pet_selection_flow")
    account = "ps" + uuid.uuid4().hex[:8]
    report: dict[str, object] = {
        "passed": False,
        "scope": "ordinary shop purchase and pet equip in real Chrome, actual Bevy sprite",
        "url": args.url,
        "asset_base": args.asset_base,
        "bundle": str(bundle),
        "chrome": chrome_status,
        "account": account,
        "source_pet": {"id": PET_ITEM_ID, "name": matches[0]["name"], "chr": PET_CHR},
        "category_sheets": {"pets": pet_sheet, "enemies": enemy_sheet},
    }
    opened = False
    try:
        # Arrange: create a normal test character and require the complete
        # player/map/actor render gate before shopping.
        browser.pw("open", args.url)
        opened = True
        browser.wait("window.xlqy_ready===true&&document.visibilityState==='visible'")
        shop_test.create_character(browser, account)
        report["world"] = shop_test.gate_world(browser)
        owner = browser.ev(R + ".player.name")
        shop = shop_test.select_shop(browser, 2, "宠物")
        assert shop["shop_id"] == "normal/杭州城/宠物"
        assert {"Shop", "Assistant"}.issubset(
            browser.ev("JSON.parse(window.xlqy_ui_state()).open")
        )
        # The Assistant remains above the shop and covers this item. Close
        # its real title control; the independently opened shop stays open,
        # matching the original always-on-top Assistant tool window.
        browser.click("assistant.title.close")
        browser.wait(
            "(()=>{const open=JSON.parse(window.xlqy_ui_state()).open;"
            "return open.includes('Shop')&&!open.includes('Assistant');})()"
        )
        listing = [item for item in shop["items"] if item["item_id"] == PET_ITEM_ID]
        assert len(listing) == 1 and listing[0]["item_name"] == "大猩猩"
        report["shop_listing"] = listing[0]
        report["pet_item_node"] = browser.ev(
            R + ".ui_trace.nodes.find(n=>n.id==='shop.item." + PET_ITEM_ID + "')"
        )
        browser.pw("screenshot", "--filename", str(out.with_suffix(".png")))

        # Act: use the original shop purchase and normal inventory equipment
        # UI. No test command alters the pet, item, or sprite state.
        browser.click(f"shop.item.{PET_ITEM_ID}")
        report["after_pet_click"] = browser.ev(
            "(()=>{const r=" + R + ",u=JSON.parse(window.xlqy_ui_state());"
            "return {modal:u.modal,shop:r.window.shop?.shop_id,"
            "listing:r.window.shop?.items.find(i=>i.item_id==='" + PET_ITEM_ID + "'),"
            "last_action:r.last_action,chat:r.chat?.slice(-3)};})()"
        )
        # Non-stackable pets use the source purchase confirmation, unlike
        # stackable medicine items which use a quantity input.
        browser.wait(
            "JSON.parse(window.xlqy_ui_state()).modal==="
            + json.dumps("Confirm:确定要购买这件物品吗？", ensure_ascii=False)
        )
        browser.click("modal.confirm")
        browser.wait(R + ".inventory_state.bag.some(i=>i.definition_id==='" + PET_ITEM_ID + "')")
        purchased = browser.ev(
            R + ".inventory_state.bag.find(i=>i.definition_id==='" + PET_ITEM_ID + "')"
        )
        assert purchased["name"] == "大猩猩" and purchased["quantity"] == 1
        report["purchased"] = purchased
        browser.click("window.Shop.close")
        if "Assistant" in browser.ev("JSON.parse(window.xlqy_ui_state()).open"):
            browser.click("window.Assistant.close")
        transfer = selection.unequip_starter_pet(browser, owner)
        report["old_pet_unequipped"] = transfer["item"]["name"]
        selection.window(browser, "Inventory", "hud.action.inventory")
        browser.click(f"inventory.bag.{purchased['index']}")
        browser.wait(selection.CARRIED_ITEM)
        browser.click("inventory.equip.9")
        browser.wait(
            "!" + selection.CARRIED_ITEM + "&&" + R
            + ".inventory_state.equip.some(i=>i.index===9&&i.definition_id==='"
            + PET_ITEM_ID + "')"
        )
        selection.window(browser, "Inventory", "window.Inventory.close", False)

        # Assert the pet is actually rendered from the pet namespace. This is
        # stronger than proving both URL handlers return the right bytes.
        browser.wait(
            "(()=>{const r=" + R + ",e=r.entities.find(e=>e.id==='entity/pet/'"
            "+r.player.name);return e?.chr_file?.toLowerCase()==='" + PET_CHR + "'"
            "&&e.has_sprite&&e.rendered_as==='sprite'"
            "&&e.sprite_crop?.rect_in_bounds===true"
            "&&e.texture_url?.includes('/sheet/pets/" + STEM + "')"
            "&&e.frame_url?.includes('/sprite/pets/" + STEM + "')"
            "&&r.actor_sprites.failed===0;})()"
        )
        rendered = browser.ev(
            "(()=>{const r=" + R + ";return {pet:r.entities.find(e=>"
            "e.id==='entity/pet/'+r.player.name),equip:r.inventory_state.equip.find(i=>"
            "i.index===9),actor_sprites:r.actor_sprites,resource_urls:"
            "performance.getEntriesByType('resource').map(e=>e.name).filter(u=>"
            "u.includes('/sheet/pets/" + STEM + "'))};})()"
        )
        assert rendered["pet"]["name"] == "大猩猩"
        assert rendered["equip"]["definition_id"] == PET_ITEM_ID
        query = parse_qs(urlsplit("http://" + rendered["pet"]["frame_url"]).query)
        direction, frame, width, height, columns, rows = (
            int(query[key][0]) for key in ("d", "f", "fw", "fh", "cols", "rows")
        )
        assert 0 <= direction < rows and 0 <= frame < columns
        crop = rendered["pet"]["sprite_crop"]
        assert crop["rect"] == [
            frame * width,
            direction * height,
            (frame + 1) * width,
            (direction + 1) * height,
        ], (crop, query)
        assert crop["texture_size"] == [columns * width, rows * height]
        report["rendered"] = rendered
        final_screenshot = out.with_name(out.stem + "-rendered.png")
        browser.pw("screenshot", "--filename", str(final_screenshot))
        report["rendered_screenshot"] = str(final_screenshot)
        report["passed"] = True
    except Exception as error:
        report["error"] = repr(error)
        if opened:
            try:
                report["failure_ui"] = browser.ev(
                    "(()=>{const r=" + R + ",u=JSON.parse(window.xlqy_ui_state());"
                    "return {modal:u.modal,open:u.open,shop:r.window.shop?.shop_id,"
                    "listing:r.window.shop?.items.find(i=>i.item_id==='" + PET_ITEM_ID + "'),"
                    "node:r.ui_trace.nodes.find(n=>n.id==='shop.item." + PET_ITEM_ID + "'),"
                    "last_action:r.last_action,chat:r.chat?.slice(-3)};})()"
                )
            except Exception as diagnostic_error:
                report["failure_diagnostic_error"] = repr(diagnostic_error)
        raise
    finally:
        out.write_text(json.dumps(report, ensure_ascii=False, indent=2) + "\n")
        if opened and report["passed"]:
            browser.pw("close")


if __name__ == "__main__":
    main()
