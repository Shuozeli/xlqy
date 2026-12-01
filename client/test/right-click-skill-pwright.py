"""Prove a blank-world right click casts the source current quick skill."""

from __future__ import annotations

import argparse
import json
import subprocess
from pathlib import Path
from urllib.parse import parse_qsl, urlencode, urlsplit, urlunsplit

from gameplay_browser import GameBrowser
from gameplay_browser.driver import E2E_CHROME  # noqa: E402

SKILL_ID = "道家/剑术/003"


def scenario_url(
    base: str,
    *,
    account: str,
    password: str,
    character: str,
    ws_url: str,
    server_http_base: str,
    asset_base: str | None = None,
) -> str:
    """The production server serves no static art; `asset_base` names the
    static origin (serving assets/ at /assets). Without one the game server
    origin is used, as before."""
    parts = urlsplit(base)
    query = dict(parse_qsl(parts.query, keep_blank_values=True))
    query.update(
        {
            "asset-base": (asset_base or server_http_base).rstrip("/"),
            "account": account,
            "password": password,
            "char": character,
            "debug-simulation": "1",
            "ws-url": ws_url,
            "server-http-base": server_http_base,
        }
    )
    return urlunsplit((parts.scheme, parts.netloc, parts.path, urlencode(query), parts.fragment))


def snapshot(browser: GameBrowser) -> dict:
    return browser.ev(
        "(()=>{const r=JSON.parse(window.xlqy_render()),"
        "u=JSON.parse(window.xlqy_ui_state());return {"
        "session:JSON.parse(window.xlqy_session_state()),ui:u,map:r.map,player:r.player,"
        "actors:r.actor_sprites,entities:r.entities,last_action_seq:r.last_action_seq,"
        "last_action:r.last_action,cast_preparation:r.cast_preparation,"
        "presentations:r.skill_presentation_events,current_marker:"
        "r.ui_trace.nodes.find(n=>n.id==='hud.current-skill')||null};})()"
    )


def blank_world_point(browser: GameBrowser) -> dict:
    return browser.ev(
        "(()=>{const r=JSON.parse(window.xlqy_render()),p=r.player,"
        "c=document.querySelector('#game').getBoundingClientRect(),"
        "s=Math.min(c.width/800,c.height/600),left=c.left+(c.width-800*s)/2,"
        "top=c.top+(c.height-600*s)/2,candidates=[[650,300],[150,300],[400,140],"
        "[650,160],[150,160]];for(const [lx,ly] of candidates){"
        "const wx=p.confirmed[0]+lx-400,wy=p.confirmed[1]+ly-300;"
        "if(r.entities.every(e=>Math.hypot(e.world_x-wx,e.world_y-wy)>40))"
        "return {x:Math.round(left+lx*s),y:Math.round(top+ly*s),logical_x:lx,"
        "logical_y:ly,world_x:wx,world_y:wy};}throw Error('no blank world point');})()"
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
    assert not options.out.exists(), "preserve prior right-click evidence"
    options.work_dir.mkdir(parents=True, exist_ok=False)
    options.out.mkdir(parents=True, exist_ok=False)
    subprocess.run([E2E_CHROME, "start"], check=True, capture_output=True, text=True)
    subprocess.run([E2E_CHROME, "status"], check=True, capture_output=True, text=True)
    browser = GameBrowser(options.work_dir)
    url = scenario_url(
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
        "scenario": "source-current-skill-blank-world-right-click",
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
            + "&&r.map?.ready===true&&r.map?.background?.ready===true"
            "&&r.player?.sprite_drawn===true&&r.actor_sprites?.failed===0"
            "&&r.actor_sprites?.loaded===r.actor_count;})()"
        )
        browser.ready()
        baseline = snapshot(browser)
        report["baseline"] = baseline
        assert baseline["ui"]["current_quick_skill"] == 0, baseline["ui"]
        assert baseline["current_marker"]["rect"]["x"] == 19700, baseline["current_marker"]
        assert baseline["last_action_seq"] == 0, baseline
        start = baseline["player"]["confirmed"]
        point = blank_world_point(browser)
        report["pointer"] = point

        # Act: source mbRight outside every HUD/window and without an entity target.
        browser.pw("hover-at", str(point["x"]), str(point["y"]))
        browser.pw(
            "click-at",
            str(point["x"]),
            str(point["y"]),
            "--button",
            "right",
        )
        browser.wait(
            "(()=>{const r=JSON.parse(window.xlqy_render());return r.last_action_seq>0"
            "&&r.last_action?.kind==='skill'&&r.last_action?.skill_id==="
            + json.dumps(SKILL_ID)
            + "&&r.last_action?.result==='accepted';})()"
        )
        browser.wait(
            "JSON.parse(window.xlqy_render()).skill_presentation_events.length>0"
        )

        # Assert
        after = snapshot(browser)
        report["after"] = after
        report["accepted"] = after["last_action"]
        assert after["player"]["confirmed"] == start, after
        assert after["ui"]["current_quick_skill"] == 0, after["ui"]
        assert after["last_action"]["skill_id"] == SKILL_ID, after["last_action"]
        assert after["last_action"]["result"] == "accepted", after["last_action"]
        assert after["actors"]["failed"] == 0, after["actors"]
        screenshot = options.out / "right-click-targetless-skill.png"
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
