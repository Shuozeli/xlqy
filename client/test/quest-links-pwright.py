"""Click the names in quest texts and see whether the character gets there.

A plan (JSON) lists characters with quests in progress. For every quest the
script opens the 任务 window, picks the quest, clicks one link of its text with
the real pointer and waits until the character stands still. Where it must end
is read from data/, not from the client: the place of the clicked person or
monster, on the map the plan names when there is a choice.

`production_quest_links_pwright_e2e` runs a short plan that also accepts 序言;
`production_main_quest_links_pwright_e2e` runs every step of every main quest.

XLQY_QUEST_LINKS_DELAY_MS adds that much to every answer of the server (half of
it each way) and writes the order of the messages to messages.log;
XLQY_QUEST_LINKS_ACCOUNT plays one character of the plan only.
"""

from __future__ import annotations

import argparse
import importlib.util
import json
import os
import subprocess
import time
from pathlib import Path
from urllib.parse import urlencode

from gameplay_browser import GameBrowser
from gameplay_browser.driver import E2E_CHROME
from slow_link import SlowLink

DAILY_PATH = Path(__file__).with_name("daily-loop-first-pwright.py")
DAILY_SPEC = importlib.util.spec_from_file_location("daily_loop_pwright", DAILY_PATH)
assert DAILY_SPEC is not None and DAILY_SPEC.loader is not None
DAILY = importlib.util.module_from_spec(DAILY_SPEC)
DAILY_SPEC.loader.exec_module(DAILY)

DATA = Path(__file__).resolve().parents[2] / "data"
R = "JSON.parse(window.xlqy_render())"
LINKS = ("tasks.detail.text-link.", "tasks.detail.npc-link.")
# As close as the walk brings a character to somebody behind a counter.
BESIDE = 400
# The longest way on foot crosses several maps.
WALK_SECONDS = 900


def places() -> dict[str, list[tuple[str, float | None, float | None]]]:
    """Everybody the server places, by name: map and world point. A monster
    that is spread over its map has no point."""
    found: dict[str, list] = {}
    fixed = json.loads((DATA / "monsters/by_map.json").read_text(encoding="utf-8"))
    for map_name, rows in fixed.items():
        for row in rows:
            found.setdefault(row["name"], []).append((map_name, row["x"], row["y"]))
    spread = json.loads((DATA / "monsters/populations.json").read_text(encoding="utf-8"))
    for row in spread["rows"]:
        found.setdefault(row["name"], []).append((row["map_name"], None, None))
    called = json.loads((DATA / "monsters/quest_target_spawns.json").read_text(encoding="utf-8"))
    for group in called["groups"]:
        for x, y in group["positions"]:
            found.setdefault(group["name"], []).append((group["map"], x, y))
    names = json.loads((DATA / "tasks/quest_link_names.json").read_text(encoding="utf-8"))
    for row in names["names"]:
        if row["name"] in found:
            found.setdefault(row["text"], []).extend(found[row["name"]])
    return found


def map_names() -> dict[str, str]:
    grounds = json.loads((DATA / "maps/obstacles/catalogue.json").read_text(encoding="utf-8"))
    names = {row["name"]: row["name"] for row in grounds["maps"]}
    other = json.loads((DATA / "tasks/quest_link_names.json").read_text(encoding="utf-8"))
    names.update({row["text"]: row["name"] for row in other["names"] if row["name"] in names})
    return names


def shown(node: dict) -> str:
    return "".join(
        str(paint.get("value", "")) for paint in node.get("paint", []) if paint.get("kind") == "text"
    )


def nodes(browser: GameBrowser, prefix: str) -> list[dict]:
    return browser.ev(
        "(()=>" + R + ".ui_trace.nodes.filter(n=>n.rect&&n.id.startsWith("
        + json.dumps(prefix) + ")))()"
    )


def state(browser: GameBrowser) -> dict:
    return browser.ev(
        "(()=>{const r=" + R + ";return {map:r.map.name,ready:r.map.ready,"
        "at:r.player.confirmed,moving:r.player.moving||r.player.run_active,"
        "resting:r.player.action==='打坐',dialogue:!!r.dialogue,dead:r.player.dead,"
        "chat:r.chat.map(l=>l.text??l.message??'')};})()"
    )


def url_of(options: argparse.Namespace, account: str, character: str) -> str:
    return options.base_url.rstrip("/") + "/?" + urlencode(
        {
            "asset-base": options.asset_base.rstrip("/"),
            "account": account,
            "password": "dev",
            "char": character,
            "profession": "2",
            "ws-url": options.ws_url,
            "server-http-base": options.backend_url.rstrip("/"),
        }
    )


def accept_prologue(browser: GameBrowser) -> None:
    """故事老人 tells the prologue; every page is continued with the pointer."""
    storyteller = next(
        entity
        for entity in browser.ev(R)["entities"]
        if entity["kind"] == "npc" and entity["name"] == "故事老人"
    )
    browser.ev("window.xlqy_cmd(" + json.dumps("clickid " + storyteller["id"]) + ");true")
    browser.wait("!!" + R + ".dialogue")
    actions: list[dict] = []
    for _ in range(80):
        dialogue = browser.ev(R + ".dialogue")
        if dialogue is None:
            break
        if not dialogue["requires_response"] or dialogue.get("response_pending"):
            time.sleep(0.2)
        elif dialogue.get("options"):
            DAILY.click_dialogue(browser, "dialogue.choice.0", actions)
        else:
            DAILY.click_dialogue(browser, "dialogue.continue", actions)
    browser.wait(R + ".tasks.some(t=>t.title==='序言'&&t.status==='进行中')")
    assert actions, "nothing was clicked"


def open_quest(browser: GameBrowser, title: str) -> None:
    if not browser.ev(R + ".window.open.includes('Task')"):
        browser.ev("window.xlqy_cmd('window 任务');true")
        browser.wait(R + ".window.open.includes('Task')")
    for _ in range(12):
        row = next(
            (
                node["id"].removesuffix(".label")
                for node in nodes(browser, "tasks.row.")
                if node["id"].endswith(".label") and shown(node) == title
            ),
            None,
        )
        if row is not None:
            browser.click(row)
            browser.settle_paint()
            return
        browser.click("tasks.tree.scroll.down")
    raise AssertionError(f"{title} is not in the 任务 window")


def find_link(browser: GameBrowser, wanted: str) -> dict | None:
    """The first link of the text, or the one called `wanted`, else the line of
    the step's person. Scrolls the text down until it shows."""
    line = None
    before = None
    for _ in range(30):
        links = [node for prefix in LINKS for node in nodes(browser, prefix)]
        for node in links:
            in_text = node["id"].startswith(LINKS[0])
            if in_text and shown(node).startswith(wanted):
                return node
            if not in_text and line is None and shown(node).startswith(wanted):
                line = node
        lines = [shown(node) for node in nodes(browser, "tasks.detail.line.")]
        if lines == before or not nodes(browser, "tasks.detail.scroll.down"):
            break
        before = lines
        browser.click("tasks.detail.scroll.down")
    if line is not None and wanted == "":
        # Back to where the line was seen.
        for _ in range(30):
            if any(node["id"] == line["id"] for node in nodes(browser, LINKS[1])):
                break
            browser.click("tasks.detail.scroll.up")
    return line


def judge(link: str, end: dict, said: list[str], known: dict, maps: dict, meant: str) -> str:
    """Where the click brought the character: `reached`, `ferry`, `told` or
    why not."""
    name = link.split("[")[0].split("（")[0]
    if name in maps and name not in known:
        if end["map"] == maps[name]:
            return "reached"
    here = [place for place in known.get(name, []) if place[0] == end["map"]]
    if meant and end["map"] != meant:
        here = []
    for _, x, y in here:
        if x is None:
            return "reached"
        if ((x - end["at"][0]) ** 2 + (y - end["at"][1]) ** 2) ** 0.5 <= BESIDE:
            return "reached"
    if any("说话前往" in line for line in said):
        return "ferry"
    if any("没有步行的路" in line or "你已经在" in line or "四处走动" in line for line in said):
        return "told"
    return f"ended on {end['map']} at {[round(value) for value in end['at']]}, said {said}"


def follow(browser: GameBrowser, item: dict, known: dict, maps: dict) -> dict:
    result = {"quest": item["title"], "step": item["step"]}
    open_quest(browser, item["title"])
    link = find_link(browser, item.get("link", ""))
    if link is None:
        return {**result, "result": "no link"}
    start = state(browser)
    browser.click(link["id"])
    began = time.monotonic()
    still = 0
    travelled = 0.0
    last = start
    while time.monotonic() - began < WALK_SECONDS:
        time.sleep(0.5)
        now = state(browser)
        if now["map"] == last["map"]:
            travelled += sum((a - b) ** 2 for a, b in zip(now["at"], last["at"])) ** 0.5
        quiet = not now["moving"] and not now["resting"] and now["ready"] and now["map"] == last["map"]
        still = still + 1 if quiet and now["at"] == last["at"] else 0
        last = now
        if still >= 10:
            break
    said = [line for line in last["chat"] if line not in start["chat"]]
    text = shown(link)
    return {
        **result,
        "link": text,
        "kind": "text" if link["id"].startswith(LINKS[0]) else "line",
        "from": [start["map"], *map(round, start["at"])],
        "to": [last["map"], *map(round, last["at"])],
        "travelled": round(travelled),
        "seconds": round(time.monotonic() - began),
        "said": said[-3:],
        "result": judge(text, last, said, known, maps, item.get("map", "")),
    }


def play(options: argparse.Namespace, character: dict, known: dict, maps: dict) -> list[dict]:
    work = options.work_dir / character["account"]
    work.mkdir(parents=True)
    browser = GameBrowser(work)
    browser.pw("open", url_of(options, character["account"], character["name"]))
    try:
        browser.wait(
            "(()=>{const s=JSON.parse(window.xlqy_session_state());return s.screen==='Game'&&"
            + R + ".hud?.name===" + json.dumps(character["name"], ensure_ascii=False) + ";})()",
            90_000,
        )
        browser.activate()
        browser.ready()
        if character.get("accept_prologue"):
            accept_prologue(browser)
        results = []
        for item in character["quests"]:
            try:
                result = follow(browser, item, known, maps)
            except (RuntimeError, AssertionError) as error:
                result = {"quest": item["title"], "step": item["step"], "result": f"error: {error!r}"[:900]}
            if result["result"] != "reached":
                name = f"{item['title']}-{item['step']}.png"
                browser.pw("screenshot", "--filename", str(options.out / name))
            print(json.dumps(result, ensure_ascii=False), flush=True)
            results.append(result)
        browser.pw("screenshot", "--filename", str(options.out / f"{character['account']}.png"))
        return results
    finally:
        browser.pw("close")


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--base-url", required=True)
    parser.add_argument("--backend-url", required=True)
    parser.add_argument("--ws-url", required=True)
    parser.add_argument("--asset-base", required=True)
    parser.add_argument("--plan", type=Path, required=True)
    parser.add_argument("--work-dir", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    options = parser.parse_args()
    options.work_dir = options.work_dir.resolve()
    options.out = options.out.resolve()
    options.work_dir.mkdir(parents=True, exist_ok=True)
    options.out.mkdir(parents=True, exist_ok=True)
    plan = json.loads(options.plan.read_text(encoding="utf-8"))
    delay = os.environ.get("XLQY_QUEST_LINKS_DELAY_MS")
    if delay is not None:
        link = SlowLink(options.ws_url, int(delay) / 2000, options.out / "messages.log")
        options.ws_url = link.ws_url
    only = os.environ.get("XLQY_QUEST_LINKS_ACCOUNT")
    if only:
        plan["characters"] = [one for one in plan["characters"] if one["account"] == only]
    subprocess.run([E2E_CHROME, "start"], check=True, capture_output=True, text=True)
    known, maps = places(), map_names()
    results = [
        result for character in plan["characters"] for result in play(options, character, known, maps)
    ]
    counts: dict[str, int] = {}
    for result in results:
        kind = result["result"] if result["result"] in ("reached", "ferry", "told", "no link") else "lost"
        counts[kind] = counts.get(kind, 0) + 1
    report = {"counts": counts, "results": results}
    (options.out / "report.json").write_text(
        json.dumps(report, ensure_ascii=False, indent=1) + "\n", encoding="utf-8"
    )
    print("COUNTS " + json.dumps(counts), flush=True)
    wrong = [
        result
        for result, item in zip(
            results, (item for character in plan["characters"] for item in character["quests"])
        )
        if result["result"] not in item["expect"]
    ]
    assert not wrong, json.dumps(wrong, ensure_ascii=False, indent=1)


if __name__ == "__main__":
    main()
