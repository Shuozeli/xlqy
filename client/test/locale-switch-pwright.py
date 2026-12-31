"""In-game language switch, twice, with several windows open (Pwright/CDP).

User report 2026-11-19: after switching the language some text stayed in
the previous language, and 系统设置 and equipment attribute text never
showed English. This drives the real page: 人物属性, 任务 and 背包 are
opened from the HUD, the weapon hint is hovered, and 系统设置's
中文 / English buttons are clicked with real pointer events
(zh -> en -> zh -> en). After each switch the renderer UI trace of the
window set must be entirely in the new language:

- English: no CJK ideograph, except the 中文 button (each language is
  named in itself), the player-chosen character name and chat history;
- Chinese: no English word, except fixed source wording (NPC, PING, the
  English button, the HUD's ASCII labels);
- the two English renders and the two Chinese renders show the same text.
"""

from __future__ import annotations

import argparse
import json
import re
import subprocess
from pathlib import Path

from gameplay_browser import GameBrowser
from gameplay_browser.driver import E2E_CHROME  # noqa: E402

# 人物属性 (with 技能, on their common button) and 系统设置 are open when the language button is pressed; 系统设置
# holds the input, so it is closed with its own button before 任务 and 背包
# (with the weapon hint) are opened and read.
LEFT = ("hud.action.skill", "Character")
RIGHT = [("hud.action.task", "Task"), ("hud.action.inventory", "Inventory")]
WEAPON_SLOT = "inventory.equip.7"
# Node id prefixes of the checked window set (and the HUD around it).
SCOPE = ("window.System", "system.", "window.Character", "character.",
         "window.Task", "task", "window.Inventory", "inventory.", "hud.")
# Chat history keeps the language it was received in.
HISTORY = ("hud.chat", "hud.system-log", "hud.message")
# English words a Chinese session shows by design.
CHINESE_SESSION_WORDS = {"NPC", "PING", "English", "PK", "ESC", "ALT", "CTRL", "SHIFT", "TAB"}
CJK = re.compile("[㐀-鿿豈-﫿]")


def texts(view: dict) -> list[tuple[str, str]]:
    rows = []
    for node in (view.get("ui_trace") or {}).get("nodes") or []:
        identifier = node.get("id") or ""
        if not node.get("visible", True) or not identifier.startswith(SCOPE):
            continue
        if identifier.startswith(HISTORY):
            continue
        for paint in node.get("paint") or []:
            value = paint.get("value") if paint.get("kind") == "text" else None
            if value and value.strip():
                rows.append((identifier, value))
    return rows


def chinese_left(rows: list[tuple[str, str]], character: str) -> list[tuple[str, str]]:
    return [(i, v) for i, v in rows
            if CJK.search(v.replace(character, "").replace("中文", ""))]


def english_left(rows: list[tuple[str, str]]) -> list[tuple[str, str]]:
    found = []
    for identifier, value in rows:
        words = [w for w in re.findall(r"[A-Za-z]{3,}", value)
                 if w.upper() not in CHINESE_SESSION_WORDS and w not in CHINESE_SESSION_WORDS]
        if words:
            found.append((identifier, value))
    return found


def stable(render: dict) -> list[tuple[str, str]]:
    return [(i, v) for i, v in render["rows"] if not i.startswith("hud.")]


def frames(browser: GameBrowser) -> None:
    browser.ev("new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(()=>r(true))))")


def click(browser: GameBrowser, identifier: str, actions: list[str]) -> None:
    browser.activate()
    browser.click(identifier)
    frames(browser)
    actions.append(identifier)


def is_open(window: str) -> str:
    return f"JSON.parse(window.xlqy_ui_state()).open.includes({json.dumps(window)})"


def ensure_open(browser: GameBrowser, button: str, window: str, actions: list[str]) -> None:
    """A HUD button toggles its window: press it only when it is closed."""
    if not browser.ev(is_open(window)):
        click(browser, button, actions)
    browser.wait(is_open(window))


def switch(browser: GameBrowser, locale: str, actions: list[str]) -> dict:
    """Press the language button in 系统设置 with 人物属性 open, then read
    系统设置, 任务 and 背包 with the weapon hint in the new language."""
    ensure_open(browser, *LEFT, actions)
    ensure_open(browser, "hud.action.system", "System", actions)
    button = "system.locale.en" if locale == "en" else "system.locale.zh"
    # Since the 系统设置 redesign (17e09e137) the language buttons live on the
    # 语言 tab and 音乐开关 (option 4) on the 声音 tab.
    click(browser, "system.section.language", actions)
    browser.wait(f"JSON.parse(window.xlqy_render()).ui_trace.nodes.some(n=>n.id==={json.dumps(button)})")
    click(browser, button, actions)
    click(browser, "system.section.sound", actions)
    probe = "Music Toggle" if locale == "en" else "音乐开关"
    browser.wait("JSON.parse(window.xlqy_render()).ui_trace.nodes.some(n=>n.id==='system.option.4'"
                 f"&&JSON.stringify(n.paint).includes({json.dumps(probe)}))")
    rows = texts(browser.ev("JSON.parse(window.xlqy_render())"))
    opened = [browser.ev("JSON.parse(window.xlqy_ui_state()).open")]
    # 系统设置 holds the input while open: close it with its own button.
    click(browser, "window.System.close", actions)
    browser.wait("!" + is_open("System"))
    for button, window in RIGHT:
        ensure_open(browser, button, window, actions)
        frames(browser)
        rows += texts(browser.ev("JSON.parse(window.xlqy_render())"))
        opened.append(browser.ev("JSON.parse(window.xlqy_ui_state()).open"))
    # The weapon hint: a real pointer hover over the equipped weapon.
    browser.activate()
    x, y = browser.ev(
        "(()=>{let n=JSON.parse(window.xlqy_render()).ui_trace.nodes.find(n=>n.id==="
        + json.dumps(WEAPON_SLOT)
        + ");let r=n.rect,c=document.querySelector('#game').getBoundingClientRect(),"
        "s=Math.min(c.width/800,c.height/600);return [Math.round(c.left+(c.width-800*s)/2+"
        "(r.x+r.width/2)/100*s),Math.round(c.top+(c.height-600*s)/2+(r.y+r.height/2)/100*s)];})()")
    browser.pw("hover-at", str(x), str(y))
    browser.wait("JSON.parse(window.xlqy_render()).ui_trace.nodes.some(n=>n.id==='inventory.tooltip')")
    frames(browser)
    tooltip = [(i, v) for i, v in texts(browser.ev("JSON.parse(window.xlqy_render())"))
               if i.startswith("inventory.tooltip")]
    rows += tooltip
    return {"locale": locale, "rows": rows, "tooltip": [v for _, v in tooltip], "open": opened}


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--url", required=True)
    parser.add_argument("--character", required=True)
    parser.add_argument("--work-dir", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    options = parser.parse_args()
    options.work_dir = options.work_dir.resolve()
    options.out = options.out.resolve()
    assert not options.work_dir.exists(), "task-specific Pwright directory already exists"
    assert not options.out.exists(), "preserve prior locale-switch evidence"
    options.work_dir.mkdir(parents=True)
    options.out.mkdir(parents=True)
    subprocess.run([E2E_CHROME, "start"], check=True, capture_output=True, text=True)
    chrome = subprocess.run([E2E_CHROME, "status"], check=True,
                            capture_output=True, text=True).stdout.strip()
    browser = GameBrowser(options.work_dir)
    actions: list[str] = []
    renders: list[dict] = []
    report: dict[str, object] = {"status": "running", "scenario": "locale-switch-pwright",
                                 "chrome": chrome}
    try:
        browser.pw("open", options.url)  # pinned to locale=zh by GameBrowser
        browser.wait("(()=>{const s=JSON.parse(window.xlqy_session_state()),"
                     "r=JSON.parse(window.xlqy_render());return window.xlqy_ready===true&&"
                     "s.screen==='Game'&&r.player?.sprite_drawn===true&&r.map?.ready===true;})()")
        browser.ready()
        for index, locale in enumerate(["en", "zh", "en", "zh"]):
            render = switch(browser, locale, actions)
            shot = options.out / f"{index:02d}-{locale}.png"
            browser.pw("screenshot", "--filename", str(shot))
            render["screenshot"] = shot.name
            renders.append(render)
        english = [r for r in renders if r["locale"] == "en"]
        chinese = [r for r in renders if r["locale"] == "zh"]
        checks = {
            "real_pointer_only": all(not a.startswith("xlqy") for a in actions),
            # 人物属性 is open while the language changes (任务 / 背包 take
            # the docks afterwards).
            "character_open_during_switch": all(LEFT[1] in r["open"][0] for r in renders),
            "every_window_was_read": all(
                [w in o for w, o in zip(["System", "Task", "Inventory"], r["open"])] == [True] * 3
                for r in renders),
            "weapon_hint_shown": all(len(r["tooltip"]) >= 3 for r in renders),
            "english_has_no_chinese": all(not chinese_left(r["rows"], options.character) for r in english),
            "chinese_has_no_english": all(not english_left(r["rows"]) for r in chinese),
            # The HUD shows live values (life, position, clock); the windows
            # must show the same text after the round trip.
            "english_renders_match": stable(english[0]) == stable(english[1]),
            "chinese_renders_match": stable(chinese[0]) == stable(chinese[1]),
        }
        report.update(
            status="passed" if all(checks.values()) else "failed",
            passed=all(checks.values()), checks=checks, actions=actions,
            leftovers={
                "chinese_in_english": [chinese_left(r["rows"], options.character) for r in english],
                "english_in_chinese": [english_left(r["rows"]) for r in chinese],
            },
            renders=renders,
        )
        assert all(checks.values()), checks
    except Exception as error:
        report.update(status="failed", passed=False, error=repr(error), actions=actions,
                      renders=renders)
        try:
            report["failure_state"] = browser.ev(
                "(()=>{const r=JSON.parse(window.xlqy_render());return {ready:window.xlqy_ready,"
                "session:JSON.parse(window.xlqy_session_state()),player:r.player,map:r.map,"
                "actors:r.actor_sprites,open:JSON.parse(window.xlqy_ui_state()).open,"
                "ids:r.ui_trace.nodes.map(n=>n.id).filter(i=>/^(window\\.|inventory\\.equip|system\\.locale)/.test(i))};})()")
        except Exception as capture_error:  # noqa: BLE001
            report["failure_state_error"] = repr(capture_error)
        try:
            browser.pw("screenshot", "--filename", str(options.out / "failure.png"))
        except Exception as capture_error:  # noqa: BLE001
            report["failure_capture_error"] = repr(capture_error)
        raise
    finally:
        (options.out / "report.json").write_text(json.dumps(report, ensure_ascii=False, indent=2) + "\n")
        try:
            browser.activate()
            browser.pw("close")
        except Exception:  # noqa: BLE001, S110 - keep the primary result
            pass
        print(json.dumps({"status": report["status"]}, ensure_ascii=False))


if __name__ == "__main__":
    main()
