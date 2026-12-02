"""Prove one real monster kill levels the player and refills all HUD pools."""

from __future__ import annotations

import argparse
import json
import subprocess
from pathlib import Path
from urllib.parse import parse_qsl, urlencode, urlsplit, urlunsplit

from gameplay_browser import GameBrowser
from gameplay_browser.driver import E2E_CHROME  # noqa: E402

TARGET_ID = "entity/npc-spawn/debug-preview/actor"
TARGET_TEMPLATE = "npc-template/npc-list/山鸡"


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
        "(()=>{const r=JSON.parse(window.xlqy_render());"
        "const session=JSON.parse(window.xlqy_session_state());return {"
        "session,"
        "hud:r.hud,character_state:r.character_state,player:r.player,map:r.map,"
        "last_action_seq:r.last_action_seq,last_action:r.last_action,"
        "target:r.entities.find(e=>e.id===" + json.dumps(TARGET_ID) + ")||null,"
        "chat:r.chat};})()"
    )


def assert_refilled(state: dict) -> None:
    hud = state["hud"]
    assert hud["life"] == hud["life_max"] and hud["life"] > 1, hud
    assert hud["thew"] == hud["thew_max"] and hud["thew"] > 1, hud
    assert hud["mana"] == hud["mana_max"] and hud["mana"] > 1, hud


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
    parser.add_argument("--verify-only", action="store_true")
    options = parser.parse_args()

    # Arrange
    options.work_dir = options.work_dir.resolve()
    options.out = options.out.resolve()
    assert not options.out.exists(), "preserve prior level-up evidence"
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
        "scenario": "real-kill-level-up-refills-life-thew-mana",
        "target_template": TARGET_TEMPLATE,
    }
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
        browser.ev("window.xlqy_debug?.(true);true")
        baseline = snapshot(browser)
        report["baseline"] = baseline
        assert baseline["session"]["account"] == options.account, baseline["session"]
        if options.verify_only:
            assert baseline["hud"]["level"] == 11, baseline
            assert baseline["character_state"]["exp"] == 10022, baseline
            assert_refilled(baseline)
            screenshot = options.out / "level-up-refilled-after-restart.png"
            browser.pw("screenshot", "--filename", str(screenshot))
            report.update(
                status="passed",
                verification="restart-relogin",
                screenshot=str(screenshot),
            )
            return

        assert baseline["hud"]["level"] == 10, baseline
        assert baseline["character_state"]["exp"] == 9999, baseline
        assert baseline["hud"]["life"] == 1, baseline
        assert baseline["hud"]["thew"] == 1, baseline
        assert baseline["hud"]["mana"] == 1, baseline

        browser.ev("window.xlqy_cmd(" + json.dumps(f"previewreward {TARGET_TEMPLATE}") + ");true")
        browser.wait(
            "(()=>{const t=JSON.parse(window.xlqy_render()).entities.find(e=>e.id==="
            + json.dumps(TARGET_ID)
            + ");return t?.name==='山鸡'&&t.source_hp===1&&t.rendered_as==='sprite';})()"
        )
        arranged = snapshot(browser)
        report["arranged"] = arranged
        attack_start_seq = arranged["last_action_seq"]

        # Act
        browser.ev("window.xlqy_cmd(" + json.dumps(f"attacknow {TARGET_ID}") + ");true")
        browser.wait(
            "(()=>{const r=JSON.parse(window.xlqy_render());return r.last_action_seq>"
            + str(attack_start_seq)
            + "&&r.last_action?.kind==='basic_attack'"
            + "&&r.last_action?.target_id===" + json.dumps(TARGET_ID)
            + "&&r.last_action?.result==='killed'&&r.hud?.level===11;})()"
        )
        browser.wait(
            "(()=>{const h=JSON.parse(window.xlqy_render()).hud;return "
            "h.life===h.life_max&&h.thew===h.thew_max&&h.mana===h.mana_max;})()"
        )

        # Assert
        after = snapshot(browser)
        report["after"] = after
        assert after["character_state"]["exp"] == 10022, after
        assert after["hud"]["level"] == 11, after
        assert after["last_action"]["result"] == "killed", after
        assert_refilled(after)
        screenshot = options.out / "level-up-refilled.png"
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
