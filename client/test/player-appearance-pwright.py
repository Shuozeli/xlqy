"""Verify all source ActionMenu expressions locally and across real Chrome peers."""

from __future__ import annotations

import os
import argparse
import hashlib
import json
import subprocess
import time
from pathlib import Path
from urllib.parse import urlencode

from gameplay_browser import GameBrowser
from gameplay_browser.driver import E2E_CHROME  # noqa: E402

ACTIONS = ["抱拳", "跪拜", "睡觉", "吹笛子", "吹萧", "弹琴", "坐椅子", "打伞", "提灯笼"]
R = "JSON.parse(window.xlqy_render())"



def action_segment(action: str) -> str:
    """The action path segment of a generated player frame URL.

    Since b76947121 the client draws locally generated frames,
    `xlqy://generated/player/<variant>/<action>/<dir>/<frame>/<cloth>/<weapon>.png`,
    whose action segment is `1` plus the action's UTF-8 hex (`0` = 站立,
    PlayerFrameKey::uri); the former `?a=<action>` query no longer exists.
    """
    return "1" + action.encode("utf-8").hex()


def frame_shows(frame_url: str | None, action: str) -> bool:
    return f"/{action_segment(action)}/" in (frame_url or "")


def static_asset_base(backend_url: str) -> str:
    """Static origin of assets/ (XLQY_STATIC_ASSET_BASE, set by the Rust
    harness); the game server serves no art since db643371b."""
    return os.environ.get("XLQY_STATIC_ASSET_BASE", backend_url).rstrip("/")

def build_url(
    base_url: str,
    backend_url: str,
    ws_url: str,
    account: str,
    character: str,
    password: str = "dev",
) -> str:
    return (
        base_url.rstrip("/")
        + "/?"
        + urlencode(
            {
                "asset-base": static_asset_base(backend_url),
                "account": account,
                "password": password,
                "char": character,
                "profession": "2",
                "debug-simulation": "1",
                "ws-url": ws_url,
                "server-http-base": backend_url.rstrip("/"),
            }
        )
    )


def sha256(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def open_player(browser: GameBrowser, url: str, character: str) -> dict:
    browser.pw("open", url)
    browser.wait("window.xlqy_ready===true&&document.visibilityState==='visible'")
    browser.wait(
        "(()=>{const s=JSON.parse(window.xlqy_session_state()),r="
        + R
        + ";return s.screen==='Game'&&r.player.name==="
        + json.dumps(character)
        + ";})()"
    )
    browser.ready()
    return sprite_gate(browser)


def sprite_gate(browser: GameBrowser) -> dict:
    gate = browser.ev(
        "(()=>{const r="
        + R
        + ";return {player_sprite_drawn:r.player.sprite_drawn,map_ready:r.map.ready,"
        "map_failed:r.map.textures.failed,actors:r.actor_sprites,unavailable:"
        "r.entities.filter(e=>!e.has_sprite||e.rendered_as!=='sprite')"
        ".map(e=>({id:e.id,name:e.name,frame_url:e.frame_url}))};})()"
    )
    assert gate["player_sprite_drawn"] is True, gate
    assert gate["map_ready"] is True and gate["map_failed"] == 0, gate
    assert gate["actors"]["failed"] == 0 and not gate["unavailable"], gate
    return gate


def screenshot(browser: GameBrowser, path: Path) -> dict:
    browser.activate()
    browser.pw("screenshot", "--filename", str(path))
    return {"file": path.name, "sha256": sha256(path)}


def wait_for_local_action(browser: GameBrowser, action: str) -> dict:
    browser.activate()
    browser.wait(
        "(()=>{const r="
        + R
        + ";return r.player.action==="
        + json.dumps(action, ensure_ascii=False)
        + "&&r.player.sprite_drawn===true&&r.player.frame_url?.includes("
        + json.dumps(f"/{action_segment(action)}/")
        + ")"
        + "&&r.last_action?.ability==="
        + json.dumps(action, ensure_ascii=False)
        + "&&r.last_action?.result==='accepted';})()"
    )
    return browser.ev(
        "(()=>{const r="
        + R
        + ";return {action:r.player.action,frame:r.player.action_frame,"
        "frame_url:r.player.frame_url,sprite_drawn:r.player.sprite_drawn,"
        "last_action:r.last_action};})()"
    )


def wait_for_remote_action(browser: GameBrowser, character: str, action: str) -> dict:
    action_id = ACTIONS.index(action) + 20
    browser.wait(
        "(()=>JSON.parse(window.xlqy_transport_history(0)).events.some(e=>"
        "e.event==='pose'&&e.id==="
        + json.dumps(f"entity/player/{character}")
        + "&&e.appearance_action==="
        + str(action_id)
        + "))()"
    )
    browser.activate()
    expression = (
        "(()=>{const e="
        + R
        + ".entities.find(e=>e.name==="
        + json.dumps(character)
        + ");return e?.action==="
        + json.dumps(action, ensure_ascii=False)
        + "&&e.has_sprite===true&&e.rendered_as==='sprite'&&e.frame_url?.includes("
        + json.dumps(f"/{action_segment(action)}/")
        + ");})()"
    )
    browser.pw("wait-until", expression, "--timeout", "5000")
    return browser.ev(
        "(()=>{const e="
        + R
        + ".entities.find(e=>e.name==="
        + json.dumps(character)
        + ");return {name:e.name,action:e.action,"
        "appearance_action:e.appearance_action,frame:e.action_frame,"
        "frame_url:e.frame_url,has_sprite:e.has_sprite,rendered_as:e.rendered_as};})()"
    )


def click_control(browser: GameBrowser, identifier: str) -> None:
    x, y = browser.ev(
        "(()=>{const n="
        + R
        + ".ui_trace.nodes.find(n=>n.id==="
        + json.dumps(identifier)
        + ");if(!n?.rect)throw Error('missing control');"
        "const c=document.querySelector('#game').getBoundingClientRect(),"
        "s=Math.min(c.width/800,c.height/600);return ["
        "Math.round(c.left+(c.width-800*s)/2+(n.rect.x+n.rect.width/2)/100*s),"
        "Math.round(c.top+(c.height-600*s)/2+(n.rect.y+n.rect.height/2)/100*s)];})()"
    )
    browser.pw("hover-at", str(x), str(y))
    time.sleep(0.05)
    browser.pw("click-at", str(x), str(y), "--button", "left")


def choose_action(browser: GameBrowser, index: int) -> None:
    click_control(browser, "hud.action.action")
    browser.wait(
        "(()=>"
        + R
        + ".semantic_ids.filter(id=>/^hud\\.action-menu\\.row\\.\\d+$/.test(id)).length===10)()"
    )
    click_control(browser, f"hud.action-menu.row.{index}")


def cancel_action(browser: GameBrowser, index: int) -> None:
    # ActionMenu.cpp applies a one-second guard before CancelCont. Repeating a
    # source action after that interval cancels the held expression.
    time.sleep(1.1)
    choose_action(browser, index)
    browser.wait(R + ".player.action==='站立'")
    time.sleep(1.1)


def assess(evidence: dict) -> dict[str, bool]:
    actions = evidence["actions"]
    checks = {
        "all_source_actions_exercised": [row["name"] for row in actions] == ACTIONS,
        "all_local_actions_rendered": all(
            row["local"]["action"] == row["name"]
            and row["local"]["sprite_drawn"] is True
            and frame_shows(row["local"]["frame_url"], row["name"])
            for row in actions
        ),
        "all_peer_actions_rendered": all(
            row["peer"]["action"] == row["name"]
            and row["peer"]["appearance_action"] == index + 20
            and row["peer"]["has_sprite"] is True
            and row["peer"]["rendered_as"] == "sprite"
            and frame_shows(row["peer"]["frame_url"], row["name"])
            for index, row in enumerate(actions)
        ),
        "persistent_pose_reaches_late_joiner": (
            evidence["late_join"]["action"] == evidence["late_join_action"]
            and evidence["late_join"]["appearance_action"]
            == ACTIONS.index(evidence["late_join_action"]) + 20
            and evidence["late_join"]["has_sprite"] is True
            and evidence["late_join"]["rendered_as"] == "sprite"
        ),
        "render_gates_healthy": all(
            gate["player_sprite_drawn"]
            and gate["map_ready"]
            and gate["map_failed"] == 0
            and gate["actors"]["failed"] == 0
            and not gate["unavailable"]
            for gate in evidence["sprite_gates"]
        ),
        "screenshots_are_distinct": len(
            {shot["sha256"] for shot in evidence["screenshots"]}
        )
        == len(evidence["screenshots"]),
    }
    if not all(checks.values()):
        raise AssertionError(checks)
    return checks


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--base-url", required=True)
    parser.add_argument("--backend-url", required=True)
    parser.add_argument("--ws-url", required=True)
    parser.add_argument("--work-dir", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--password", default="dev")
    parser.add_argument("--actor-account")
    parser.add_argument("--actor-character")
    parser.add_argument("--peer-account")
    parser.add_argument("--peer-character")
    parser.add_argument("--late-account")
    parser.add_argument("--late-character")
    options = parser.parse_args()
    options.work_dir = options.work_dir.resolve()
    options.out = options.out.resolve()
    assert not options.work_dir.exists() and not options.out.exists()
    options.work_dir.mkdir(parents=True)
    options.out.mkdir(parents=True)

    subprocess.run([E2E_CHROME, "start"], check=True, capture_output=True, text=True)
    chrome = subprocess.run(
        [E2E_CHROME, "status"], check=True, capture_output=True, text=True
    ).stdout.strip()
    declared = [
        (options.actor_account, options.actor_character),
        (options.peer_account, options.peer_character),
        (options.late_account, options.late_character),
    ]
    provided = [value for identity in declared for value in identity if value is not None]
    if provided and len(provided) != 6:
        parser.error("all three account/character pairs must be declared together")
    if provided:
        identities = [(account, character) for account, character in declared]
    else:
        suffix = str(time.time_ns())[-6:]
        identities = [
            (f"expr-a-{suffix}", f"exprA{suffix}"),
            (f"expr-b-{suffix}", f"exprB{suffix}"),
            (f"expr-c-{suffix}", f"exprC{suffix}"),
        ]
    browsers = [
        GameBrowser(options.work_dir / role) for role in ("actor", "peer", "late")
    ]
    for role in ("actor", "peer", "late"):
        (options.work_dir / role).mkdir()
    urls = [
        build_url(
            options.base_url,
            options.backend_url,
            options.ws_url,
            account,
            character,
            options.password,
        )
        for account, character in identities
    ]
    evidence: dict[str, object] = {
        "schema_version": 1,
        "suite": "world/player-appearance-source-parity",
        "status": "running",
        "chrome": chrome,
        "urls": urls,
        "characters": [character for _, character in identities],
        "sprite_gates": [],
        "actions": [],
        "screenshots": [],
    }
    opened: list[GameBrowser] = []
    try:
        opened.append(browsers[0])
        evidence["sprite_gates"].append(
            open_player(browsers[0], urls[0], identities[0][1])
        )
        opened.append(browsers[1])
        evidence["sprite_gates"].append(
            open_player(browsers[1], urls[1], identities[1][1])
        )

        for index, action in enumerate(ACTIONS):
            choose_action(browsers[0], index)
            local = wait_for_local_action(browsers[0], action)
            row = {"index": index, "name": action, "local": local}
            evidence["actions"].append(row)
            peer = wait_for_remote_action(browsers[1], identities[0][1], action)
            row["peer"] = peer
            shot = screenshot(browsers[0], options.out / f"{index + 1:02}-{action}.png")
            evidence["screenshots"].append(shot)
            if index == 4:
                evidence["late_join_action"] = action
                opened.append(browsers[2])
                evidence["sprite_gates"].append(
                    open_player(browsers[2], urls[2], identities[2][1])
                )
                evidence["late_join"] = wait_for_remote_action(
                    browsers[2], identities[0][1], action
                )
            cancel_action(browsers[0], index)

        evidence["checks"] = assess(evidence)
        evidence["status"] = "passed"
        (options.out / "report.json").write_text(
            json.dumps(evidence, ensure_ascii=False, indent=2) + "\n"
        )
    except Exception as error:
        evidence["status"] = "failed"
        evidence["error"] = f"{type(error).__name__}: {error}"
        evidence["failure_diagnostics"] = []
        for browser in opened:
            try:
                evidence["failure_diagnostics"].append(
                    browser.ev(
                        "(()=>{const r="
                        + R
                        + ";return {player:r.player,last_action:r.last_action,"
                        "transport:JSON.parse(window.xlqy_transport_history(0)),"
                        "players:r.entities.filter(e=>e.kind==='player').map(e=>"
                        "({id:e.id,name:e.name,action:e.action,"
                        "appearance_action:e.appearance_action,state:e.state,"
                        "frame_url:e.frame_url,has_sprite:e.has_sprite,"
                        "rendered_as:e.rendered_as}))};})()"
                    )
                )
            except (
                subprocess.CalledProcessError,
                json.JSONDecodeError,
            ) as diagnostic_error:
                evidence["failure_diagnostics"].append(
                    {"error": f"{type(diagnostic_error).__name__}: {diagnostic_error}"}
                )
        (options.out / "report.json").write_text(
            json.dumps(evidence, ensure_ascii=False, indent=2) + "\n"
        )
        raise
    finally:
        for browser in reversed(opened):
            try:
                browser.pw("close")
            except subprocess.CalledProcessError:
                pass


if __name__ == "__main__":
    main()
