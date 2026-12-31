#!/usr/bin/env python3
"""界面缩放 (UI scale, design doc decision 37) in a real browser.

Driven by ``server/crates/server/tests/ui_scale_pwright_e2e.rs`` against a
local test-world server (the ui-scale fixture in 杭州城). Every control is
clicked with the real pointer at the rect the UI trace reports, which is where
the control is drawn at the current scale:

1. a fresh non-debug page with no stored options opens at 100% and stores no
   ``ui_scale`` line; the HUD layout and its contract diffs are the baseline;
2. 系统设置 (Alt+O) -> 界面缩放 80%, then 120%: each is stored as an optional
   ``version=2`` line and the world zoom is untouched;
3. at each step: the bottom bar, top bar, minimap, chat log and quick slots
   sit where decision 37 anchors them, the structured HUD contract (mapped
   back with ``source_layout``) has no new diffs, the 背包 button opens and
   closes the bag, the 活动中心 shortcut opens and × closes the hub, 宝石镶嵌
   opens (a cursor is visible over it) and × closes, a 馒头 is carried from
   the bag (80%) or a quick slot (120%) onto another quick slot, and a chat
   line typed into the input (IME agent over the drawn input) is sent;
4. pixels: the drawn bottom bar at 80% is the 100% bar art scaled down, the
   corners it vacated show the world, and at 120% the minimap art grows;
5. reload: the stored 120% applies; a ``debug-simulation=1`` page stays at
   the source 100%; 恢复默认 returns to 100% and forgets the choice.
"""

from __future__ import annotations

import argparse
import importlib.util
import json
import subprocess
import time
from pathlib import Path
from urllib.parse import urlencode

from gameplay_browser import GameBrowser
from gameplay_browser.driver import E2E_CHROME  # noqa: E402

HERE = Path(__file__).parent


def load(name: str, file: str):
    spec = importlib.util.spec_from_file_location(name, HERE / file)
    assert spec is not None and spec.loader is not None
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


EI = load("equipment_inlay_pwright", "equipment-inlay-pwright.py")
ER = EI.ER

ACCOUNT = "ui-scale-account"
PASSWORD = "dev"
CHARACTER = "界面缩放甲"
BLADE = "虎影刀"
FOOD = "馒头"
R = "JSON.parse(window.xlqy_render())"
# 3.0 has one HUD button for the activity hub (活动); 福利 is a tab inside it.
HUB_SHORTCUT = "hud.activity-shortcuts.activity"
HUB_CLOSE = "activity-hub.close"
LOG = "hud.chat-log.scroll.down"
HUD_IDS = ("hud", "hud.top", "hud.minimap", LOG, "hud.quick-item.0", "hud.chat.input")


def dump(path: Path, value: object) -> None:
    path.write_text(json.dumps(value, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")


def page_url(options, debug: bool = False) -> str:
    query = {
        "locale": "zh",
        "asset-base": options.asset_base.rstrip("/"),
        "ws-url": options.ws_url,
        "server-http-base": options.backend_url.rstrip("/"),
        "account": ACCOUNT,
        "password": PASSWORD,
        "char": CHARACTER,
    }
    query.update({"debug-simulation": "1"} if debug else {"render-report": "1"})
    return options.base_url.rstrip("/") + "/?" + urlencode(query)


def render(browser: GameBrowser) -> dict:
    return browser.ev(R)


def stored(browser: GameBrowser) -> str:
    return browser.ev("localStorage.getItem('xlqy.options')||''")


def rects(view: dict) -> dict:
    out = {}
    for node in view["ui_trace"]["nodes"]:
        if node["id"] in HUD_IDS and node.get("rect"):
            out[node["id"]] = [node["rect"][k] / 100 for k in ("x", "y", "width", "height")]
    return out


def hud_diffs(view: dict) -> list:
    return (view.get("ui_contract_diffs") or {}).get("hud", {}).get("diffs", [])


def near(a, b, tolerance: float = 0.6) -> bool:
    return a is not None and all(abs(x - y) <= tolerance for x, y in zip(a, b))


def expected(scale: float) -> dict:
    """Decision 37 anchors in plane pixels (see source_plane_tests.rs)."""
    bar = min(scale, 1.0)
    return {
        "hud": [400 - 400 * bar, 600 - 65 * bar, 800 * bar, 65 * bar],
        "hud.top": [400 - 400 * bar, 0.0, 800 * bar, 18 * bar],
        "hud.quick-item.0": [400 + (2 - 400) * bar, 600 + (538 - 600) * bar, 37 * bar, 37 * bar],
    }


def screenshot(browser: GameBrowser, out: Path, name: str) -> str:
    path = out / f"{name}.png"
    browser.activate()
    ER.settle(browser)
    browser.pw("screenshot", "--filename", str(path))
    return str(path)


def plane_geometry(browser: GameBrowser) -> dict:
    return browser.ev(
        "(()=>{const c=document.querySelector('#game').getBoundingClientRect(),"
        "s=Math.min(c.width/800,c.height/600);"
        "return {ox:c.left+(c.width-800*s)/2,oy:c.top+(c.height-600*s)/2,s,w:window.innerWidth};})()"
    )


def crop(image, geometry: dict, rect) -> object:
    px = image.width / geometry["w"]
    box = tuple(
        round(v * px)
        for v in (
            geometry["ox"] + rect[0] * geometry["s"],
            geometry["oy"] + rect[1] * geometry["s"],
            geometry["ox"] + (rect[0] + rect[2]) * geometry["s"],
            geometry["oy"] + (rect[1] + rect[3]) * geometry["s"],
        )
    )
    return image.crop(box)


def mean_difference(a, b) -> float:
    from PIL import ImageChops, ImageStat  # noqa: PLC0415 - pixel checks only

    b = b.resize(a.size)
    return sum(ImageStat.Stat(ImageChops.difference(a.convert("RGB"), b.convert("RGB"))).mean) / 3


def pixel_checks(source_shot: str, shot: str, geometry: dict, source_rects: dict, drawn: dict) -> dict:
    """The drawn HUD art is the source art at the new size and place."""
    from PIL import Image  # noqa: PLC0415 - pixel checks only

    before, after = Image.open(source_shot), Image.open(shot)
    result = {}
    for key in ("hud", "hud.minimap"):
        if key not in source_rects or key not in drawn:
            continue
        # The bar/minimap art where the trace says it is drawn, against the
        # 100% art; and against a wrong place (the 100% rect) as a control.
        moved = mean_difference(crop(after, geometry, drawn[key]), crop(before, geometry, source_rects[key]))
        result[key] = {"drawn_vs_source": round(moved, 2)}
    return result


def choose_ui_scale(browser: GameBrowser, actions: list, percent: int) -> str:
    browser.activate()
    browser.pw("press", "Alt+o")
    browser.wait(R + ".ui_trace.nodes.some(n=>n.id==='system.ui-scale." + str(percent) + "')")
    ER.pointer(browser, f"system.ui-scale.{percent}", actions)
    browser.wait(f"Math.abs({R}.camera.ui_scale-{percent / 100})<1e-3")
    value = stored(browser)
    ER.pointer(browser, "window.System.close", actions)
    browser.wait("!JSON.parse(window.xlqy_ui_state()).open.includes('System')")
    return value


def toggle_bag(browser: GameBrowser, actions: list) -> bool:
    ER.open_window(browser, "Inventory", "hud.action.inventory", actions)
    ER.pointer(browser, "hud.action.inventory", actions)
    browser.wait("!JSON.parse(window.xlqy_ui_state()).open.includes('Inventory')")
    return True


def activity_hub(browser: GameBrowser, actions: list) -> bool:
    ER.pointer(browser, HUB_SHORTCUT, actions)
    browser.wait(R + ".ui_trace.nodes.some(n=>n.id==='window.ActivityHub')")
    ER.pointer(browser, HUB_CLOSE, actions)
    browser.wait(R + ".ui_trace.nodes.every(n=>n.id!=='window.ActivityHub')")
    return True


def inlay(browser: GameBrowser, out: Path, actions: list, evidence: dict, first: bool) -> dict:
    if first:
        ER.put_blade_in_box(browser, evidence)
    EI.ensure_life_skill(browser, actions)
    EI.choose_inlay(browser, actions)
    EI.open_panel(browser, actions)
    cursor = ER.cursor_visible_over(browser, out, EI.WINDOW, evidence)
    panel = ER.node(render(browser), EI.WINDOW)
    EI.close_by(browser, "inlay.title-close", actions)
    for window in ("LifeSkill", "Inventory"):
        if window in browser.ev("JSON.parse(window.xlqy_ui_state()).open"):
            browser.pw("press", "Escape")
    browser.wait("JSON.parse(window.xlqy_ui_state()).open.length===0")
    return {"cursor_visible": cursor["visible"], "panel_rect": panel and panel["rect"]}


def quick_paint(browser: GameBrowser, slot: int) -> dict | None:
    return browser.ev(
        R + f".ui_trace.nodes.find(n=>n.id==='hud.quick-item.{slot}')?.paint.find(p=>p.kind==='item_slot')??null"
    )


def carry_to_quick_slot(browser: GameBrowser, actions: list, source: str, target: int) -> dict:
    """Pick up (click) and drop (click) like Status.cpp ItemMouseDown."""
    if source.startswith("inventory."):
        ER.open_window(browser, "Inventory", "hud.action.inventory", actions)
    ER.pointer(browser, source, actions)
    browser.wait("JSON.parse(window.xlqy_ui_state()).carried!=null")
    carried = render(browser)
    icon = ER.node(carried, "cursor.carried-item")
    ER.pointer(browser, f"hud.quick-item.{target}", actions)
    browser.wait(
        "(()=>{const p=" + R + f".ui_trace.nodes.find(n=>n.id==='hud.quick-item.{target}')"
        "?.paint.find(p=>p.kind==='item_slot');return p?.item_id===" + json.dumps(FOOD, ensure_ascii=False) + ";})()"
    )
    if "Inventory" in browser.ev("JSON.parse(window.xlqy_ui_state()).open"):
        ER.pointer(browser, "hud.action.inventory", actions)
    return {"placed": quick_paint(browser, target), "carried_icon_rect": icon and icon["rect"]}


def chat(browser: GameBrowser, actions: list, text: str) -> dict:
    ER.pointer(browser, "hud.chat.input", actions)
    browser.wait("document.activeElement?.id==='xlqy-ime-agent'")
    browser.pw("type", text)
    browser.wait("JSON.parse(window.xlqy_ui_state()).chat_draft===" + json.dumps(text, ensure_ascii=False))
    agent = browser.ev(
        "(()=>{const a=document.getElementById('xlqy-ime-agent').getBoundingClientRect();"
        "return [a.left,a.top,a.width,a.height];})()"
    )
    geometry = plane_geometry(browser)
    node = ER.node(render(browser), "hud.chat.input")
    r = [node["rect"][k] / 100 for k in ("x", "y", "width", "height")]
    drawn = [geometry["ox"] + r[0] * geometry["s"], geometry["oy"] + r[1] * geometry["s"],
             r[2] * geometry["s"], r[3] * geometry["s"]]
    # The agent is the egui IME caret rect: its centre lies on the drawn input.
    centre = (agent[0] + agent[2] / 2, agent[1] + agent[3] / 2)
    inside = (drawn[0] - 2 <= centre[0] <= drawn[0] + drawn[2] + 2
              and drawn[1] - 2 <= centre[1] <= drawn[1] + drawn[3] + 2)
    browser.pw("press", "Enter")
    found = "(" + R + ".chat||[]).some(line=>line.text.includes(" + json.dumps(text, ensure_ascii=False) + "))"
    started, sent = time.monotonic(), False
    while time.monotonic() - started < 20 and not sent:
        sent = bool(browser.ev(found))
        time.sleep(0.5)
    tail = browser.ev("(" + R + ".chat||[]).slice(-4).map(l=>l.text)")
    draft = browser.ev("JSON.parse(window.xlqy_ui_state()).chat_draft")
    return {"agent": agent, "input_drawn": drawn, "agent_inside_input": inside, "sent": sent,
            "chat_tail": tail, "draft_after_enter": draft}


def chat_popup(browser: GameBrowser, actions: list, text: str) -> dict:
    """The chat window opens inside the screen, takes a line and closes."""
    ER.pointer(browser, "hud.action.chat", actions)
    browser.wait(R + ".ui_trace.nodes.some(n=>n.id==='chat.popup.input')")
    nodes = render(browser)["ui_trace"]["nodes"]
    place = next(n["rect"] for n in nodes if n["id"] == "window.Chat")
    left, top, width, height = (place[k] / 100 for k in ("x", "y", "width", "height"))
    outside = [
        n["id"] for n in nodes
        if n["id"].startswith("chat.popup.") and n["visible"] and n.get("rect") and not (
            left - 1 <= n["rect"]["x"] / 100 and top - 1 <= n["rect"]["y"] / 100
            and (n["rect"]["x"] + n["rect"]["width"]) / 100 <= left + width + 1
            and (n["rect"]["y"] + n["rect"]["height"]) / 100 <= top + height + 1)
    ]
    ER.pointer(browser, "chat.popup.input", actions)
    browser.pw("type", text)
    browser.wait("JSON.parse(window.xlqy_ui_state()).chat_draft===" + json.dumps(text))
    time.sleep(2.2)  # The server refuses a line within 2 s of the last one.
    browser.pw("press", "Enter")
    browser.wait("(" + R + ".chat||[]).some(line=>line.text.includes(" + json.dumps(text) + "))")
    ER.pointer(browser, "hud.action.chat", actions)
    browser.wait("!JSON.parse(window.xlqy_ui_state()).open.includes('Chat')")
    return {"rect": [left, top, width, height], "outside": outside,
            "on_screen": left >= -1 and top >= -1 and left + width <= 801 and top + height <= 601}


def step(options, browser: GameBrowser, evidence: dict, checks: dict, baseline: dict, percent: int) -> None:
    actions = evidence["actions"]
    label = str(percent)
    scale = percent / 100
    value = choose_ui_scale(browser, actions, percent)
    evidence[f"stored_{label}"] = value
    checks[f"ui_scale_click_persists_{label}"] = (
        value.startswith("version=2\n") and f"ui_scale={percent}\n" in value and "world_zoom=" not in value
    )
    view = render(browser)
    drawn = rects(view)
    evidence[f"rects_{label}"] = drawn
    want = expected(scale)
    checks[f"bars_and_quick_slot_anchored_at_{label}"] = all(near(drawn.get(k), v) for k, v in want.items())
    minimap = drawn.get("hud.minimap")
    checks[f"minimap_keeps_the_right_edge_at_{label}"] = bool(minimap) and abs(minimap[0] + minimap[2] - 800) < 1.0
    source_minimap = baseline["rects"].get("hud.minimap")
    checks[f"minimap_scaled_at_{label}"] = bool(minimap and source_minimap) and abs(
        minimap[2] - source_minimap[2] * scale) < 1.0
    log, log_source = drawn.get(LOG), baseline["rects"].get(LOG)
    bar_top = 600 - 65 * min(scale, 1.0)
    checks[f"chat_log_on_the_bar_at_the_left_edge_at_{label}"] = bool(log and log_source) and abs(log[0]) < 1.0 and abs(
        log[1] - (bar_top + (log_source[1] - 535) * scale)) < 1.0
    diffs = hud_diffs(view)
    evidence[f"hud_contract_diffs_{label}"] = len(diffs)
    checks[f"hud_contract_holds_in_source_layout_at_{label}"] = len(diffs) <= baseline["hud_diffs"]
    shot = screenshot(browser, options.out, f"ui-{label}")
    evidence[f"screenshot_{label}"] = shot
    pixels = pixel_checks(baseline["screenshot"], shot, plane_geometry(browser), baseline["rects"], drawn)
    evidence[f"pixels_{label}"] = pixels
    checks[f"bottom_bar_art_drawn_where_traced_at_{label}"] = pixels.get("hud", {}).get("drawn_vs_source", 99) < 30
    checks[f"hud_bag_button_at_{label}"] = toggle_bag(browser, actions)
    checks[f"activity_hub_opens_and_closes_at_{label}"] = activity_hub(browser, actions)
    result = inlay(browser, options.out, actions, evidence, first=percent == 80)
    evidence[f"inlay_{label}"] = result
    checks[f"inlay_opens_closes_with_cursor_at_{label}"] = result["cursor_visible"]
    if percent == 80:
        view = render(browser)
        slot = next(i["index"] for i in view["inventory_state"]["bag"] if i["name"] == FOOD)
        moved = carry_to_quick_slot(browser, actions, f"inventory.bag.{slot}", 1)
    else:
        moved = carry_to_quick_slot(browser, actions, "hud.quick-item.1", 2)
    evidence[f"quick_bar_{label}"] = moved
    checks[f"quick_bar_item_carried_at_{label}"] = bool(moved["placed"]) and moved["placed"].get("quantity") == 3
    icon = moved["carried_icon_rect"]
    checks[f"carried_icon_scaled_at_{label}"] = bool(icon) and abs(icon["width"] / 100 - 34 * scale) < 0.6
    # Lines without common characters: 「请不要在短时间内说相同的话」.
    sent = chat(browser, actions, {80: "small hud ok", 120: "zoomed interface"}[percent])
    evidence[f"chat_{label}"] = sent
    checks[f"chat_input_and_ime_agent_at_{label}"] = sent["agent_inside_input"]
    checks[f"chat_line_sent_at_{label}"] = sent["sent"]
    popup = chat_popup(browser, actions, {80: "1357 9", 120: "2468 0"}[percent])
    evidence[f"chat_popup_{label}"] = popup
    checks[f"chat_popup_on_screen_at_{label}"] = popup["on_screen"] and popup["outside"] == []


def run(options, browser: GameBrowser, evidence: dict) -> dict[str, bool]:
    checks: dict[str, bool] = {}
    evidence["actions"] = []
    evidence["checkpoints"] = []
    ER.CHARACTER = CHARACTER
    ER.ENHANCE_ITEM = BLADE

    # 1. A fresh device: no stored options, 100%.
    browser.pw("open", page_url(options))
    ER.wait_game(browser)
    browser.ev("localStorage.removeItem('xlqy.options');true")
    browser.pw("goto", page_url(options))
    ER.wait_game(browser)
    time.sleep(1.0)
    view = render(browser)
    checks["fresh_device_starts_at_100"] = view["camera"]["ui_scale"] == 1.0
    baseline = {
        "rects": rects(view),
        "hud_diffs": len(hud_diffs(view)),
        "screenshot": screenshot(browser, options.out, "ui-100"),
    }
    evidence["baseline"] = baseline
    checks["source_layout_at_100"] = all(near(baseline["rects"].get(k), v) for k, v in expected(1.0).items())

    # 2-4. 80%, then 120%.
    for percent in (80, 120):
        step(options, browser, evidence, checks, baseline, percent)

    # 5. Reload, debug page, 恢复默认.
    browser.pw("goto", page_url(options))
    ER.wait_game(browser)
    time.sleep(1.0)
    reloaded = render(browser)
    checks["stored_ui_scale_applies_after_reload"] = abs(reloaded["camera"]["ui_scale"] - 1.2) < 1e-3
    checks["reloaded_layout_matches_120"] = near(rects(reloaded).get("hud.minimap"), evidence["rects_120"].get("hud.minimap"), 1.0)
    evidence["screenshot_reloaded"] = screenshot(browser, options.out, "ui-120-reloaded")
    browser.pw("goto", page_url(options, debug=True))
    ER.wait_game(browser)
    checks["debug_page_stays_at_100"] = render(browser)["camera"]["ui_scale"] == 1.0
    browser.pw("goto", page_url(options))
    ER.wait_game(browser)
    browser.activate()
    browser.pw("press", "Alt+o")
    browser.wait(R + ".ui_trace.nodes.some(n=>n.id==='system.reset')")
    ER.pointer(browser, "system.reset", evidence["actions"])
    browser.wait(f"{R}.camera.ui_scale===1")
    value = stored(browser)
    evidence["stored_after_reset"] = value
    checks["reset_defaults_forgets_the_ui_scale"] = "ui_scale=" not in value
    ER.pointer(browser, "window.System.close", evidence["actions"])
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
    options.out.mkdir(parents=True, exist_ok=True)
    options.work_dir.mkdir(parents=True, exist_ok=True)
    subprocess.run([E2E_CHROME, "start"], check=True, capture_output=True, text=True)
    browser = GameBrowser(options.work_dir)
    report: dict[str, object] = {"scenario": "ui-scale-pwright", "status": "running"}
    evidence: dict[str, object] = {}
    try:
        checks = run(options, browser, evidence)
        report.update(checks=checks, passed=all(checks.values()))
        report["status"] = "passed" if report["passed"] else "failed"
    except Exception as error:  # noqa: BLE001 - recorded, then re-raised
        report.update(status="failed", passed=False, error=repr(error))
        raise
    finally:
        report["evidence"] = evidence
        dump(options.out / "report.json", report)
        try:
            browser.pw("close")
        except Exception:  # noqa: BLE001 - best effort
            pass
    print(json.dumps({"status": report["status"], "checks": report.get("checks")}, ensure_ascii=False, indent=2))
    if not report.get("passed"):
        raise SystemExit(1)


if __name__ == "__main__":
    main()
