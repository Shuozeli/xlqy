"""Ctrl+left click on the ground forces a basic attack (WORLD-03).

Source GameClient GameMain.cpp:736-744: with Ctrl held and nothing under the
cursor, `m_Spc.DoCommand(NPC_ATTACK, X, Y, GmRandom(13, 14))` swings toward
the snapped cell, and the swing hits whatever stands in front of the hero.
This proves the real browser path: a 1-HP 山鸡 preview actor stands in melee
range, Ctrl is held down over CDP (a real keyDown, not a click modifier), and
a real left click lands on empty ground beyond the monster on the same line.
The server picks the monster as the forced swing's victim and kills it; the
hero never walks.
"""

from __future__ import annotations

import argparse
import importlib.util
import json
import math
import subprocess
from pathlib import Path

from gameplay_browser import GameBrowser
from gameplay_browser.driver import E2E_CHROME  # noqa: E402

TARGET_TEMPLATE = "npc-template/npc-list/山鸡"
TARGET_ID = "entity/npc-spawn/debug-preview/actor"
HOLD_MODIFIER = Path(__file__).with_name("cdp-hold-modifier.py")


def load_sibling():
    path = Path(__file__).with_name("level-up-refill-pwright.py")
    spec = importlib.util.spec_from_file_location("level_up_refill_support", path)
    assert spec is not None and spec.loader is not None
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


SUPPORT = load_sibling()


def snapshot(browser: GameBrowser) -> dict:
    return browser.ev(
        "(()=>{const r=JSON.parse(window.xlqy_render());return {"
        "player:r.player,map:r.map,last_action_seq:r.last_action_seq,"
        "last_action:r.last_action,entities:r.entities.map(e=>({id:e.id,kind:e.kind,"
        "world_x:e.world_x,world_y:e.world_y,state:e.state,source_hp:e.source_hp})),"
        "target:r.entities.find(e=>e.id===" + json.dumps(TARGET_ID) + ")||null};})()"
    )


def ground_point_beyond(browser: GameBrowser, start: list[float], target: dict) -> dict:
    """A clear ground point on the hero -> monster line, past the monster."""
    dx = target["world_x"] - start[0]
    dy = target["world_y"] - start[1]
    length = math.hypot(dx, dy)
    assert length > 0, target
    world_x = target["world_x"] + dx / length * 80
    world_y = target["world_y"] + dy / length * 80
    return browser.ev(
        "(()=>{const r=JSON.parse(window.xlqy_render()),p=r.player,"
        "c=document.querySelector('#game').getBoundingClientRect(),"
        "s=Math.min(c.width/800,c.height/600),left=c.left+(c.width-800*s)/2,"
        "top=c.top+(c.height-600*s)/2,wx=" + json.dumps(world_x) + ",wy=" + json.dumps(world_y)
        + ",lx=400+wx-p.confirmed[0],ly=300+wy-p.confirmed[1];"
        "if(!r.entities.every(e=>Math.hypot(e.world_x-wx,e.world_y-wy)>40))"
        "throw Error('ground point is not clear');"
        "return {x:Math.round(left+lx*s),y:Math.round(top+ly*s),logical_x:lx,"
        "logical_y:ly,world_x:wx,world_y:wy};})()"
    )


def hold_ctrl(work_dir: Path, action: str) -> None:
    subprocess.run(
        [
            "uv",
            "run",
            "-q",
            "--no-project",
            "--with",
            "websockets",
            "python",
            "-I",
            str(HOLD_MODIFIER),
            str(work_dir),
            action,
            "Control",
        ],
        check=True,
        capture_output=True,
        text=True,
    )


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--url", required=True)
    parser.add_argument("--ws-url", required=True)
    parser.add_argument("--server-http-base", required=True)
    parser.add_argument("--asset-base", default=None)
    parser.add_argument("--account", required=True)
    parser.add_argument("--password", required=True)
    parser.add_argument("--character", required=True)
    parser.add_argument("--work-dir", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    options = parser.parse_args()

    # Arrange
    options.work_dir = options.work_dir.resolve()
    options.out = options.out.resolve()
    assert not options.out.exists(), "preserve prior forced-attack evidence"
    options.work_dir.mkdir(parents=True, exist_ok=False)
    options.out.mkdir(parents=True, exist_ok=False)
    subprocess.run([E2E_CHROME, "start"], check=True, capture_output=True, text=True)
    subprocess.run([E2E_CHROME, "status"], check=True, capture_output=True, text=True)
    browser = GameBrowser(options.work_dir)
    url = SUPPORT.scenario_url(
        options.url,
        account=options.account,
        password=options.password,
        character=options.character,
        ws_url=options.ws_url,
        server_http_base=options.server_http_base,
        asset_base=options.asset_base,
    )
    report: dict[str, object] = {
        "status": "running",
        "scenario": "ctrl-left-click-forced-attack",
        "target_template": TARGET_TEMPLATE,
    }
    held = False
    try:
        browser.pw("open", url)
        browser.wait(
            "(()=>{const s=JSON.parse(window.xlqy_session_state()),"
            "r=JSON.parse(window.xlqy_render());return window.xlqy_ready===true"
            "&&s.screen==='Game'"
            "&&r.hud?.name===" + json.dumps(options.character)
            + "&&r.map?.ready===true&&r.player?.sprite_drawn===true;})()"
        )
        browser.ready()
        browser.ev("window.xlqy_cmd(" + json.dumps(f"previewreward {TARGET_TEMPLATE}") + ");true")
        browser.wait(
            "(()=>{const t=JSON.parse(window.xlqy_render()).entities.find(e=>e.id==="
            + json.dumps(TARGET_ID)
            + ");return t?.name==='山鸡'&&t.source_hp===1&&t.rendered_as==='sprite';})()"
        )
        arranged = snapshot(browser)
        report["arranged"] = arranged
        start = arranged["player"]["confirmed"]
        point = ground_point_beyond(browser, start, arranged["target"])
        report["pointer"] = point

        # Act: a real held Ctrl and a real left click on empty ground.
        browser.activate()
        browser.pw("hover-at", str(point["x"]), str(point["y"]))
        hold_ctrl(options.work_dir, "down")
        held = True
        browser.ev("new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(()=>r(true))))")
        browser.pw("click-at", str(point["x"]), str(point["y"]))
        browser.ev("new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(()=>r(true))))")
        hold_ctrl(options.work_dir, "up")
        held = False
        browser.wait(
            "(()=>{const r=JSON.parse(window.xlqy_render());return r.last_action_seq>"
            + str(arranged["last_action_seq"])
            + "&&r.last_action?.kind==='basic_attack'"
            + "&&r.last_action?.target_id===" + json.dumps(TARGET_ID)
            + "&&r.last_action?.result==='killed';})()"
        )

        # Assert
        after = snapshot(browser)
        report["after"] = after
        assert after["last_action"]["kind"] == "basic_attack", after["last_action"]
        assert after["last_action"]["target_id"] == TARGET_ID, after["last_action"]
        assert after["last_action"]["result"] == "killed", after["last_action"]
        assert after["player"]["confirmed"] == start, (start, after["player"])
        screenshot = options.out / "forced-attack.png"
        browser.pw("screenshot", "--filename", str(screenshot))
        report.update(status="passed", screenshot=str(screenshot))
    except Exception as error:
        report.update(status="failed", error=repr(error))
        try:
            report["failure"] = snapshot(browser)
            browser.pw("screenshot", "--filename", str(options.out / "failure.png"))
        except Exception as diagnostic_error:  # noqa: BLE001
            report["diagnostic_error"] = repr(diagnostic_error)
        raise
    finally:
        if held:
            try:
                hold_ctrl(options.work_dir, "up")
            except subprocess.CalledProcessError as release_error:
                report["release_error"] = repr(release_error)
        try:
            browser.pw("close")
        except RuntimeError as close_error:
            report["close_error"] = repr(close_error)
        (options.out / "report.json").write_text(
            json.dumps(report, ensure_ascii=False, indent=2) + "\n"
        )
        print(json.dumps({"status": report["status"]}, ensure_ascii=False))


if __name__ == "__main__":
    main()
