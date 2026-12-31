"""Real-input 藏珍阁 E2E: the 钱 balance is drawn and the quantity box works.

Source `KmItemShop` (GameClient ItemShop.cpp:74-82) draws `m_GoldNum` on the
shop's bottom row; GameMain.cpp:3460-3461 refreshes it after every purchase.
3.0 has one currency, so the number is the character's 钱. `KmItemShop::OnMouseDown` opens
`GpInputBox->Input("输入购买数量：", ...)`, an empty, focused edit box that
takes digits and confirms on Return (InputBox.cpp:56-118).

A freshly registered character starts with 100,000 钱 (data/v3/economy.json
starter_pack.money) and no 元宝. The HUD button opens the one 3.0 shelf
(`cash/藏珍阁/其他`, no category menu), which lists utility_shop.items in order
without the delisted ones. The script buys 滤鼎催化液 (7,000 钱, the first cell)
by typing the quantity without clicking the edit box first, and checks the
drawn balance, the bag, and that Return did not leak into the chat editor.
Before that it cancels the same quantity box with Escape, and afterwards it
repeats "open, Escape, buy" in an NPC shop opened from 物品助手, whose window
stays open. It never injects state.
"""

from __future__ import annotations

import argparse
import hashlib
import importlib.util
import json
import subprocess
import uuid
from pathlib import Path
from urllib.parse import urlencode

from gameplay_browser import GameBrowser
from gameplay_browser.driver import E2E_CHROME  # noqa: E402

R = "JSON.parse(window.xlqy_render())"
UI = "JSON.parse(window.xlqy_ui_state())"
ECONOMY = json.loads(
    (Path(__file__).resolve().parents[2] / "data/v3/economy.json").read_text(encoding="utf-8")
)
SHELF = [
    item for item in ECONOMY["utility_shop"]["items"]
    if item["name"] not in ECONOMY["utility_shop"]["delisted_items"]
]
KEY = "滤鼎催化液"
UNIT_PRICE = next(item["price"] for item in SHELF if item["name"] == KEY)
QUANTITY = 3
KEY_SLOT = f"shop.slot.{[item['name'] for item in SHELF].index(KEY)}"
START_MONEY = ECONOMY["starter_pack"]["money"]


def money_text(amount: int) -> str:
    """Money below 1000万 is drawn with commas (v3_ui/money.rs)."""
    return f"{amount:,}"


def build_url(base_url: str, ws_url: str, backend_url: str, asset_base: str) -> str:
    return base_url.rstrip("/") + "/?" + urlencode(
        {
            "asset-base": asset_base.rstrip("/"),
            "debug-simulation": "1",
            "ws-url": ws_url,
            "server-http-base": backend_url.rstrip("/"),
        }
    )


def character_name(account: str) -> str:
    return "Cs" + hashlib.sha256(account.encode("utf-8")).hexdigest()[:12]


def create_character(browser: GameBrowser, account: str) -> None:
    browser.wait("window.xlqy_ready===true && document.visibilityState==='visible'")
    browser.websocket_preflight()
    browser.forget_remembered_login()
    browser.click("session.login.clear")
    for identifier, value in [("account", account), ("password", "playpass")]:
        browser.click("session.login." + identifier)
        for character in value:
            browser.pw("press", character)
    browser.register(account, "playpass")
    browser.wait("JSON.parse(window.xlqy_session_state()).screen==='CharacterSelect'")
    browser.click("session.character-select.create")
    browser.wait("JSON.parse(window.xlqy_session_state()).screen==='CharacterCreate'")
    browser.click("session.character-create.choice.taoist-female")
    browser.click("session.character-create.name")
    for character in character_name(account):
        browser.pw("press", character)
    browser.click("session.character-create.confirm")
    browser.wait("JSON.parse(window.xlqy_session_state()).screen==='Game'")
    browser.ready()


def drawn_money(browser: GameBrowser):
    return browser.ev(
        "(()=>{const n=" + R + ".ui_trace.nodes.find(n=>n.id==='shop.cash.item-gold');"
        "return n?{visible:n.visible,text:n.components?.text_value??null,rect:n.rect}:null;})()"
    )


def bag_quantity(browser: GameBrowser, name: str) -> int:
    return browser.ev(
        "(" + R + ".inventory_state.bag.filter(i=>i.name===" + json.dumps(name, ensure_ascii=False)
        + ").reduce((s,i)=>s+i.quantity,0))"
    )


def assistant_shop_module():
    path = Path(__file__).with_name("assistant-item-operations-pwright.py")
    spec = importlib.util.spec_from_file_location("assistant_item_operations", path)
    assert spec and spec.loader, path
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def escape_then_buy_beside_assistant(browser: GameBrowser) -> dict:
    """Escape belongs to the prompt, not to the 仙侣助手 window behind it."""
    shop = assistant_shop_module().select_shop(browser, 1, "菜店")
    item = next(item for item in shop["items"] if item["available"])
    shelf, name = f"shop.item.{item['item_id']}", item["item_name"]
    before = bag_quantity(browser, name)
    browser.click(shelf)
    browser.wait(UI + ".modal?.startsWith('ShopQuantityInput:')")
    browser.settle_paint()
    browser.pw("press", "Escape")
    browser.wait("(()=>{const u=" + UI + ";return u.modal==null||!u.open.includes('Assistant');})()")
    cancelled = browser.ev(UI)
    assert cancelled["modal"] is None, cancelled["modal"]
    assert {"Shop", "Assistant"}.issubset(cancelled["open"]), cancelled["open"]
    assert bag_quantity(browser, name) == before, "Escape must not buy"
    browser.click(shelf)
    browser.wait(UI + ".modal?.startsWith('ShopQuantityInput:')")
    browser.settle_paint()
    browser.pw("press", "2")
    browser.wait(UI + ".modal_draft==='2'")
    browser.pw("press", "Enter")
    browser.wait(
        R + ".inventory_state.bag.filter(i=>i.name===" + json.dumps(name, ensure_ascii=False)
        + ").reduce((s,i)=>s+i.quantity,0)===" + str(before + 2)
    )
    return {"item": name, "open_after_escape": cancelled["open"], "bought": 2}


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--base-url", required=True)
    parser.add_argument("--backend-url", required=True)
    parser.add_argument("--ws-url", required=True)
    parser.add_argument("--asset-base", required=True)
    parser.add_argument("--work-dir", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--account", default="cash" + uuid.uuid4().hex[:10])
    options = parser.parse_args()
    options.out.mkdir(parents=True, exist_ok=True)
    options.work_dir.mkdir(parents=True, exist_ok=True)
    subprocess.run([E2E_CHROME, "start"], check=True, capture_output=True, text=True)
    subprocess.run([E2E_CHROME, "status"], check=True, capture_output=True, text=True)
    url = build_url(options.base_url, options.ws_url, options.backend_url, options.asset_base)
    browser = GameBrowser(options.work_dir)
    report: dict[str, object] = {"status": "running", "scenario": "cash-shop", "url": url}
    try:
        # Arrange: a new character through the real registration screens.
        browser.pw("open", url)
        browser.activate()
        create_character(browser, options.account)
        assert bag_quantity(browser, KEY) == 0

        # Act 1: open 藏珍阁 from the HUD button: the shelf itself, no menu.
        browser.click("hud.action.shop")
        browser.wait(UI + ".open.includes('Shop')")
        assert browser.ev(R + ".dialogue") is None
        browser.wait(
            "(()=>{const n=" + R + ".ui_trace.nodes.find(n=>n.id==='shop.cash.item-gold');"
            "return n?.visible&&n.components?.text_value===" + json.dumps(money_text(START_MONEY)) + ";})()"
        )
        browser.settle_paint()
        opened = drawn_money(browser)
        report["opened"] = opened
        browser.pw("screenshot", "--filename", str(options.out / "cash-shop-opened.png"))

        # Assert 1: KmItemShop m_GoldNum at source (89, 18+347).
        assert opened and opened["text"] == money_text(START_MONEY), opened
        assert (opened["rect"]["x"], opened["rect"]["y"]) == (8900, 36500), opened

        # Act 2a: open the quantity box, type a digit, then cancel it with Escape
        # (InputBox.cpp:56-76). The purchase after it must still go through.
        browser.click(KEY_SLOT)
        browser.wait(UI + ".modal?.startsWith('ShopQuantityInput:')")
        browser.settle_paint()
        browser.pw("press", "7")
        browser.wait(UI + ".modal_draft==='7'")
        browser.pw("press", "Escape")
        browser.wait(UI + ".modal==null")
        browser.settle_paint()
        cancelled = browser.ev(UI)
        report["cancelled"] = {"modal": cancelled.get("modal"), "draft": cancelled.get("modal_draft"),
                               "open": cancelled.get("open"), "bag": bag_quantity(browser, KEY)}
        assert cancelled.get("modal_draft") == "", cancelled.get("modal_draft")
        assert "Shop" in cancelled.get("open", []), cancelled.get("open")
        assert bag_quantity(browser, KEY) == 0, "Escape must not buy"
        browser.pw("screenshot", "--filename", str(options.out / "cash-shop-escaped.png"))

        # Act 2b: buy again: click the 滤鼎催化液 shelf item, then type
        # with the keyboard only; the source edit box is focused as soon as it opens.
        browser.click(KEY_SLOT)
        browser.wait(UI + ".modal?.startsWith('ShopQuantityInput:')")
        prompt = browser.ev(UI)
        report["prompt"] = {"modal": prompt["modal"], "draft": prompt["modal_draft"]}
        assert prompt["modal"] == "ShopQuantityInput:输入购买数量：", prompt["modal"]
        assert prompt["modal_draft"] == "", "the source box opens empty"
        browser.settle_paint()
        for key in ["a", str(QUANTITY)]:
            browser.pw("press", key)
        browser.wait(UI + ".modal_draft===" + json.dumps(str(QUANTITY)))
        browser.pw("screenshot", "--filename", str(options.out / "cash-shop-quantity.png"))
        browser.pw("press", "Enter")

        # Assert 2: exact purchase, drawn balance drops, Enter stayed in the box.
        expected = money_text(START_MONEY - QUANTITY * UNIT_PRICE)
        browser.wait(
            "(()=>{const r=" + R + ";return r.inventory_state.bag.some(i=>i.name==="
            + json.dumps(KEY, ensure_ascii=False) + "&&i.quantity===" + str(QUANTITY) + ")"
            "&&r.ui_trace.nodes.some(n=>n.id==='shop.cash.item-gold'&&n.components?.text_value==="
            + json.dumps(expected) + ");})()"
        )
        browser.settle_paint()
        bought = drawn_money(browser)
        after = browser.ev(UI)
        report["bought"] = {"money": bought, "bag": bag_quantity(browser, KEY),
                            "modal": after.get("modal"), "chat_focus": after.get("chat_focus")}
        browser.pw("screenshot", "--filename", str(options.out / "cash-shop-bought.png"))
        assert bought["text"] == expected, bought
        assert bag_quantity(browser, KEY) == QUANTITY
        assert after.get("modal") is None, after.get("modal")
        assert after.get("chat_focus") in (None, "None"), after.get("chat_focus")

        # Act and assert 3: the same cancel with the assistant window open.
        browser.click("window.Shop.close")
        browser.wait("!" + UI + ".open.includes('Shop')")
        report["beside_assistant"] = escape_then_buy_beside_assistant(browser)
        report.update(status="passed", passed=True)
    except Exception as error:
        report.update(status="failed", passed=False, error=repr(error))
        try:
            report["failure_ui"] = browser.ev(UI)
            browser.pw("screenshot", "--filename", str(options.out / "failure.png"))
        except RuntimeError as diagnostic_error:
            report["diagnostic_error"] = repr(diagnostic_error)
        raise
    finally:
        (options.out / "report.json").write_text(
            json.dumps(report, ensure_ascii=False, indent=2) + "\n", encoding="utf-8"
        )
        try:
            browser.pw("close")
        except RuntimeError:
            pass


if __name__ == "__main__":
    main()
