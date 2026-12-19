"""每日必成 and no setback below +7 (owner decision 2026-12-17), by real clicks.

Driven like a player with pointer clicks on the semantic UI trace:

1. talk to 欧冶子: the 神兵工坊 opens with the +6 霜冥刃 in the box, and the
   强化 tab says before the click that today's first 强化 is sure, at a 元神
   price the player has (the original price, eight times as much, he has not);
2. 强化一次: +7, a system line names 每日必成, and the tab says that today's
   is used and shows the ordinary rate again;
3. 强化一次 on the other blades, all below +7, until one fails: the line says
   强化失败 and the star is what it was.
"""

from __future__ import annotations

import argparse
import importlib.util
import json
import re
import subprocess
from pathlib import Path
from urllib.parse import urlencode

from gameplay_browser import GameBrowser
from gameplay_browser.driver import E2E_CHROME  # noqa: E402

ER_PATH = Path(__file__).with_name("enhance-recycle-pwright.py")
ER_SPEC = importlib.util.spec_from_file_location("enhance_recycle_pwright", ER_PATH)
assert ER_SPEC is not None and ER_SPEC.loader is not None
ER = importlib.util.module_from_spec(ER_SPEC)
ER_SPEC.loader.exec_module(ER)

ACCOUNT = "daily-sure-account"
PASSWORD = "dev"
CHARACTER = "Art每日必成"
CITY = "杭州城"
FIRST = "霜冥刃"
OTHER = "虎影刀"
NO_SETBACK_STAR = 7
SURE_BEFORE = "每日必成：今天第一次强化必定成功，不消耗幸运符和保护"
SURE_AFTER = "每日必成：今天已经用过，明天0点后再有一次"
# +6 of a level 60 神器: 70 x 60 x 4 = 16,800 元神 before, an eighth now.
PRICE = 2_100
OLD_PRICE = 16_800
R = ER.R


def page_url(options) -> str:
    return options.base_url.rstrip("/") + "/?" + urlencode(
        {
            "locale": "zh",
            "asset-base": options.asset_base.rstrip("/"),
            "debug-simulation": "1",
            "ws-url": options.ws_url,
            "server-http-base": options.backend_url.rstrip("/"),
            "account": ACCOUNT,
            "password": PASSWORD,
            "char": CHARACTER,
        }
    )


def node_text(view: dict, identifier: str) -> str:
    """The text painted in one traced node, empty when it is not shown."""
    found = ER.node(view, identifier)
    paint = (found or {}).get("paint", [])
    return "".join(str(p.get("value", "")) for p in paint if "value" in p)


def tab(view: dict) -> dict:
    """What the 强化 tab shows, and what the player has."""
    box = view["inventory_state"]["craft"]
    once = ER.node(view, "workshop.enhance.once")
    return {
        "item": box[0]["name"] if box else None,
        "star": box[0]["enchant"] if box else None,
        "rate": node_text(view, "workshop.enhance.rate"),
        "hint": node_text(view, "workshop.enhance.hint"),
        "can_enhance": once is not None and once.get("interaction") != "disabled",
        "numen": view["character_state"]["numen"],
        "gems": ER.bag_count(view, ER.GEM),
    }


def enhance_once(browser: GameBrowser, actions: list[dict]) -> dict:
    """One click on 强化一次; the tab before and after it, and the new lines."""
    ER.wait_node(browser, "workshop.enhance.once")
    view = ER.render(browser)
    before, chat = tab(view), len(ER.chat_texts(view))
    ER.pointer(browser, "workshop.enhance.once", actions)
    browser.wait(
        "(()=>{const r="
        + R
        + ";return r.character_state.numen<"
        + str(before["numen"])
        + "&&r.chat.slice("
        + str(chat)
        + ").some(l=>l.text.includes('强化成功')||l.text.includes('强化失败'));})()"
    )
    ER.settle(browser)
    view = ER.render(browser)
    return {"before": before, "after": tab(view), "lines": ER.new_lines(view, chat)}


def stage(browser: GameBrowser, actions: list[dict], slot: int) -> None:
    """Click the bag blade of `slot` in the workshop's list (the row in the
    box is the first one, the others follow in bag order)."""
    bag = ER.render(browser)["inventory_state"]["bag"]
    slots = sorted(i["index"] for i in bag if i["name"] in (FIRST, OTHER))
    row = f"workshop.item.{1 + slots.index(slot)}"
    ER.wait_node(browser, row)
    ER.pointer(browser, row, actions)
    browser.wait(
        R + ".inventory_state.bag.every(i=>i.index!==" + str(slot) + ")&&"
        + R + ".inventory_state.craft.some(i=>i.name===" + json.dumps(OTHER, ensure_ascii=False) + ")"
    )


def enhance_until_one_fails(browser: GameBrowser, actions: list[dict]) -> list[dict]:
    """Ordinary attempts on blades below the no-setback star."""
    attempts: list[dict] = []
    blades = sorted(
        i["index"] for i in ER.render(browser)["inventory_state"]["bag"] if i["name"] == OTHER
    )
    for slot in blades:
        stage(browser, actions, slot)
        while tab(ER.render(browser))["star"] < NO_SETBACK_STAR:
            attempts.append(enhance_once(browser, actions))
            if any("强化失败" in line for line in attempts[-1]["lines"]):
                return attempts
    return attempts


def run(options, browser: GameBrowser, evidence: dict) -> None:
    actions = evidence["actions"]
    browser.pw("open", page_url(options))
    browser.wait("window.xlqy_ready===true&&document.visibilityState==='visible'")
    browser.wait(
        "(()=>{const s=JSON.parse(window.xlqy_session_state()),r="
        + R
        + ";return s.screen==='Game'&&r.map.name==="
        + json.dumps(CITY, ensure_ascii=False)
        + "&&r.map.ready&&r.player.sprite_drawn;})()"
    )
    browser.activate()
    browser.ready()

    evidence["ouyezi"] = ER.talk_to_ouyezi(browser)
    ER.checkpoint(browser, options.out, "01-before-the-first-of-the-day", evidence)

    evidence["first"] = enhance_once(browser, actions)
    # The table with the used day follows the result.
    browser.wait(
        R + ".ui_trace.nodes.some(n=>n.id==='workshop.enhance.hint'&&JSON.stringify(n).includes("
        + json.dumps(SURE_AFTER, ensure_ascii=False) + "))"
    )
    evidence["first"]["after"] = tab(ER.render(browser))
    ER.checkpoint(browser, options.out, "02-the-first-of-the-day-succeeded", evidence)

    evidence["ordinary"] = enhance_until_one_fails(browser, actions)
    ER.checkpoint(browser, options.out, "03-a-failure-keeps-the-star", evidence)


def assess(evidence: dict) -> dict[str, bool]:
    first, ordinary = evidence["first"], evidence["ordinary"]
    before, after = first["before"], first["after"]
    failed = ordinary[-1] if ordinary else {"lines": [], "before": {}, "after": {}}
    checks = {
        "the_tab_says_before_the_click_that_it_is_sure": before["hint"] == SURE_BEFORE
        and before["rate"].startswith("成功率：100%（每日必成）"),
        "the_new_price_unblocks_a_player_short_of_the_old_one": before["can_enhance"]
        and before["numen"] < OLD_PRICE
        and before["numen"] - after["numen"] == PRICE,
        "the_first_of_the_day_succeeds": (before["item"], before["star"]) == (FIRST, 6)
        and after["star"] == 7
        and any("强化成功" in line for line in first["lines"]),
        "a_line_names_the_sure_success_afterwards": sum(
            "每日必成" in line for line in first["lines"]
        )
        == 1,
        "the_tab_says_afterwards_that_it_is_used": after["hint"] == SURE_AFTER
        and re.match(r"成功率：\d\d%  ·", after["rate"]) is not None,
        "later_ones_are_ordinary": not any(
            "每日必成" in line for attempt in ordinary for line in attempt["lines"]
        ),
        "a_failure_below_seven_keeps_the_star": any("强化失败" in line for line in failed["lines"])
        and failed["before"].get("star", NO_SETBACK_STAR) < NO_SETBACK_STAR
        and failed["after"].get("star") == failed["before"].get("star"),
    }
    if not all(checks.values()):
        raise AssertionError(checks)
    return checks


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--base-url", required=True)
    parser.add_argument("--backend-url", required=True)
    parser.add_argument("--ws-url", required=True)
    parser.add_argument("--asset-base", required=True)
    parser.add_argument("--work-dir", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    options = parser.parse_args()
    options.work_dir = options.work_dir.resolve()
    options.out = options.out.resolve()
    assert not options.work_dir.exists(), "preserve prior Pwright state"
    assert not options.out.exists(), "preserve prior evidence"
    options.work_dir.mkdir(parents=True)
    options.out.mkdir(parents=True)

    subprocess.run([E2E_CHROME, "start"], check=True, capture_output=True, text=True)
    browser = GameBrowser(options.work_dir)
    evidence: dict = {
        "status": "running",
        "scenario": "daily-sure-enhance-pwright",
        "actions": [],
        "checkpoints": [],
    }
    try:
        run(options, browser, evidence)
        evidence.update(status="passed", passed=True, checks=assess(evidence))
    except Exception as error:
        evidence.update(status="failed", passed=False, error=str(error))
        try:
            evidence["failure"] = {
                "tab": tab(ER.render(browser)),
                "chat": ER.chat_texts(ER.render(browser))[-12:],
            }
            browser.pw("screenshot", "--filename", str(options.out / "failure.png"))
        except Exception:  # noqa: BLE001, S110 - retain the primary failure
            pass
        raise
    finally:
        (options.out / "report.json").write_text(
            json.dumps(evidence, ensure_ascii=False, indent=2) + "\n", encoding="utf-8"
        )
        try:
            browser.pw("close")
        except Exception:  # noqa: BLE001, S110 - retain the primary result
            pass
        print(json.dumps({"status": evidence["status"], "actions": len(evidence["actions"])}))


if __name__ == "__main__":
    main()
