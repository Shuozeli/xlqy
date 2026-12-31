"""Prove F2 selection plus a right click on a monster's upper body casts the
flying sword at the stable entity (`KmObj::PtInObj` frame box)."""

from __future__ import annotations

import argparse
import importlib.util
import json
import subprocess
import time
from pathlib import Path

from gameplay_browser import GameBrowser
from gameplay_browser.driver import E2E_CHROME  # noqa: E402

SKILL_ID = "道家/剑术/001"


def load_sibling():
    path = Path(__file__).with_name("right-click-skill-pwright.py")
    spec = importlib.util.spec_from_file_location("right_click_skill_support", path)
    assert spec is not None and spec.loader is not None
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


SUPPORT = load_sibling()


def snapshot(browser: GameBrowser) -> dict:
    return browser.ev(
        "(()=>{const r=JSON.parse(window.xlqy_render()),"
        "u=JSON.parse(window.xlqy_ui_state());return {"
        "session:JSON.parse(window.xlqy_session_state()),ui:u,map:r.map,player:r.player,"
        "actors:r.actor_sprites,entities:r.entities,last_action_seq:r.last_action_seq,"
        "last_action:r.last_action,presentations:r.skill_presentation_events,"
        "actions:JSON.parse(window.xlqy_action_history(0)),"
        "current_marker:r.ui_trace.nodes.find(n=>n.id==='hud.current-skill')||null};})()"
    )


def source_direction(dx: int, dy: int) -> int:
    if dx == 0:
        return 0 if dy >= 0 else 4
    if dy == 0:
        return 6 if dx >= 0 else 2
    tangent = abs((dy * 1000) / dx)
    if tangent >= 1207:
        return 0 if dy > 0 else 4
    if tangent >= 207:
        if dx > 0:
            return 7 if dy > 0 else 5
        return 1 if dy > 0 else 3
    return 6 if dx > 0 else 2


def isolated_enemy_point(browser: GameBrowser) -> dict:
    # Aim at the upper body: KmObj::PtInObj hit-tests the drawn frame's
    # visible box (`pick_frame`), so the flying sword must take a click on the
    # head, not only one near the feet. The point is a fifth of the way down
    # from the frame top, above the 40 x 80 no-frame box of a tall monster.
    return browser.ev(
        "(()=>{const r=JSON.parse(window.xlqy_render()),"
        "b=document.querySelector('#game').getBoundingClientRect(),"
        "s=Math.min(b.width/800,b.height/600),left=b.left+(b.width-800*s)/2,"
        "top=b.top+(b.height-600*s)/2,candidates=r.entities.filter(e=>"
        "e.kind==='enemy'&&e.state!==8&&e.rendered_as==='sprite'&&e.pick_frame"
        "&&Math.abs(e.screen_x)<=360&&Math.abs(e.screen_y)<=260"
        "&&r.entities.every(o=>o.id===e.id||Math.hypot(o.world_x-e.world_x,"
        "o.world_y-e.world_y)>40)).sort((a,b)=>(a.screen_x*a.screen_x+"
        "a.screen_y*a.screen_y)-(b.screen_x*b.screen_x+b.screen_y*b.screen_y));"
        "const aim=e=>{const f=e.pick_frame;return [(f.min[0]+f.max[0])/2,"
        "f.min[1]+(f.max[1]-f.min[1])/5];},inside=(o,p)=>o.pick_frame&&"
        "p[0]>o.pick_frame.min[0]&&p[0]<o.pick_frame.max[0]&&"
        "p[1]>o.pick_frame.min[1]&&p[1]<o.pick_frame.max[1],"
        "e=candidates.find(e=>r.entities.every(o=>o.id===e.id||!inside(o,aim(e))));"
        "if(!e)throw Error('missing isolated visible enemy');"
        "const f=e.pick_frame,cx=e.world_x-e.screen_x,cy=e.world_y-e.screen_y,"
        "ax=aim(e)[0],ay=f.min[1]+(f.max[1]-f.min[1])/5;"
        "return {id:e.id,name:e.name,hp:e.hp,world_x:e.world_x,world_y:e.world_y,"
        "pick_frame:f,aim_world_x:ax,aim_world_y:ay,"
        "x:Math.round(left+(400+ax-cx)*s),"
        "y:Math.round(top+(300+ay-cy)*s)};})()"
    )


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--url", required=True)
    parser.add_argument("--ws-url", required=True)
    parser.add_argument("--server-http-base", required=True)
    parser.add_argument(
        "--asset-base",
        default=None,
        help="static asset origin (XLQY_STATIC_ASSET_BASE); defaults to the server",
    )
    parser.add_argument("--account", required=True)
    parser.add_argument("--password", required=True)
    parser.add_argument("--character", required=True)
    parser.add_argument("--work-dir", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    options = parser.parse_args()

    # Arrange
    options.work_dir = options.work_dir.resolve()
    options.out = options.out.resolve()
    assert not options.out.exists(), "preserve prior entity right-click evidence"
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
        "scenario": "source-current-skill-entity-right-click",
        "skill_id": SKILL_ID,
    }
    try:
        browser.pw("open", url)
        browser.wait(
            "(()=>{const s=JSON.parse(window.xlqy_session_state()),"
            "r=JSON.parse(window.xlqy_render());return window.xlqy_ready===true"
            "&&s.screen==='Game'&&s.account==="
            + json.dumps(options.account)
            + "&&r.hud?.name==="
            + json.dumps(options.character)
            + "&&r.hud?.quick_skill_ids?.[1]==="
            + json.dumps(SKILL_ID)
            + "&&r.map?.ready===true&&r.map?.background?.ready===true"
            "&&r.player?.sprite_drawn===true&&r.actor_sprites?.failed===0"
            "&&r.actor_sprites?.loaded===r.actor_count;})()"
        )
        browser.ready()
        baseline = snapshot(browser)
        report["baseline"] = baseline
        start = baseline["player"]["confirmed"]

        # Select F2 exactly as the source client does. An ENTITY skill without a
        # target is refused before anything is sent: the current slot changes,
        # the chat says why, and the hero neither turns nor strikes a pose.
        browser.ev(
            "(()=>{window.poses=[];window.poseTimer=setInterval(()=>{"
            "const p=JSON.parse(window.xlqy_render()).player,"
            "s=p.action+'/'+p.direction;"
            "if(!window.poses.includes(s))window.poses.push(s);},10);return true;})()"
        )
        browser.pw("press", "F2")
        browser.wait(
            "JSON.parse(window.xlqy_ui_state()).current_quick_skill===1"
        )
        time.sleep(1)
        refused = browser.ev(
            "(()=>{clearInterval(window.poseTimer);"
            "const r=JSON.parse(window.xlqy_render());return {poses:window.poses,"
            "last_action_seq:r.last_action_seq,line:r.chat.at(-1)?.text};})()"
        )
        report["refused"] = refused
        assert refused["poses"] == [f"站立/{baseline['player']['direction']}"], refused
        assert refused["last_action_seq"] == 0, refused
        assert refused["line"] == "需要施法目标", refused

        # Right-clicking empty ground skips F2 and casts F1, which needs none.
        blank = SUPPORT.blank_world_point(browser)
        browser.pw("hover-at", str(blank["x"]), str(blank["y"]))
        browser.pw("click-at", str(blank["x"]), str(blank["y"]), "--button", "right")
        browser.wait(
            "(()=>{const r=JSON.parse(window.xlqy_render());"
            "return r.last_action?.skill_id==="
            + json.dumps(SUPPORT.SKILL_ID)
            + "&&r.last_action?.result==='accepted'&&r.player.action==='站立';})()"
        )
        selected = snapshot(browser)
        report["selected"] = selected
        assert selected["ui"]["current_quick_skill"] == 1, selected["ui"]
        assert selected["current_marker"]["rect"]["x"] == 23400, selected

        point = isolated_enemy_point(browser)
        report["pointer"] = point
        expected_direction = source_direction(
            point["world_x"] - start[0], point["world_y"] - start[1]
        )

        # Act: the selected F2 has its target now.
        browser.pw("hover-at", str(point["x"]), str(point["y"]))
        browser.pw(
            "click-at", str(point["x"]), str(point["y"]), "--button", "right"
        )
        browser.wait(
            "(()=>JSON.parse(window.xlqy_action_history("
            + str(selected["last_action_seq"])
            + ")).events.some(e=>e.kind==='skill'&&(e.skill_id==="
            + json.dumps(SKILL_ID)
            + "||e.skill_id==="
            + json.dumps(SKILL_ID)
            + ")&&e.target_id==="
            + json.dumps(point["id"])
            + "&&e.result==='accepted'))()"
        )
        browser.wait(
            "JSON.parse(window.xlqy_render()).skill_presentation_events.some(e=>"
            "e.skill_id===" + json.dumps(SKILL_ID) + ")"
        )

        # Assert
        after = snapshot(browser)
        accepted = next(
            event
            for event in after["actions"]["events"]
            if event["seq"] > selected["last_action_seq"]
            and event["kind"] == "skill"
            and event["skill_id"] == SKILL_ID
            and event["target_id"] == point["id"]
            and event["result"] == "accepted"
        )
        report["after"] = after
        report["accepted"] = accepted
        report["expected_direction"] = expected_direction
        assert after["player"]["confirmed"] == start, after
        assert after["ui"]["current_quick_skill"] == 1, after["ui"]
        assert accepted["target_id"] == point["id"], accepted
        assert accepted["direction"] == expected_direction, accepted
        assert after["last_action"]["target_id"] == point["id"], after["last_action"]
        assert after["last_action"]["result"] in {
            "accepted",
            "hit",
            "miss",
            "killed",
        }, after["last_action"]
        assert after["player"]["direction"] == expected_direction, after["player"]
        assert after["actors"]["failed"] == 0, after["actors"]
        screenshot = options.out / "right-click-entity-skill.png"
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
