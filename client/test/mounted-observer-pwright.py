"""Two-client real-key E2E: an observer sees a nearby rider mount and dismount.

Source `KmGame::RecvSpcChange` (GameClient GameMain.cpp, NM_SPC_CHANGE) sets a
nearby Mpc's `m_Mount`, then `UpdateEquip` + `DoStand`, so a watching player
sees the rider switch to the mount composite live, with the name and
帮派[称号] rows anchored to the rider's 衣服 frame (KmObj::DrawName,
KmMpc::DrawMenpai). The regression kept the walking paper doll for any
incremental NpcView; only full snapshots carried the mounted composite.
"""

from __future__ import annotations

import argparse
import json
import subprocess
from pathlib import Path
from urllib.parse import urlencode

from gameplay_browser import GameBrowser
from gameplay_browser.driver import E2E_CHROME  # noqa: E402

PASSWORD = "dev"
WATCHER = ("mount-observer-watcher", "观骑者甲")
RIDER = ("mount-observer-rider", "骑乘者乙")
RIDER_ID = "entity/player/" + RIDER[1]
GUILD = "临安盟"
R = "JSON.parse(window.xlqy_render())"


def build_url(options: argparse.Namespace, account: str, character: str) -> str:
    return options.base_url.rstrip("/") + "/?" + urlencode(
        {
            # The production server serves no art; a verified serve-lib
            # origin provides assets/.
            "asset-base": options.asset_base.rstrip("/"),
            "account": account,
            "password": PASSWORD,
            "char": character,
            "debug-simulation": "1",
            "ws-url": options.ws_url,
            "server-http-base": options.backend_url.rstrip("/"),
        }
    )


def enter(browser: GameBrowser, url: str, character: str) -> None:
    browser.pw("open", url)
    browser.wait(
        "(()=>{const s=JSON.parse(window.xlqy_session_state()),r=" + R
        + ";return s.screen==='Game'&&r.hud?.name==="
        + json.dumps(character, ensure_ascii=False) + ";})()"
    )
    browser.activate()
    browser.ready()


def rider_js(condition: str) -> str:
    return (
        "(()=>{const r=" + R + ";const e=r.entities.find(e=>e.id==="
        + json.dumps(RIDER_ID, ensure_ascii=False) + ");return !!e&&(" + condition + ");})()"
    )


def observed_rider(browser: GameBrowser) -> dict:
    view = browser.ev(R)
    rider = next(row for row in view["entities"] if row["id"] == RIDER_ID)
    keys = set(view["world_visual_keys"])
    return {
        "declared_frame_base": rider["declared_frame_base"],
        "frame_url": rider["frame_url"],
        "rendered_as": rider["rendered_as"],
        "action": rider["action"],
        "state": rider["state"],
        "name_y": rider["overlay_name_logical_y"],
        "guild_y": rider["overlay_guild_logical_y"],
        "name_drawn": f"actor.{RIDER_ID}.name" in keys,
        "guild_drawn": f"actor.{RIDER_ID}.guild" in keys,
    }


def assert_labels_on_screen(state: dict) -> None:
    assert state["name_drawn"] and state["guild_drawn"], state
    # Both rows inside the logical 800x600 viewport, above the rider's feet.
    assert 0 <= state["guild_y"] < state["name_y"] < 300, state


def toggle_mount(rider: GameBrowser, mounted: bool) -> None:
    rider.activate()
    # The server rejects toggles less than one second apart (上下坐骑过于频繁).
    rider.ev("new Promise(r=>setTimeout(()=>r(true),1100))")
    rider.pw("press", "Q")
    rider.wait(
        "JSON.parse(window.xlqy_ui_state()).mounted===" + str(mounted).lower()
    )


def run(watcher: GameBrowser, rider: GameBrowser, options: argparse.Namespace,
        report: dict) -> None:
    enter(watcher, build_url(options, *WATCHER), WATCHER[1])
    report["watcher_opened"] = True
    enter(rider, build_url(options, *RIDER), RIDER[1])
    report["rider_opened"] = True
    if rider.ev("JSON.parse(window.xlqy_ui_state()).mounted"):
        toggle_mount(rider, False)

    # Arrange: the watcher already sees the rider on foot (walking paper doll).
    watcher.activate()
    watcher.wait(rider_js(
        "e.rendered_as==='sprite'&&e.declared_frame_base?.startsWith('player/')"
        "&&e.overlay_guild_logical_y!=null"
    ))
    watcher.settle_paint()
    walking = observed_rider(watcher)
    assert_labels_on_screen(walking)
    report["walking"] = walking

    # Act: the rider mounts with the source Q hotkey while being watched.
    toggle_mount(rider, True)
    watcher.activate()
    watcher.wait(rider_js(
        "e.declared_frame_base?.startsWith('mount/')&&e.action==='骑站'"
        "&&e.rendered_as==='sprite'&&(e.frame_url||'').includes('/mount/')"
    ))
    watcher.settle_paint()
    mounted = observed_rider(watcher)
    report["mounted"] = mounted
    watcher.pw("screenshot", "--filename", str(options.out / "observer-mounted.png"))

    # Assert: composite drawn; labels on screen and lifted by the rider's m_Z.
    assert "/mount/" in mounted["frame_url"], mounted
    assert_labels_on_screen(mounted)
    assert mounted["name_y"] < walking["name_y"], (walking, mounted)

    # Act: the rider dismounts; the watcher switches back to the paper doll.
    toggle_mount(rider, False)
    watcher.activate()
    watcher.wait(rider_js(
        "e.declared_frame_base?.startsWith('player/')&&e.action!=='骑站'"
        "&&e.rendered_as==='sprite'&&!(e.frame_url||'').includes('/mount/')"
    ))
    watcher.settle_paint()
    dismounted = observed_rider(watcher)
    report["dismounted"] = dismounted
    watcher.pw("screenshot", "--filename", str(options.out / "observer-dismounted.png"))
    assert_labels_on_screen(dismounted)
    assert abs(dismounted["name_y"] - walking["name_y"]) < 1, (walking, dismounted)


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--base-url", required=True)
    parser.add_argument("--backend-url", required=True)
    parser.add_argument("--ws-url", required=True)
    parser.add_argument("--asset-base", required=True)
    parser.add_argument("--work-dir", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    options = parser.parse_args()
    # Pwright runs in each role's work dir; screenshots need absolute paths.
    options.out = options.out.resolve()
    options.out.mkdir(parents=True, exist_ok=True)
    watcher = GameBrowser(options.work_dir / "watcher")
    rider = GameBrowser(options.work_dir / "rider")
    for browser in (watcher, rider):
        Path(browser.work_dir).mkdir(parents=True, exist_ok=True)
    subprocess.run([E2E_CHROME, "start"], check=True, capture_output=True, text=True)
    subprocess.run([E2E_CHROME, "status"], check=True, capture_output=True, text=True)
    report: dict[str, object] = {"status": "running", "scenario": "mounted-observer"}
    try:
        run(watcher, rider, options, report)
        report.update(status="passed", passed=True)
    except Exception as error:
        report.update(status="failed", passed=False, error=repr(error))
        for role, browser in (("watcher", watcher), ("rider", rider)):
            if report.get(f"{role}_opened"):
                try:
                    browser.activate()
                    view = browser.ev(R)
                    report[f"{role}_failure_entities"] = view["entities"]
                    browser.pw("screenshot", "--filename",
                               str(options.out / f"{role}-failure.png"))
                except RuntimeError as diagnostic_error:
                    report[f"{role}_diagnostic_error"] = repr(diagnostic_error)
        raise
    finally:
        (options.out / "report.json").write_text(
            json.dumps(report, ensure_ascii=False, indent=2) + "\n", encoding="utf-8"
        )
        for role, browser in (("rider", rider), ("watcher", watcher)):
            if report.get(f"{role}_opened"):
                try:
                    browser.pw("close")
                except RuntimeError:
                    pass


if __name__ == "__main__":
    main()
