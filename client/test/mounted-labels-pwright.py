"""Real-key mount E2E: the name and 帮派 labels stay above a mounted rider.

Source `KmObj::DrawName` (blade2/src/KmObj.cpp:217-221) and
`KmMpc::DrawMenpai` (KmMpc.cpp:159) anchor both labels to `m_Image[0]`, the
rider's 衣服 frame, lifted by `m_Z = 60` while mounted. The regression put
them at the top of the composite mount canvas, above the 800x600 viewport.
"""

from __future__ import annotations

import argparse
import json
import subprocess
from pathlib import Path
from urllib.parse import urlencode

from gameplay_browser import GameBrowser
from gameplay_browser.driver import E2E_CHROME  # noqa: E402

ACCOUNT = "mount-labels-account"
PASSWORD = "dev"
CHARACTER = "坐骑名牌甲"
GUILD = "临安盟"
R = "JSON.parse(window.xlqy_render())"


def build_url(base_url: str, ws_url: str, backend_url: str, asset_base: str) -> str:
    return base_url.rstrip("/") + "/?" + urlencode(
        {
            # The production server serves no art; a verified serve-lib
            # origin provides assets/.
            "asset-base": asset_base.rstrip("/"),
            "account": ACCOUNT,
            "password": PASSWORD,
            "char": CHARACTER,
            "debug-simulation": "1",
            "ws-url": ws_url,
            "server-http-base": backend_url.rstrip("/"),
        }
    )


def labels(view: dict) -> dict:
    player = view["player"]
    effects = view["system_effects"]
    return {
        "action": player["action"],
        "mount_sprite_drawn": player["mount_sprite_drawn"],
        "frame_url": player["frame_url"],
        "name_y": player["overlay_name_logical_y"],
        "guild_y": player["overlay_guild_logical_y"],
        "name_visible": effects["local_name_visible"],
        "guild_visible": effects["local_guild_label_visible"],
        "guild_text": effects["local_guild_label_text"],
    }


def assert_on_screen(state: dict) -> None:
    assert state["name_visible"] and state["guild_visible"], state
    assert state["guild_text"] and state["guild_text"].startswith(GUILD + "["), state
    # Both rows are drawn inside the logical viewport, above the feet (y=300).
    assert 0 <= state["guild_y"] < state["name_y"] < 300, state


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--base-url", required=True)
    parser.add_argument("--backend-url", required=True)
    parser.add_argument("--ws-url", required=True)
    parser.add_argument("--asset-base", required=True)
    parser.add_argument("--work-dir", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    options = parser.parse_args()
    options.out.mkdir(parents=True, exist_ok=True)
    options.work_dir.mkdir(parents=True, exist_ok=True)
    subprocess.run([E2E_CHROME, "start"], check=True, capture_output=True, text=True)
    subprocess.run([E2E_CHROME, "status"], check=True, capture_output=True, text=True)
    url = build_url(options.base_url, options.ws_url, options.backend_url, options.asset_base)
    browser = GameBrowser(options.work_dir)
    report: dict[str, object] = {"status": "running", "scenario": "mounted-labels", "url": url}
    try:
        browser.pw("open", url)
        browser.wait(
            "(()=>{const s=JSON.parse(window.xlqy_session_state()),r=" + R
            + ";return s.screen==='Game'&&r.hud?.name==="
            + json.dumps(CHARACTER, ensure_ascii=False) + ";})()"
        )
        browser.activate()
        browser.ready()
        browser.wait(R + ".player.guild_name===" + json.dumps(GUILD, ensure_ascii=False))
        if browser.ev("JSON.parse(window.xlqy_ui_state()).mounted"):
            browser.pw("press", "Q")
            browser.wait("!JSON.parse(window.xlqy_ui_state()).mounted")
        browser.wait(R + ".player.action==='站立'")
        unmounted = labels(browser.ev(R))
        assert_on_screen(unmounted)
        report["unmounted"] = unmounted

        # Act: the source Q hotkey mounts the equipped 云晶雀.
        browser.ev("new Promise(r=>setTimeout(()=>r(true),1100))")
        browser.pw("press", "Q")
        browser.wait(
            "(()=>{const r=" + R + ";return r.character_state?.mounted===true"
            "&&r.player.mount_sprite_drawn===true&&r.player.action==='骑站';})()"
        )
        browser.settle_paint()
        mounted = labels(browser.ev(R))
        report["mounted"] = mounted
        browser.pw("screenshot", "--filename", str(options.out / "mounted-labels.png"))

        # Assert: still drawn, on screen, and lifted above the unmounted rows
        # by the rider's m_Z (the mounted rider sits higher than on foot).
        assert "/mount/" in mounted["frame_url"], mounted
        assert_on_screen(mounted)
        assert mounted["name_y"] < unmounted["name_y"], (unmounted, mounted)
        report.update(status="passed", passed=True)
    except Exception as error:
        report.update(status="failed", passed=False, error=repr(error))
        try:
            report["failure_player"] = browser.ev(R)["player"]
            browser.pw("screenshot", "--filename", str(options.out / "failure.png"))
        except RuntimeError as diagnostic_error:
            report["diagnostic_error"] = repr(diagnostic_error)
        raise
    finally:
        (options.out / "report.json").write_text(
            json.dumps(report, ensure_ascii=False, indent=2) + "\n", encoding="utf-8"
        )
        try:
            browser.pw("close")
        except RuntimeError:
            pass


if __name__ == "__main__":
    main()
