"""欧冶子 强化, 自动强化, 一键分解 and 自动回收 through visible Chrome and Pwright.

The 2026-11-23 equipment UI batch (2f4b78ee4, eb0213aa4, 80f6d57b2,
aefa128bd, 27c2f077a), driven like a player with real pointer clicks on the
semantic UI trace:

1. talk to 欧冶子: one click opens the 神兵工坊 on its 强化 tab with the 法器
   虎影刀 already in the box (零级装备和凡器装备不能强化), and no menu to answer;
2. opening it spends nothing, then 自动冲星 to +1: the run ends by itself at
   +1 and no 读条 (cast bar) is ever shown;
3. raise the target, start again and press 停止: the run ends 手动停止;
   then the worn pet is picked from the 已穿戴 list and enhanced once
   (until 2026-12-16 pets were not listed);
4. Esc closes the 神兵工坊, and the pet goes back to its slot;
5. 一键分解 in the 装备回收 window decomposes the plain 凡器 金鳞刀;
   a cursor is visible over the 神兵工坊 and 装备回收 (owner report 0.8.11);
6. 自动回收 on, then pick up a 金鳞刀 from the ground: the next action
   decomposes it;
7. 自动冲星 of the worn pet in the 3.0 工坊 goes on over several tries; closing
   the window ends it, and opening the window again does not go on with it.
"""

from __future__ import annotations

import argparse
import hashlib
import importlib.util
import json
import re
import subprocess
import time
from pathlib import Path
from urllib.parse import urlencode
from urllib.request import Request, urlopen

from gameplay_browser import GameBrowser
from gameplay_browser.driver import E2E_CHROME  # noqa: E402

DAILY_PATH = Path(__file__).with_name("daily-loop-first-pwright.py")
DAILY_SPEC = importlib.util.spec_from_file_location("daily_loop_pwright", DAILY_PATH)
assert DAILY_SPEC is not None and DAILY_SPEC.loader is not None
DAILY = importlib.util.module_from_spec(DAILY_SPEC)
DAILY_SPEC.loader.exec_module(DAILY)

ACCOUNT = "enhance-recycle-account"
PASSWORD = "dev"
CHARACTER = "Art强化回收"
CITY = "杭州城"
OUYEZI = "欧冶子"
OUYEZI_AT = (9579, 10951)
WORKSHOP = "equipment-workshop"
BLADE = "金鳞刀"
# 强化 refuses 凡器 and level-0 equipment (零级装备和凡器装备不能强化).
ENHANCE_ITEM = "虎影刀"
PET = "雪刃虎"
GEM = "强化宝石"
# 分解.txt for 金鳞刀: 孔雀石 (5%) else 兔毛.
DECOMPOSE_MATERIALS = ("兔毛", "孔雀石")
R = "JSON.parse(window.xlqy_render())"
RUN_BUDGET_S = 45.0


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


def post(url: str) -> int:
    with urlopen(Request(url, method="POST"), timeout=30) as response:
        response.read()
        return response.status


def render(browser: GameBrowser) -> dict:
    return browser.ev(R)


def settle(browser: GameBrowser) -> None:
    browser.ev("new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(()=>r(true))))")


def node(view: dict, identifier: str) -> dict | None:
    return next(
        (n for n in view.get("ui_trace", {}).get("nodes", []) if n.get("id") == identifier),
        None,
    )


def wait_node(browser: GameBrowser, identifier: str, enabled: bool = True) -> None:
    browser.wait(
        "(()=>{const n="
        + R
        + ".ui_trace.nodes.find(n=>n.id==="
        + json.dumps(identifier)
        + ");return !!(n?.visible&&n.rect"
        + ("&&n.interaction!=='disabled'" if enabled else "")
        + ");})()"
    )


def pointer(browser: GameBrowser, identifier: str, actions: list[dict]) -> None:
    """Hover, then click the centre of a semantic trace node (real pointer)."""
    browser.activate()
    x, y = browser.ev(
        "(()=>{let n="
        + R
        + ".ui_trace.nodes.find(n=>n.id==="
        + json.dumps(identifier, ensure_ascii=False)
        + ");if(!n?.visible||!n.rect)throw Error('missing control');"
        "let r=n.rect,c=document.querySelector('#game').getBoundingClientRect(),"
        "s=Math.min(c.width/800,c.height/600);return ["
        "Math.round(c.left+(c.width-800*s)/2+(r.x+r.width/2)/100*s),"
        "Math.round(c.top+(c.height-600*s)/2+(r.y+r.height/2)/100*s)];})()"
    )
    browser.pw("hover-at", str(x), str(y))
    settle(browser)
    browser.pw("click-at", str(x), str(y), "--button", "left")
    settle(browser)
    actions.append({"driver": "pwright-cdp", "kind": "semantic-pointer", "target": identifier})


def bag_count(view: dict, name: str, enchant: int | None = None) -> int:
    return sum(
        item["quantity"]
        for item in view["inventory_state"]["bag"]
        if item["name"] == name and (enchant is None or item["enchant"] == enchant)
    )


def box_blade(view: dict) -> dict | None:
    return next(
        (i for i in view["inventory_state"]["craft"] if i["name"] == ENHANCE_ITEM), None
    )


def box_pet(view: dict) -> dict | None:
    return next((i for i in view["inventory_state"]["craft"] if i["name"] == PET), None)


def enhance_the_worn_pet(browser: GameBrowser, actions: list[dict]) -> dict:
    """Pick the pet in the 已穿戴 list and press 强化一次 at star 0 (a failure
    there drops nothing, so the gem count is the proof that the step ran)."""
    pointer(browser, "workshop.source.equipped", actions)
    wait_node(browser, "workshop.item.0")
    pointer(browser, "workshop.item.0", actions)
    browser.wait(
        R + ".inventory_state.craft.some(i=>i.name===" + json.dumps(PET, ensure_ascii=False) + ")"
    )
    wait_node(browser, "workshop.enhance.once")
    before = render(browser)
    gems = bag_count(before, GEM)
    pointer(browser, "workshop.enhance.once", actions)
    browser.wait(
        "(()=>{const b="
        + R
        + ".inventory_state.bag;return b.filter(i=>i.name==="
        + json.dumps(GEM, ensure_ascii=False)
        + ").reduce((n,i)=>n+i.quantity,0)==="
        + str(gems - 1)
        + ";})()"
    )
    after = render(browser)
    return {
        "star_before": (box_pet(before) or {}).get("enchant"),
        "star_after": (box_pet(after) or {}).get("enchant"),
        "gems_before": gems,
        "gems_after": bag_count(after, GEM),
    }


def chat_texts(view: dict) -> list[str]:
    return [line["text"] for line in view.get("chat", [])]


def new_lines(view: dict, before: int) -> list[str]:
    return chat_texts(view)[before:]


def cast_visible(view: dict) -> bool:
    return view.get("cast_preparation") is not None or node(view, "hud.cast") is not None


def checkpoint(browser: GameBrowser, out: Path, name: str, evidence: dict) -> None:
    path = out / f"{name}.png"
    browser.activate()
    browser.pw("screenshot", "--filename", str(path))
    evidence["checkpoints"].append({"name": name, "file": path.name, "sha256": sha256(path)})


def cursor_visible_over(browser: GameBrowser, out: Path, window: str, evidence: dict) -> dict:
    """A cursor is visible over the open `window` (owner report 0.8.11).

    The OS cursor is hidden while the source cursor is drawn, so either the
    canvas keeps an OS cursor (CSS `cursor` is not `none`) or the source
    cursor image is painted on top: with the pointer at P the pixels of the
    traced `cursor.source` rectangle differ from the same pixels with the
    pointer moved away to Q (still over the window). CDP screenshots never
    include the OS cursor, so only the canvas pixels are compared.
    """
    from PIL import Image, ImageChops  # noqa: PLC0415 - only the cursor check needs Pillow

    plane = (
        "(()=>{const c=document.querySelector('#game').getBoundingClientRect(),"
        "s=Math.min(c.width/800,c.height/600);"
        "return {ox:c.left+(c.width-800*s)/2,oy:c.top+(c.height-600*s)/2,s,"
        "dpr:window.devicePixelRatio,"
        "css:getComputedStyle(document.querySelector('#game')).cursor};})()"
    )
    g = browser.ev(plane)
    w = node(render(browser), window)
    assert w and w.get("rect"), f"{window} is not open"
    r = {k: v / 100 for k, v in w["rect"].items()}
    p = (round(g["ox"] + (r["x"] + 24) * g["s"]), round(g["oy"] + (r["y"] + r["height"] * 0.5) * g["s"]))
    q = (round(p[0] + 60 * g["s"]), round(p[1] + 40 * g["s"]))
    shots = []
    cursor = None
    css = None
    for index, (x, y) in enumerate((p, q)):
        browser.activate()
        browser.pw("hover-at", str(x), str(y))
        settle(browser)
        time.sleep(0.3)
        settle(browser)
        if index == 0:
            cursor = node(render(browser), "cursor.source")
            css = browser.ev(plane)["css"]
        path = out / f"cursor-over-{window}-{'p' if index == 0 else 'q'}.png"
        browser.pw("screenshot", "--filename", str(path))
        shots.append(path)
    changed = 0.0
    if cursor and cursor.get("rect"):
        c = {k: v / 100 for k, v in cursor["rect"].items()}
        first, second = (Image.open(shot).convert("RGB") for shot in shots)
        px = first.width / browser.ev("window.innerWidth")
        box = tuple(
            round(v * px)
            for v in (
                g["ox"] + c["x"] * g["s"],
                g["oy"] + c["y"] * g["s"],
                g["ox"] + (c["x"] + c["width"]) * g["s"],
                g["oy"] + (c["y"] + c["height"]) * g["s"],
            )
        )
        diff = ImageChops.difference(first.crop(box), second.crop(box)).convert("L")
        values = list(diff.getdata())
        changed = sum(1 for v in values if v > 24) / max(1, len(values))
    result = {
        "window": window,
        "pointer": p,
        "away": q,
        "canvas_cursor_css": css,
        "source_cursor_traced": cursor is not None,
        "source_cursor_pixels_changed": round(changed, 4),
        "screenshots": [shot.name for shot in shots],
    }
    result["visible"] = css != "none" or changed > 0.05
    evidence.setdefault("cursor_checks", []).append(result)
    return result


def wait_game(browser: GameBrowser) -> None:
    browser.wait("window.xlqy_ready===true&&document.visibilityState==='visible'")
    browser.wait(
        "(()=>{const s=JSON.parse(window.xlqy_session_state()),r="
        + R
        + ";return s.screen==='Game'&&r.hud?.name==="
        + json.dumps(CHARACTER, ensure_ascii=False)
        + "&&r.map.name==="
        + json.dumps(CITY, ensure_ascii=False)
        + "&&r.map.ready&&r.player.sprite_drawn;})()"
    )
    browser.activate()
    browser.ready()


def open_window(browser: GameBrowser, window: str, button: str, actions: list[dict]) -> None:
    if window not in browser.ev("JSON.parse(window.xlqy_ui_state()).open"):
        pointer(browser, button, actions)
    browser.wait("JSON.parse(window.xlqy_ui_state()).open.includes(" + json.dumps(window) + ")")


def put_blade_in_box(browser: GameBrowser, evidence: dict) -> None:
    """Carry ENHANCE_ITEM from the bag into the 生活技能 box (the inlay and UI
    scale proofs start there; this proof uses the 神兵工坊 instead)."""
    actions = evidence["actions"]
    open_window(browser, "Inventory", "hud.action.inventory", actions)
    browser.wait(R + ".semantic_ids.includes('inventory.bag.0')")
    view = render(browser)
    slot = next(i for i in view["inventory_state"]["bag"] if i["name"] == ENHANCE_ITEM)["index"]
    pointer(browser, f"inventory.bag.{slot}", actions)
    browser.wait(
        "JSON.parse(window.xlqy_ui_state()).carried?.source===" + json.dumps(f"Bag:{slot}")
    )
    open_window(browser, "LifeSkill", "hud.action.crafting", actions)
    pointer(browser, "life-skill.slot.0", actions)
    browser.wait(
        "(()=>{const r="
        + R
        + ";return r.inventory_state.craft.some(i=>i.name==="
        + json.dumps(ENHANCE_ITEM, ensure_ascii=False)
        + "&&i.enchant===0);})()"
    )


def enhance_running(view: dict) -> bool:
    """强化一次 is refused exactly while a run is going (the box holds an
    item that can still be enhanced for the whole proof)."""
    once = node(view, "workshop.enhance.once")
    return once is not None and once.get("interaction") == "disabled"


def talk_to_ouyezi(browser: GameBrowser) -> dict:
    """One click on 欧冶子 opens the 神兵工坊 (no 强化装备 menu since
    2026-11-28), which takes the first bag equipment into its box."""
    view = render(browser)
    npcs = [e for e in view["entities"] if e["kind"] == "npc" and e["name"] == OUYEZI]
    assert npcs, f"{OUYEZI} not visible from {view['player']['predicted']}"
    target = min(
        npcs,
        key=lambda e: abs(e["world_x"] - OUYEZI_AT[0]) + abs(e["world_y"] - OUYEZI_AT[1]),
    )
    browser.ev("window.xlqy_cmd(" + json.dumps("clickid " + target["id"]) + ");true")
    wait_node(browser, "workshop.enhance.auto")
    view = render(browser)
    return {
        "npc": target["id"],
        "workshop": node(view, WORKSHOP) is not None,
        "box": (box_blade(view) or {}).get("name"),
        "dialogue_after": view.get("dialogue"),
    }


def run_until_summary(browser: GameBrowser, chat_before: int, evidence_rows: list) -> dict:
    """Sample every frame batch until the 自动强化结束 summary line arrives."""
    started = time.monotonic()
    cast_samples = 0
    samples = 0
    stars = []
    while time.monotonic() - started < RUN_BUDGET_S:
        view = render(browser)
        samples += 1
        if cast_visible(view):
            cast_samples += 1
            evidence_rows.append({"cast_preparation": view.get("cast_preparation")})
        blade = box_blade(view)
        if blade and (not stars or stars[-1] != blade["enchant"]):
            stars.append(blade["enchant"])
        summary = [line for line in new_lines(view, chat_before) if "自动强化结束" in line]
        if summary:
            return {
                "summary": summary[-1],
                "lines": new_lines(view, chat_before),
                "stars": stars,
                "samples": samples,
                "cast_samples": cast_samples,
                "elapsed_s": round(time.monotonic() - started, 2),
                "final_star": (box_blade(view) or {}).get("enchant"),
                "gems": bag_count(view, GEM),
            }
        time.sleep(0.1)
    view = render(browser)
    nodes = [node for node in view["ui_trace"]["nodes"] if str(node["id"]).startswith("workshop.enhance")]
    raise AssertionError({"auto_enhance_timeout": stars, "lines": new_lines(view, chat_before), "workshop": nodes})


def run(options, browser: GameBrowser, evidence: dict) -> None:
    actions = evidence["actions"]
    browser.pw("open", page_url(options))
    wait_game(browser)
    start = render(browser)
    evidence["start"] = {
        "plain_blades": bag_count(start, BLADE, 0),
        "gems": bag_count(start, GEM),
        "numen": start["character_state"]["numen"],
        "gold": start["character_state"]["gold"],
    }

    # 1. 欧冶子: one click opens the 神兵工坊 with the 虎影刀 in its box.
    evidence["ouyezi"] = talk_to_ouyezi(browser)
    checkpoint(browser, options.out, "01-workshop-enhance", evidence)

    # 2. Opening spends nothing; 自动冲星 to +1, never a 读条.
    opened = render(browser)
    evidence["open"] = {
        "gems_before": evidence["start"]["gems"],
        "gems_after": bag_count(opened, GEM),
        "star": (box_blade(opened) or {}).get("enchant"),
    }
    evidence["cursor_workshop"] = cursor_visible_over(browser, options.out, WORKSHOP, evidence)
    chat_before = len(chat_texts(render(browser)))
    cast_rows: list[dict] = []
    evidence["cast_rows"] = cast_rows
    pointer(browser, "workshop.enhance.auto", actions)
    evidence["auto_to_one"] = run_until_summary(browser, chat_before, cast_rows)
    checkpoint(browser, options.out, "02-auto-enhance-plus-one", evidence)

    # 3. A longer target, then 停止 (the same button while a run is going).
    # Steps are 600 ms apart, so aim far enough (+11) that the run is still
    # going when 停止 lands.
    for _ in range(10):
        pointer(browser, "workshop.enhance.plus", actions)
    wait_node(browser, "workshop.enhance.auto")
    chat_before = len(chat_texts(render(browser)))
    pointer(browser, "workshop.enhance.auto", actions)
    pointer(browser, "workshop.enhance.auto", actions)
    stopped = run_until_summary(browser, chat_before, cast_rows)
    time.sleep(2.0)
    after_stop = render(browser)
    stopped["gems_two_seconds_later"] = bag_count(after_stop, GEM)
    stopped["running_after_stop"] = enhance_running(after_stop)
    evidence["stop"] = stopped
    checkpoint(browser, options.out, "03-auto-enhance-stopped", evidence)

    evidence["pet"] = enhance_the_worn_pet(browser, actions)
    checkpoint(browser, options.out, "03b-pet-enhanced", evidence)

    # 4. Esc closes the 神兵工坊 (KmGame::ShowExit). The first Esc may only
    # clear the selected 欧冶子.
    browser.activate()
    for _ in range(2):
        browser.pw("press", "Escape")
        time.sleep(0.5)
        if node(render(browser), WORKSHOP) is None:
            break
    evidence["workshop_after_esc"] = node(render(browser), WORKSHOP) is not None
    browser.wait(
        "!" + R + ".inventory_state.craft.some(i=>i.name===" + json.dumps(PET, ensure_ascii=False) + ")"
    )
    evidence["pet"]["in_bag_after_close"] = bag_count(render(browser), PET)

    # 5. 一键分解 takes the plain 凡器.
    open_window(browser, "Inventory", "hud.action.inventory", actions)
    pointer(browser, "inventory.recycle", actions)
    wait_node(browser, "recycle.decompose")
    evidence["cursor_recycle"] = cursor_visible_over(browser, options.out, "equipment-recycle", evidence)
    before = render(browser)
    decompose = {
        "plain_blades_before": bag_count(before, BLADE, 0),
        "materials_before": {m: bag_count(before, m) for m in DECOMPOSE_MATERIALS},
    }
    pointer(browser, "recycle.decompose", actions)
    browser.wait(
        "(()=>{const b="
        + R
        + ".inventory_state.bag;return !b.some(i=>i.name==="
        + json.dumps(BLADE, ensure_ascii=False)
        + "&&i.enchant===0);})()"
    )
    time.sleep(0.5)
    after = render(browser)
    decompose.update(
        plain_blades_after=bag_count(after, BLADE, 0),
        # The 法器 stays whatever its star: the step already in flight when
        # 停止 is pressed may fail, and a failure drops the +1 back to +0.
        enhanced_blades_after=sum(
            1
            for i in after["inventory_state"]["bag"] + after["inventory_state"]["craft"]
            if i["name"] == ENHANCE_ITEM
        ),
        materials_after={m: bag_count(after, m) for m in DECOMPOSE_MATERIALS},
    )
    evidence["decompose"] = decompose
    checkpoint(browser, options.out, "04-one-click-decompose", evidence)

    # 6. 自动回收 on, then a picked-up 金鳞刀 is decomposed on the next action.
    pointer(browser, "recycle.auto.enabled", actions)
    time.sleep(1.0)
    pointer(browser, "recycle.close", actions)
    browser.wait(R + ".ui_trace.nodes.every(n=>n.id!=='equipment-recycle')")
    baseline = browser.ev("JSON.parse(window.xlqy_action_history(0)).latest")
    chat_before = len(chat_texts(render(browser)))
    materials_before = {m: bag_count(render(browser), m) for m in DECOMPOSE_MATERIALS}
    status = post(
        options.backend_url.rstrip("/")
        + "/debug/simulation/pickup/showcase?"
        + urlencode({"player": CHARACTER, "batch": 1, "equipment": "true"})
    )
    assert status == 204, status
    browser.wait(
        "(()=>{const e="
        + R
        + ".entities.find(e=>(e.kind==='item'||e.kind==='floor_item')&&e.name==="
        + json.dumps(BLADE, ensure_ascii=False)
        + ");return !!e?.id;})()"
    )
    floor = browser.ev(
        R
        + ".entities.find(e=>(e.kind==='item'||e.kind==='floor_item')&&e.name==="
        + json.dumps(BLADE, ensure_ascii=False)
        + ")"
    )
    browser.ev("window.xlqy_cmd(" + json.dumps("clickid " + floor["id"]) + ");true")
    browser.wait(
        "(()=>{const h=JSON.parse(window.xlqy_action_history("
        + str(baseline)
        + "));return h.events.some(e=>e.kind==='pickup'&&e.target_id==="
        + json.dumps(floor["id"])
        + "&&e.result==='accepted');})()"
    )
    # The next player action settles 自动回收 before it runs.
    me = render(browser)["player"]["confirmed"]
    browser.ev("window.xlqy_cmd(" + json.dumps(f"walk {round(me[0]) + 64} {round(me[1])}") + ");true")
    browser.wait(
        "(()=>{const r="
        + R
        + ";return r.chat.slice("
        + str(chat_before)
        + ").some(l=>l.text.includes('自动回收'))&&!r.inventory_state.bag.some(i=>i.name==="
        + json.dumps(BLADE, ensure_ascii=False)
        + "&&i.enchant===0);})()"
    )
    view = render(browser)
    evidence["auto_recycle"] = {
        "floor_item": floor["id"],
        "lines": [line for line in new_lines(view, chat_before) if "自动回收" in line],
        "plain_blades_after": bag_count(view, BLADE, 0),
        "materials_before": materials_before,
        "materials_after": {m: bag_count(view, m) for m in DECOMPOSE_MATERIALS},
    }
    checkpoint(browser, options.out, "05-auto-recycle-pickup", evidence)

    # 7. A run in the 3.0 工坊 ends with its window.
    evidence["workshop_run"] = workshop_run(browser, actions)
    checkpoint(browser, options.out, "06-workshop-run", evidence)


def workshop_run(browser: GameBrowser, actions: list[dict]) -> dict:
    def gems() -> int:
        return bag_count(render(browser), GEM)

    def open_pets() -> None:
        pointer(browser, "hud.v3-shortcuts.workshop", actions)
        wait_node(browser, "v3.alchemy.tab.pet_mount")
        pointer(browser, "v3.alchemy.tab.pet_mount", actions)
        wait_node(browser, "v3.workshop.pet.auto_start")

    # The open bag lies over the shortcuts.
    pointer(browser, "hud.action.inventory", actions)
    browser.wait("!" + R + ".semantic_ids.includes('inventory.bag.0')")
    open_pets()
    begin = gems()
    pointer(browser, "v3.workshop.pet.auto_start", actions)
    deadline = time.time() + RUN_BUDGET_S
    while gems() > begin - 3 and time.time() < deadline:
        time.sleep(0.05)
    running = node(render(browser), "v3.workshop.pet.auto_stop") is not None
    pointer(browser, "v3.alchemy.close", actions)
    time.sleep(1.5)
    closed = gems()
    time.sleep(2.5)
    later = gems()
    open_pets()
    time.sleep(2.5)
    return {
        "gems_at_start": begin,
        "running_before_close": running,
        "gems_after_close": closed,
        "gems_later": later,
        "gems_after_reopening": gems(),
    }


def assess(evidence: dict) -> dict[str, bool]:
    ouyezi = evidence["ouyezi"]
    auto = evidence["auto_to_one"]
    stop = evidence["stop"]
    decompose = evidence["decompose"]
    recycle = evidence["auto_recycle"]
    stars = re.search(r"\+(\d+) → \+(\d+)", auto["summary"])
    run_7 = evidence["workshop_run"]
    checks = {
        "closing_the_workshop_ends_its_run": run_7["running_before_close"]
        and run_7["gems_at_start"] - run_7["gems_after_close"] >= 3
        and run_7["gems_after_close"] == run_7["gems_later"] == run_7["gems_after_reopening"],
        "one_click_opens_the_workshop": ouyezi["workshop"]
        and ouyezi["box"] == ENHANCE_ITEM
        and not (ouyezi["dialogue_after"] or {}).get("requires_response"),
        "opening_spends_nothing": evidence["open"]["gems_before"]
        == evidence["open"]["gems_after"]
        and evidence["open"]["star"] == 0,
        "auto_enhance_ends_itself_at_plus_one": auto["final_star"] == 1
        and stars is not None
        and stars.groups() == ("0", "1")
        and auto["gems"] < evidence["open"]["gems_after"],
        "no_enhance_cast_bar": not evidence["cast_rows"]
        and auto["cast_samples"] == 0
        and stop["cast_samples"] == 0
        and auto["samples"] > 0,
        "stop_ends_the_run": "手动停止" in stop["summary"]
        and not stop["running_after_stop"]
        and stop["gems_two_seconds_later"] == stop["gems"],
        "the_worn_pet_is_listed_and_enhanced": evidence["pet"]["star_before"] == 0
        and evidence["pet"]["star_after"] in (0, 1)
        and evidence["pet"]["gems_after"] == evidence["pet"]["gems_before"] - 1
        and evidence["pet"]["in_bag_after_close"] == 0,
        "esc_closes_the_workshop": not evidence["workshop_after_esc"],
        "one_click_decompose_takes_the_plain_fan_qi": decompose["plain_blades_before"] >= 1
        and decompose["plain_blades_after"] == 0
        and decompose["enhanced_blades_after"] >= 1
        and sum(decompose["materials_after"].values())
        > sum(decompose["materials_before"].values()),
        "a_cursor_is_visible_over_the_workshop_and_recycle": evidence["cursor_workshop"]["visible"]
        and evidence["cursor_recycle"]["visible"],
        "auto_recycle_decomposes_picked_up_equipment": bool(recycle["lines"])
        and recycle["plain_blades_after"] == 0
        and sum(recycle["materials_after"].values())
        > sum(recycle["materials_before"].values()),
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
    assert not options.out.exists(), "preserve prior enhance/recycle evidence"
    options.work_dir.mkdir(parents=True)
    options.out.mkdir(parents=True)

    subprocess.run([E2E_CHROME, "start"], check=True, capture_output=True, text=True)
    chrome = subprocess.run(
        [E2E_CHROME, "status"], check=True, capture_output=True, text=True
    ).stdout.strip()
    browser = GameBrowser(options.work_dir)
    evidence: dict = {
        "status": "running",
        "scenario": "enhance-auto-enhance-decompose-auto-recycle-pwright",
        "chrome": chrome,
        "actions": [],
        "checkpoints": [],
    }
    opened = False
    try:
        opened = True
        run(options, browser, evidence)
        checks = assess(evidence)
        evidence.update(status="passed", passed=True, checks=checks)
    except Exception as error:
        evidence.update(status="failed", passed=False, error=str(error))
        try:
            evidence["failure"] = {
                "render_chat": render(browser).get("chat", [])[-12:],
                "ui": browser.ev("JSON.parse(window.xlqy_ui_state())"),
                "workshop_nodes": [
                    {k: n.get(k) for k in ("id", "visible", "rect", "text")}
                    for n in render(browser)["ui_trace"]["nodes"]
                    if str(n["id"]).startswith("workshop.")
                ],
                "inventory": {
                    k: [(i.get("index"), i["name"]) for i in v]
                    for k, v in render(browser)["inventory_state"].items()
                    if isinstance(v, list) and k in ("bag", "craft", "equipment", "equip")
                },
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
        if opened:
            try:
                browser.pw("close")
            except Exception:  # noqa: BLE001, S110 - retain the primary result
                pass
        print(json.dumps({"status": evidence["status"], "actions": len(evidence["actions"])}))


if __name__ == "__main__":
    main()
