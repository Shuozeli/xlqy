"""宝石镶嵌 panel closes by every path, through visible Chrome and Pwright.

Player report (0.8.10): the 宝石镶嵌 panel opened from 生活技能 「关不掉」.
Driven like a player with real pointer clicks on the semantic UI trace:

1. carry the identified 虎影刀 into the 生活技能 box, choose 镶嵌 and press the
   button below: the panel lists the 19 stats;
   a cursor is visible over it (owner report 0.8.11 「看不到鼠标」);
2. its header × closes it over the open bag and 生活技能 window;
3. reopen, 镶嵌 生命宝石 once (the gems drop), then × closes it;
4. reopen: the 关闭 button closes it;
5. reopen: 火攻宝石 (2 of 5) is disabled; closing 生活技能 by its X closes
   the panel too, and so does the HUD 生活技能 toggle;
6. reopen: Esc closes it with the other windows;
7. reopen, drop the link (window.xlqy_disconnect) and reconnect: the panel
   asks again, its 镶嵌 stays usable and × closes it;
8. swap in the unidentified 金鳞刀 (a 不可镶嵌 refusal: every 镶嵌 disabled):
   关闭 closes it.
"""

from __future__ import annotations

import argparse
import hashlib
import importlib.util
import json
import subprocess
import time
from pathlib import Path
from urllib.parse import urlencode

from gameplay_browser import GameBrowser
from gameplay_browser.driver import E2E_CHROME  # noqa: E402

ER_PATH = Path(__file__).with_name("enhance-recycle-pwright.py")
ER_SPEC = importlib.util.spec_from_file_location("enhance_recycle_pwright", ER_PATH)
assert ER_SPEC is not None and ER_SPEC.loader is not None
ER = importlib.util.module_from_spec(ER_SPEC)
ER_SPEC.loader.exec_module(ER)

ACCOUNT = "equipment-inlay-account"
PASSWORD = "dev"
CHARACTER = "Art宝石镶嵌"
EQUIPMENT = "虎影刀"
UNIDENTIFIED = "金鳞刀"
LIFE_GEM = "生命宝石"
INLAY_OPERATION = 12
# InlayStat wire ids (common.fbs InlayStat, index + 1): Life = 1, FireAttack = 17.
LIFE_ROW = "inlay.row.1"
FIRE_ATTACK_ROW = "inlay.row.17"
WINDOW = "equipment-inlay"
R = ER.R


def sha256(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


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


def ids(browser: GameBrowser) -> list[str]:
    return browser.ev(R + ".ui_trace.nodes.map(n=>n.id)")


def panel_open(browser: GameBrowser) -> bool:
    return WINDOW in ids(browser)


def wait_closed(browser: GameBrowser) -> None:
    browser.wait(R + ".ui_trace.nodes.every(n=>n.id!==" + json.dumps(WINDOW) + ")")
    # Stays closed: nothing reopens it a moment later.
    time.sleep(0.8)
    assert not panel_open(browser), "the inlay panel reopened by itself"


def interaction(browser: GameBrowser, identifier: str) -> str | None:
    return browser.ev(
        "(()=>{const n="
        + R
        + ".ui_trace.nodes.find(n=>n.id==="
        + json.dumps(identifier)
        + ");return n?n.interaction:null;})()"
    )


def open_windows(browser: GameBrowser) -> list[str]:
    return browser.ev("JSON.parse(window.xlqy_ui_state()).open")


def ensure_life_skill(browser: GameBrowser, actions: list[dict]) -> None:
    for window, button in (("Inventory", "hud.action.inventory"), ("LifeSkill", "hud.action.crafting")):
        ER.open_window(browser, window, button, actions)


def choose_inlay(browser: GameBrowser, actions: list[dict]) -> None:
    target = f"life-skill.operation.{INLAY_OPERATION}"
    for _ in range(12):
        if browser.ev(R + ".semantic_ids.includes(" + json.dumps(target) + ")"):
            break
        ER.pointer(browser, "life-skill.operation-list.scroll.down", actions)
    ER.pointer(browser, target, actions)
    browser.wait(R + ".window.life_skill.selected_operation===" + str(INLAY_OPERATION))


def open_panel(browser: GameBrowser, actions: list[dict], rows: bool = True) -> None:
    ensure_life_skill(browser, actions)
    ER.pointer(browser, "life-skill.execute", actions)
    ER.wait_node(browser, "inlay.close")
    if rows:
        ER.wait_node(browser, LIFE_ROW)


def bag_count(browser: GameBrowser, name: str) -> int:
    return ER.bag_count(ER.render(browser), name)


def close_by(browser: GameBrowser, control: str, actions: list[dict]) -> dict:
    before = open_windows(browser)
    ER.pointer(browser, control, actions)
    wait_closed(browser)
    return {"control": control, "windows_before": before, "windows_after": open_windows(browser)}


def swap_box_item(browser: GameBrowser, name: str, actions: list[dict]) -> None:
    """Put the craft-box item back in the bag and carry `name` into the box."""
    ensure_life_skill(browser, actions)
    view = ER.render(browser)
    free = next(i["index"] for i in view["window"]["inventory"]["bag"] if i["item"] is None)
    ER.pointer(browser, "life-skill.slot.0", actions)
    ER.pointer(browser, f"inventory.bag.{free}", actions)
    view = ER.render(browser)
    slot = next(i["index"] for i in view["inventory_state"]["bag"] if i["name"] == name)
    ER.pointer(browser, f"inventory.bag.{slot}", actions)
    ER.pointer(browser, "life-skill.slot.0", actions)
    browser.wait(
        "(()=>{const r="
        + R
        + ";return r.inventory_state.craft.some(i=>i.name==="
        + json.dumps(name, ensure_ascii=False)
        + ");})()"
    )


def reconnect(browser: GameBrowser) -> dict:
    browser.ev("window.xlqy_disconnect();true")
    started = time.monotonic()
    lost = False
    while time.monotonic() - started < 60:
        status = browser.ev("JSON.parse(window.xlqy_session_state()).status")
        lost = lost or status != "断线重连成功……" and "重连" in str(status)
        if lost and status == "断线重连成功……":
            break
        time.sleep(0.25)
    ER.wait_game(browser)
    return {"lost_seen": lost, "status": browser.ev("JSON.parse(window.xlqy_session_state()).status")}


def list_point(browser: GameBrowser) -> tuple[int, int]:
    """Viewport centre of a row in view: chosen and measured in one step,
    because the list may still be scrolling from the last wheel event."""
    return tuple(
        browser.ev(
            "(()=>{let n="
            + R
            + ".ui_trace.nodes.find(n=>n.id.startsWith('inlay.row.'));"
            "let r=n.rect,c=document.querySelector('#game').getBoundingClientRect(),"
            "s=Math.min(c.width/800,c.height/600);return ["
            "Math.round(c.left+(c.width-800*s)/2+(r.x+r.width/2)/100*s),"
            "Math.round(c.top+(c.height-600*s)/2+(r.y+r.height/2)/100*s)];})()"
        )
    )


def scroll_to_row(browser: GameBrowser, identifier: str, actions: list[dict]) -> None:
    """Wheel the panel's list (a real wheel event) until the row is in view."""
    for _ in range(8):
        if identifier in ids(browser):
            return
        # Over the list: any row in view (the 关闭 footer is outside it).
        x, y = list_point(browser)
        browser.wheel_at(x, y, 240)
        ER.settle(browser)
        actions.append({"driver": "pwright-cdp", "kind": "wheel", "target": identifier})
    raise AssertionError(f"{identifier} never scrolled into view")


def row_interactions(browser: GameBrowser) -> dict[str, str]:
    return browser.ev(
        "Object.fromEntries("
        + R
        + ".ui_trace.nodes.filter(n=>n.id.startsWith('inlay.row.')).map(n=>[n.id,n.interaction]))"
    )


def checkpoint(browser: GameBrowser, out: Path, name: str, evidence: dict) -> None:
    ER.checkpoint(browser, out, name, evidence)


def run(options, browser: GameBrowser, evidence: dict) -> None:
    actions = evidence["actions"]
    ER.CHARACTER = CHARACTER
    ER.ENHANCE_ITEM = EQUIPMENT
    browser.pw("open", page_url(options))
    ER.wait_game(browser)
    paths: dict[str, dict] = {}
    evidence["paths"] = paths

    # 1. 虎影刀 into the box, 镶嵌, open.
    ER.put_blade_in_box(browser, evidence)
    choose_inlay(browser, actions)
    open_panel(browser, actions)
    checkpoint(browser, options.out, "01-panel-open", evidence)
    paths["cursor"] = ER.cursor_visible_over(browser, options.out, WINDOW, evidence)

    # 2. The header × over the bag and 生活技能.
    paths["title_close"] = close_by(browser, "inlay.title-close", actions)

    # 3. One 镶嵌, then ×.
    open_panel(browser, actions)
    gems_before = bag_count(browser, LIFE_GEM)
    ER.pointer(browser, LIFE_ROW, actions)
    browser.wait(
        "(()=>{const r="
        + R
        + ";return r.inventory_state.bag.filter(i=>i.name==="
        + json.dumps(LIFE_GEM, ensure_ascii=False)
        + ").reduce((s,i)=>s+i.quantity,0)<"
        + str(gems_before)
        + ";})()"
    )
    ER.wait_node(browser, LIFE_ROW)
    checkpoint(browser, options.out, "02-after-inlay", evidence)
    paths["after_inlay"] = close_by(browser, "inlay.title-close", actions)
    paths["after_inlay"].update(gems_before=gems_before, gems_after=bag_count(browser, LIFE_GEM))

    # 4. The 关闭 button.
    open_panel(browser, actions)
    paths["close_button"] = close_by(browser, "inlay.close", actions)

    # 5. 火攻宝石 disabled; closing 生活技能 closes the panel (X, then HUD toggle).
    open_panel(browser, actions)
    life = interaction(browser, LIFE_ROW)
    scroll_to_row(browser, FIRE_ATTACK_ROW, actions)
    paths["gem_short"] = {"fire_attack": interaction(browser, FIRE_ATTACK_ROW), "life": life}
    paths["life_skill_x"] = close_by(browser, "window.LifeSkill.close", actions)
    open_panel(browser, actions)
    paths["life_skill_toggle"] = close_by(browser, "hud.action.crafting", actions)

    # 6. Esc.
    open_panel(browser, actions)
    browser.activate()
    browser.pw("press", "Escape")
    wait_closed(browser)
    paths["escape"] = {"windows_after": open_windows(browser)}

    # 7. Reconnect while open.
    open_panel(browser, actions)
    link = reconnect(browser)
    link["open_after_reconnect"] = panel_open(browser)
    if link["open_after_reconnect"]:
        browser.wait(
            "(()=>{const n="
            + R
            + ".ui_trace.nodes.find(n=>n.id==="
            + json.dumps(LIFE_ROW)
            + ");return n?.interaction==='typed_ui_event';})()"
        )
        link["life_after_reconnect"] = interaction(browser, LIFE_ROW)
        link.update(close_by(browser, "inlay.title-close", actions))
    paths["reconnect"] = link

    # 8. The unidentified 金鳞刀: a refusal without rows, then 关闭.
    swap_box_item(browser, UNIDENTIFIED, actions)
    choose_inlay(browser, actions)
    open_panel(browser, actions, rows=False)
    paths["refusal"] = {"rows": row_interactions(browser)}
    checkpoint(browser, options.out, "03-refusal", evidence)
    paths["refusal"].update(close_by(browser, "inlay.close", actions))


def assess(evidence: dict) -> dict[str, bool]:
    paths = evidence["paths"]
    after = paths["after_inlay"]
    link = paths["reconnect"]
    checks = {
        "a_cursor_is_visible_over_the_panel": paths["cursor"]["visible"],
        "header_x_closes_over_the_bag": "Inventory" in paths["title_close"]["windows_before"],
        "x_closes_after_an_inlay": after["gems_after"] < after["gems_before"],
        "close_button_closes": bool(paths["close_button"]),
        "gem_short_row_is_disabled": paths["gem_short"]["fire_attack"] == "disabled"
        and paths["gem_short"]["life"] == "typed_ui_event",
        "closing_life_skill_closes_the_panel": "LifeSkill" not in paths["life_skill_x"]["windows_after"]
        and "LifeSkill" not in paths["life_skill_toggle"]["windows_after"],
        "escape_closes_the_panel": "LifeSkill" not in paths["escape"]["windows_after"],
        "reconnect_keeps_the_panel_usable_and_closable": link["lost_seen"]
        and (not link["open_after_reconnect"] or link.get("life_after_reconnect") == "typed_ui_event"),
        "refusal_disables_every_row_and_closes": bool(paths["refusal"]["rows"])
        and set(paths["refusal"]["rows"].values()) == {"disabled"},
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
    assert not options.out.exists(), "preserve prior inlay evidence"
    options.work_dir.mkdir(parents=True)
    options.out.mkdir(parents=True)

    subprocess.run([E2E_CHROME, "start"], check=True, capture_output=True, text=True)
    chrome = subprocess.run(
        [E2E_CHROME, "status"], check=True, capture_output=True, text=True
    ).stdout.strip()
    browser = GameBrowser(options.work_dir)
    evidence: dict = {
        "status": "running",
        "scenario": "equipment-inlay-panel-closes-pwright",
        "chrome": chrome,
        "actions": [],
        "checkpoints": [],
    }
    try:
        run(options, browser, evidence)
        checks = assess(evidence)
        evidence.update(status="passed", passed=True, checks=checks)
    except Exception as error:
        evidence.update(status="failed", passed=False, error=str(error))
        try:
            evidence["failure"] = {
                "trace_ids": ids(browser),
                "ui": browser.ev("JSON.parse(window.xlqy_ui_state())"),
            }
            failure = options.out / "failure.png"
            browser.pw("screenshot", "--filename", str(failure))
            evidence["failure_screenshot"] = {"file": failure.name, "sha256": sha256(failure)}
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
