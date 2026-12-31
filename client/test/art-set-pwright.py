#!/usr/bin/env python3
"""界面图片 (original or enlarged pictures) in a real browser.

Driven by ``server/crates/server/tests/art_set_pwright_e2e.rs``. The package
must hold both sets (``tools/art_sets.py``). Every control is clicked with the
real pointer:

1. a fresh device shows the original pictures and fetches no enlarged one;
2. 系统设置 (Alt+O) -> 高清: the choice is stored, enlarged pictures are
   fetched and drawn in exactly the same places, the people of the town too;
3. a reload keeps the choice;
4. 原版 brings the original back: the bar and the bag look as at the start.

The world and the bag are photographed with both sets (``world-*.png``, ``bag-*.png``) for the owner to compare.
"""

from __future__ import annotations

import argparse
import importlib.util
import json
import subprocess
import time
from pathlib import Path

from gameplay_browser import GameBrowser
from gameplay_browser.driver import E2E_CHROME

SPEC = importlib.util.spec_from_file_location("ui_scale_pwright", Path(__file__).with_name("ui-scale-pwright.py"))
assert SPEC is not None and SPEC.loader is not None
UI = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(UI)
ER, R = UI.ER, UI.R

FETCHED = "performance.getEntriesByType('resource').map(e=>new URL(e.name).pathname)"
ENLARGED = "(" + FETCHED + ".filter(p=>p.includes('/assets/hd/')||p.includes('/assets/bc/')))"


# How far the edge of an enlarged drawing may be from the original's, and the
# block of 4 pixels up to which a block picture goes on to the right and below.
EDGE, BLOCK = 3, 4


def is_enlarged(address: str) -> bool:
    """A WebP copy or, where the graphics card reads them, a block picture."""
    return any(folder in f"/{address}" for folder in ("/hd/", "/bc/"))


def choose(browser: GameBrowser, actions: list, name: str) -> str:
    browser.activate()
    browser.pw("press", "Alt+o")
    browser.wait(R + f".ui_trace.nodes.some(n=>n.id==='system.art.{name}')")
    ER.pointer(browser, f"system.art.{name}", actions)
    line = "art=enlarged" if name == "enlarged" else "art=original"
    browser.wait("(localStorage.getItem('xlqy.options')||'').includes('" + line + "')")
    ER.pointer(browser, "window.System.close", actions)
    browser.wait("!JSON.parse(window.xlqy_ui_state()).open.includes('System')")
    return UI.stored(browser)


def bag(browser: GameBrowser, out: Path, actions: list, name: str) -> dict:
    """The world and the bag window with one set: photographs, and where the bag is."""
    time.sleep(3.0)
    world = UI.screenshot(browser, out, f"world-{name}")
    ER.open_window(browser, "Inventory", "hud.action.inventory", actions)
    time.sleep(3.0)
    shot = UI.screenshot(browser, out, f"bag-{name}")
    view = UI.render(browser)
    nodes = {n["id"]: n["rect"] for n in view["ui_trace"]["nodes"]
             if n.get("rect") and (n["id"] == "window.Inventory" or n["id"].startswith("inventory.bag."))}
    ER.pointer(browser, "hud.action.inventory", actions)
    browser.wait("!JSON.parse(window.xlqy_ui_state()).open.includes('Inventory')")
    return {"screenshot": shot, "world": world, "rects": nodes, "hud": UI.rects(view), "geometry": UI.plane_geometry(browser)}


def people(browser: GameBrowser) -> dict[str, dict]:
    """The people standing in view: their picture's address and, over one whole
    idle motion, the box (left, top, right, bottom) their figure was drawn in."""
    found: dict[str, dict] = {}
    for _ in range(12):
        for entity in UI.render(browser)["entities"]:
            frame = entity["pick_frame"]
            if entity["interaction"] != "talk" or not frame or entity["rendered_as"] != "sprite":
                continue
            low, high = frame["min"], frame["max"]
            person = found.setdefault(entity["id"], {"name": entity["name"], "box": [*low, *high]})
            box = person["box"]
            person["box"] = [min(box[0], low[0]), min(box[1], low[1]), max(box[2], high[0]), max(box[3], high[1])]
            person["picture"] = entity["texture_url"]
        time.sleep(0.2)
    return found


def difference(a: dict, b: dict, rect: list) -> float:
    from PIL import Image  # noqa: PLC0415 - pixel checks only

    crops = [UI.crop(Image.open(side["screenshot"]), side["geometry"], rect) for side in (a, b)]
    return round(UI.mean_difference(*crops), 3)


def run(options, browser: GameBrowser, evidence: dict) -> dict[str, bool]:
    checks: dict[str, bool] = {}
    actions = evidence["actions"] = []
    ER.CHARACTER = UI.CHARACTER

    # 1. A fresh device.
    browser.pw("open", UI.page_url(options))
    ER.wait_game(browser)
    browser.ev("localStorage.removeItem('xlqy.options');true")
    browser.pw("goto", UI.page_url(options))
    ER.wait_game(browser)
    browser.ev("performance.setResourceTimingBufferSize(20000);true")
    time.sleep(2.0)
    people_before = people(browser)
    original = bag(browser, options.out, actions, "original")
    evidence["fetched_enlarged_at_start"] = browser.ev(ENLARGED)
    checks["fresh_device_fetches_no_enlarged_picture"] = evidence["fetched_enlarged_at_start"] == []

    # 2. The enlarged pictures.
    evidence["stored_enlarged"] = choose(browser, actions, "enlarged")
    browser.wait(ENLARGED + ".length>0")
    enlarged = bag(browser, options.out, actions, "enlarged")
    fetched = browser.ev(ENLARGED)
    evidence["fetched_enlarged"] = len(fetched)
    checks["enlarged_pictures_are_fetched"] = any("/ui/" in path for path in fetched) and any(
        "/items/" in path for path in fetched)
    checks["enlarged_map_pictures_are_fetched"] = any(
        "/tiles/" in path or "/img/" in path for path in fetched)
    people_after = people(browser)
    evidence["people"] = [people_before, people_after]
    redrawn = [key for key, person in people_after.items()
               if key in people_before and is_enlarged(person["picture"])]
    moved = {key: [round(after - before, 1) for before, after in
                   zip(people_before[key]["box"], people_after[key]["box"], strict=True)] for key in redrawn}
    evidence["people_moved"] = moved
    checks["people_are_drawn_from_enlarged_sheets"] = bool(redrawn) and not any(
        is_enlarged(person["picture"]) for person in people_before.values())
    checks["people_stand_where_they_stood"] = all(
        max(map(abs, box[:2])) <= EDGE and all(-EDGE <= side <= EDGE + BLOCK for side in box[2:]) for box in moved.values())
    checks["everything_stays_in_its_place"] = (
        original["rects"] == enlarged["rects"] != {} and original["hud"] == enlarged["hud"] != {})

    # 3. A reload.
    browser.pw("goto", UI.page_url(options))
    ER.wait_game(browser)
    time.sleep(2.0)
    reloaded = bag(browser, options.out, actions, "enlarged-reloaded")
    checks["a_reload_keeps_the_enlarged_pictures"] = len(browser.ev(ENLARGED)) > 0

    # 4. Back to the original.
    evidence["stored_original"] = choose(browser, actions, "original")
    time.sleep(2.0)
    back = bag(browser, options.out, actions, "original-again")
    window = original["rects"]["window.Inventory"]
    places = {"bag": [window[k] / 100 for k in ("x", "y", "width", "height")], "bar": original["hud"]["hud"]}
    evidence["pixels"] = {name: {
        "original_and_enlarged": difference(original, enlarged, rect),
        "enlarged_and_reloaded": difference(enlarged, reloaded, rect),
        "original_and_back": difference(original, back, rect),
    } for name, rect in places.items()}
    seen = evidence["pixels"]["bag"]
    checks["the_two_sets_look_different"] = seen["original_and_enlarged"] > 2 * max(seen["original_and_back"], 0.1)
    checks["the_reload_draws_the_enlarged_bag"] = seen["enlarged_and_reloaded"] < seen["original_and_enlarged"] / 2
    checks["the_original_comes_back"] = seen["original_and_back"] < seen["original_and_enlarged"] / 2
    return checks


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("base-url", "backend-url", "ws-url", "asset-base"):
        parser.add_argument(f"--{name}", required=True)
    for name in ("work-dir", "out"):
        parser.add_argument(f"--{name}", type=Path, required=True)
    options = parser.parse_args()
    options.work_dir, options.out = options.work_dir.resolve(), options.out.resolve()
    for folder in (options.out, options.work_dir):
        folder.mkdir(parents=True, exist_ok=True)
    subprocess.run([E2E_CHROME, "start"], check=True, capture_output=True, text=True)
    browser = GameBrowser(options.work_dir)
    report: dict[str, object] = {"scenario": "art-set-pwright", "status": "failed"}
    evidence: dict[str, object] = {}
    try:
        checks = run(options, browser, evidence)
        report["checks"] = checks
        report["status"] = "passed" if all(checks.values()) else "failed"
    except Exception as error:  # noqa: BLE001 - recorded, then re-raised
        report["error"] = repr(error)
        raise
    finally:
        report["evidence"] = evidence
        UI.dump(options.out / "report.json", report)
        try:
            browser.pw("close")
        except Exception:  # noqa: BLE001 - best effort
            pass
    print(json.dumps({"status": report["status"], "checks": checks, "pixels": evidence["pixels"]}, indent=2))
    if report["status"] != "passed":
        raise SystemExit(1)


if __name__ == "__main__":
    main()
