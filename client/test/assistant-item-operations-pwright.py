"""Exercise the original Assistant item-shop, sale, storage, and ranking flow."""

from __future__ import annotations

import argparse
import json
import subprocess
import uuid
from pathlib import Path

from gameplay_browser import GameBrowser
from gameplay_browser.driver import E2E_CHROME  # noqa: E402

R = "JSON.parse(window.xlqy_render())"
SHOP_TITLES = [
    "布料",
    "菜店",
    "宠物",
    "当铺",
    "符纸",
    "护腕",
    "酒楼",
    "客栈",
    "粮店",
    "帽子",
    "佩戴",
    "肉铺",
    "丝线",
    "武器",
    "鞋子",
    "药铺",
    "衣服",
    "杂货",
    "坐骑",
]


def create_character(browser: GameBrowser, account: str) -> None:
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
    for character in "Io" + account[2:]:
        browser.pw("press", character)
    browser.click("session.character-create.confirm")
    browser.wait("JSON.parse(window.xlqy_session_state()).screen==='Game'")
    browser.ready()


def open_assistant_items(browser: GameBrowser) -> None:
    if "Assistant" not in browser.ev("JSON.parse(window.xlqy_ui_state()).open"):
        browser.pw("press", "K")
    browser.wait(f"{R}.ui_trace.nodes.some(n=>n.id==='window.Assistant'&&n.visible)")
    browser.click("assistant.tab.物品助手")
    browser.wait(
        f"{R}.ui_trace.nodes.some(n=>n.id==='assistant.items.container'&&n.visible)"
    )


def click_visible(browser: GameBrowser, identifier: str) -> None:
    browser.wait(
        f"{R}.ui_trace.nodes.some(n=>n.id==="
        + json.dumps(identifier, ensure_ascii=False)
        + "&&n.visible&&n.rect&&(!n.clip_rect||(n.rect.x+n.rect.width/2>=n.clip_rect.x"
        "&&n.rect.x+n.rect.width/2<=n.clip_rect.x+n.clip_rect.width"
        "&&n.rect.y+n.rect.height/2>=n.clip_rect.y"
        "&&n.rect.y+n.rect.height/2<=n.clip_rect.y+n.clip_rect.height)))"
    )
    browser.click(identifier)


def select_shop(browser: GameBrowser, index: int, title: str) -> dict:
    open_assistant_items(browser)
    browser.click("assistant.items.shop")
    target = f"assistant.items.shop.{index}"
    # The dropdown is drawn a frame or two after the click.
    browser.wait(f"{R}.ui_trace.nodes.some(n=>n.id===" + json.dumps(target) + "&&n.rect)")
    for _attempt in range(12):
        geometry = browser.ev(
            "(()=>{const r="
            + R
            + ";const n=r.ui_trace.nodes.find(n=>n.id==="
            + json.dumps(target)
            + ");if(!n?.rect||!n.clip_rect)return null;"
            "const cy=n.rect.y+n.rect.height/2,c=n.clip_rect;"
            "const hit=cy>=c.y&&cy<=c.y+c.height;"
            "const game=document.querySelector('#game').getBoundingClientRect();"
            "const scale=Math.min(game.width/800,game.height/600);"
            "return {hit,below:cy>c.y+c.height,x:Math.round(game.left+(game.width-800*scale)/2"
            "+(n.rect.x+n.rect.width/2)/100*scale),y:Math.round(game.top+(game.height-600*scale)/2"
            "+Math.min(Math.max(cy,c.y+100),c.y+c.height-100)/100*scale)};})()"
        )
        if geometry and geometry["hit"]:
            break
        assert geometry, f"missing shop option geometry: {target}"
        browser.wheel_at(
            geometry["x"],
            geometry["y"],
            60 if geometry["below"] else -60,
        )
        browser.ev(
            "new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(()=>r(true))))"
        )
    click_visible(browser, target)
    shop_id = f"normal/杭州城/{title}"
    browser.wait(
        f"{R}.window.shop?.shop_id==="
        + json.dumps(shop_id, ensure_ascii=False)
        + f"&&{R}.window.shop.items.length>0"
    )
    return browser.ev(f"{R}.window.shop")


def loaded_shop_icons(browser: GameBrowser, shop: dict) -> list[dict]:
    for item in shop["items"]:
        assert item["item_id"] and item["icon"], item
    browser.wait(
        "(()=>{const r="
        + R
        + ";const shop=r.window.shop;if(!shop?.items.length)return false;"
        "return shop.items.every(item=>{const id='shop.item.'+item.item_id+'.icon';"
        "const n=r.ui_trace.nodes.find(node=>node.id===id);return item.icon"
        "&&n?.visible&&n.components?.image_asset_state==='Loaded'"
        "&&n.paint?.some(p=>p.kind==='image'&&p.asset_id===item.icon);});})()"
    )
    return browser.ev(
        "(()=>{const r="
        + R
        + ";return r.window.shop.items.map(item=>{const id='shop.item.'+item.item_id+'.icon';"
        "const n=r.ui_trace.nodes.find(node=>node.id===id);return {item_id:item.item_id,"
        "item_name:item.item_name,icon:item.icon,state:n.components.image_asset_state};});})()"
    )


def select_bag(browser: GameBrowser) -> None:
    open_assistant_items(browser)
    browser.click("assistant.items.container")
    click_visible(browser, "assistant.items.container.1")
    browser.wait(
        f"{R}.ui_trace.nodes.some(n=>n.id==='assistant.items.container'"
        "&&n.paint?.some(p=>p.kind==='text'&&p.value==='包裹栏'))"
    )


def find_item_row(browser: GameBrowser, name: str) -> str:
    return browser.ev(
        "(()=>{const nodes="
        + R
        + ".ui_trace.nodes;const wanted="
        + json.dumps(name, ensure_ascii=False)
        + ";const node=nodes.find(n=>n.id.startsWith('assistant.items.row.')"
        "&&n.id.endsWith('.column.0')"
        "&&n.paint?.some(p=>p.kind==='text'&&p.value===wanted));"
        "if(!node)throw Error('assistant item row missing: '+wanted);return node.id;})()"
    )


def gate_world(browser: GameBrowser) -> dict:
    gate = browser.ev(
        "(()=>{const r="
        + R
        + ";return {map:r.map.name,map_ready:r.map.ready,player:r.player.sprite_drawn,"
        "actors:r.actor_sprites,failed:r.entities.filter(e=>!e.has_sprite||e.rendered_as!=="
        "'sprite').map(e=>({id:e.id,name:e.name,url:e.frame_url}))};})()"
    )
    assert gate["map_ready"] and gate["player"], gate
    assert gate["actors"]["failed"] == 0 and not gate["failed"], gate
    return gate


def loaded_bag_icon(browser: GameBrowser, item: dict) -> dict:
    node_id = f"inventory.bag.{item['index']}.icon"
    browser.wait(
        "(()=>{const r="
        + R
        + ";const n=r.ui_trace.nodes.find(n=>n.id==="
        + json.dumps(node_id)
        + ");return n?.visible&&n.components?.image_asset_state==='Loaded'"
        "&&n.paint?.some(p=>p.kind==='image'&&p.asset_id==="
        + json.dumps(item["icon"])
        + ");})()"
    )
    return browser.ev(R + ".ui_trace.nodes.find(n=>n.id===" + json.dumps(node_id) + ")")


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--url", required=True)
    parser.add_argument("--work-dir", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    options = parser.parse_args()
    options.work_dir = options.work_dir.resolve()
    options.out = options.out.resolve()
    assert not options.work_dir.exists(), "preserve task-specific Pwright state"
    assert not options.out.exists(), "preserve previous browser evidence"
    options.work_dir.mkdir(parents=True)
    options.out.mkdir(parents=True)

    subprocess.run([E2E_CHROME, "start"], check=True, capture_output=True, text=True)
    chrome = subprocess.run(
        [E2E_CHROME, "status"], check=True, capture_output=True, text=True
    ).stdout.strip()
    browser = GameBrowser(options.work_dir)
    account = "io" + uuid.uuid4().hex[:8]
    report: dict[str, object] = {
        "status": "running",
        "scenario": "source-assistant-item-operations",
        "account": account,
        "url": options.url,
        "chrome": chrome,
        "full_assistant_e2e": False,
    }
    opened = False
    try:
        # Arrange: create an ordinary source starter and require all actors before
        # any shop or inventory assertion. No item or money is injected.
        browser.pw("open", options.url)
        opened = True
        browser.wait("window.xlqy_ready===true&&document.visibilityState==='visible'")
        create_character(browser, account)
        report["world"] = gate_world(browser)
        gold_before = browser.ev(f"{R}.character_state.gold")
        bag_before = browser.ev(f"{R}.inventory_state.bag")
        browser.ev(
            "window.__xlqy_test_errors=[];"
            "window.addEventListener('error',event=>window.__xlqy_test_errors.push("
            "{kind:'error',message:event.message,stack:event.error?.stack||''}));"
            "window.addEventListener('unhandledrejection',event=>window.__xlqy_test_errors.push("
            "{kind:'rejection',message:String(event.reason),stack:event.reason?.stack||''}));true"
        )

        # Act 1: select all nineteen original source catalogues one by one and
        # require every exact item/icon identity to decode before purchasing.
        open_assistant_items(browser)
        report["before_shop_selection"] = browser.ev(
            f"(()=>{{const r={R};return {{timeline:r.timeline,"
            "transport:JSON.parse(window.xlqy_transport_history(0)),"
            "actions:JSON.parse(window.xlqy_action_history(0))};})()"
        )
        catalogues = []
        for index, title in enumerate(SHOP_TITLES):
            shop = select_shop(browser, index, title)
            icons = loaded_shop_icons(browser, shop)
            catalogues.append(
                {
                    "index": index,
                    "title": title,
                    "shop_id": shop["shop_id"],
                    "items": icons,
                }
            )
            report["catalogues"] = catalogues
        shop = select_shop(browser, 1, "菜店")
        loaded_shop_icons(browser, shop)
        purchased = browser.ev(
            f"(()=>{{const s={R}.window.shop;const item=s.items.find(i=>i.available);"
            "if(!item)throw Error('medicine shop has no available source item');"
            "return item;})()"
        )
        browser.click(f"shop.item.{purchased['item_id']}")
        browser.wait(
            "JSON.parse(window.xlqy_ui_state()).modal?.startsWith('ShopQuantityInput:')"
        )
        browser.click("modal.input")
        browser.pw("press", "Backspace")
        browser.pw("press", "1")
        browser.click("modal.confirm")
        browser.wait(
            f"{R}.inventory_state.bag.some(i=>i.name==="
            + json.dumps(purchased["item_name"], ensure_ascii=False)
            + "&&i.quantity>=1)"
        )
        bought_item = browser.ev(
            f"{R}.inventory_state.bag.find(i=>i.name==="
            + json.dumps(purchased["item_name"], ensure_ascii=False)
            + ")"
        )
        gold_after_buy = browser.ev(f"{R}.character_state.gold")
        assert gold_after_buy < gold_before, (gold_before, gold_after_buy, purchased)

        # Assert the bought identity is not merely in state: its exact icon must
        # decode in the visible backpack before this scenario may continue.
        browser.click("window.Shop.close")
        browser.click("hud.action.inventory")
        browser.wait("JSON.parse(window.xlqy_ui_state()).open.includes('Inventory')")
        bought_icon = loaded_bag_icon(browser, bought_item)
        browser.pw("screenshot", "--filename", str(options.out / "01-bought-icon.png"))
        browser.click("window.Inventory.close")

        # Act 2: sell the same captured source instance through the Assistant.
        # The normal shop cooldown is authoritative, so wait for its one-second
        # source interval rather than bypassing it through debug state.
        browser.ev("new Promise(resolve=>setTimeout(()=>resolve(true),1100))")
        select_bag(browser)
        row = find_item_row(browser, purchased["item_name"])
        browser.click(row)
        browser.wait(
            f"{R}.ui_trace.nodes.some(n=>n.id==='assistant.items.sell'"
            "&&n.visible&&n.interaction!=='disabled')"
        )
        browser.click("assistant.items.sell")
        browser.wait(
            f"!{R}.inventory_state.bag.some(i=>i.definition_id==="
            + json.dumps(bought_item["definition_id"])
            + "&&i.index==="
            + str(bought_item["index"])
            + ")"
        )
        gold_after_sale = browser.ev(f"{R}.character_state.gold")
        assert gold_after_sale > gold_after_buy, (
            gold_after_buy,
            gold_after_sale,
            bought_item,
        )

        # Act 3: buy a real source medicine and invoke Button11Click through the
        # Assistant. Selling alone cannot prove that the adjacent Use button is
        # wired to the ordinary authoritative UseItem path.
        browser.ev("new Promise(resolve=>setTimeout(()=>resolve(true),1100))")
        medicine_name = "跌打散"
        medicine_before = browser.ev(
            f"{R}.inventory_state.bag.filter(i=>i.name==="
            + json.dumps(medicine_name, ensure_ascii=False)
            + ").reduce((sum,item)=>sum+item.quantity,0)"
        )
        medicine_shop = select_shop(browser, 15, "药铺")
        loaded_shop_icons(browser, medicine_shop)
        medicine = browser.ev(
            f"{R}.window.shop.items.find(i=>i.item_name==="
            + json.dumps(medicine_name, ensure_ascii=False)
            + "&&i.available)"
        )
        assert medicine, medicine_shop
        browser.click(f"shop.item.{medicine['item_id']}")
        browser.wait(
            "JSON.parse(window.xlqy_ui_state()).modal?.startsWith('ShopQuantityInput:')"
        )
        browser.click("modal.input")
        browser.pw("press", "Backspace")
        browser.pw("press", "1")
        browser.click("modal.confirm")
        browser.wait(
            f"{R}.inventory_state.bag.filter(i=>i.name==="
            + json.dumps(medicine_name, ensure_ascii=False)
            + f").reduce((sum,item)=>sum+item.quantity,0)==={medicine_before + 1}"
        )
        browser.click("window.Shop.close")
        select_bag(browser)
        medicine_row = find_item_row(browser, medicine_name)
        browser.click(medicine_row)
        selected_medicine = browser.ev(
            f"{R}.inventory_state.bag.find(i=>i.name==="
            + json.dumps(medicine_name, ensure_ascii=False)
            + ")"
        )
        browser.wait(
            f"{R}.ui_trace.nodes.some(n=>n.id==='assistant.items.use'"
            "&&n.visible&&n.interaction!=='disabled')"
        )
        browser.click("assistant.items.use")
        browser.wait(
            f"{R}.inventory_state.bag.filter(i=>i.name==="
            + json.dumps(medicine_name, ensure_ascii=False)
            + f").reduce((sum,item)=>sum+item.quantity,0)==={medicine_before}"
        )
        medicine_after = browser.ev(
            f"{R}.inventory_state.bag.filter(i=>i.name==="
            + json.dumps(medicine_name, ensure_ascii=False)
            + ").reduce((sum,item)=>sum+item.quantity,0)"
        )

        # Act 4 / Assert: the three independent source buttons must open real
        # windows, not just emit a local click trace.
        windows: list[dict[str, str]] = []
        for control, window, close in (
            ("assistant.items.open-store", "Storage", "window.Storage.close"),
            ("assistant.items.open-ranking", "TopTen", "window.TopTen.close"),
            ("assistant.items.open-shop", "Shop", "window.Shop.close"),
        ):
            open_assistant_items(browser)
            browser.click(control)
            browser.wait(
                "JSON.parse(window.xlqy_ui_state()).open.includes("
                + json.dumps(window)
                + ")"
            )
            windows.append({"control": control, "window": window})
            browser.click(close)

        report.update(
            status="passed",
            before={"gold": gold_before, "bag": bag_before},
            purchase={
                "catalogue": "菜店",
                "shop_item": purchased,
                "bag_item": bought_item,
                "gold_after": gold_after_buy,
                "icon": bought_icon,
            },
            sale={
                "row": row,
                "gold_after": gold_after_sale,
                "removed_instance": bought_item,
            },
            use={
                "row": medicine_row,
                "shop_item": medicine,
                "selected_instance": selected_medicine,
                "quantity_before_purchase": medicine_before,
                "quantity_after_use": medicine_after,
            },
            windows=windows,
        )
    except Exception as error:
        report.update(status="failed", error=repr(error))
        try:
            report["failure"] = browser.ev(
                f"(()=>{{const r={R};return {{session:JSON.parse(window.xlqy_session_state()),"
                "ui:JSON.parse(window.xlqy_ui_state()),character:r.character_state,"
                "inventory:r.inventory_state,shop:r.window.shop,last:r.last_action,"
                "shop_projection_trace:r.shop_projection_trace,"
                "timeline:r.timeline,ready:window.xlqy_ready,errors:window.__xlqy_test_errors||[],"
                "transport:JSON.parse(window.xlqy_transport_history(0)),"
                "actions:JSON.parse(window.xlqy_action_history(0)),"
                "assistant:r.ui_trace.nodes.filter(n=>n.id.startsWith('assistant.items.'))};})()"
            )
            browser.pw("screenshot", "--filename", str(options.out / "failure.png"))
        except Exception as diagnostic_error:  # noqa: BLE001
            report["diagnostic_error"] = repr(diagnostic_error)
        raise
    finally:
        (options.out / "report.json").write_text(
            json.dumps(report, ensure_ascii=False, indent=2) + "\n",
            encoding="utf-8",
        )
        if opened:
            try:
                browser.pw("close")
            except subprocess.CalledProcessError:
                pass
        print(json.dumps({"status": report["status"], "account": account}))


if __name__ == "__main__":
    main()
