#!/usr/bin/env python3
"""Camera follow on a server-authored assistant route at 70% world zoom.

Driven by ``production_assistant_roam_follow_zoom_pwright_flatbuffers_e2e``
(``server/crates/server/tests/assistant_lifecycle_pwright_e2e.rs``) against the
assistant-roaming-city test world (seed 0, 城区漫游甲 in 杭州城):

1. 系统设置 -> 画面 70% with the real pointer;
2. a roam-only assistant run; with the controlled clock paused, the first
   source sample is rejected in the city and the second publishes a long
   south-bound ``motion_plan`` (``server_motion.source == 'assistant'``);
3. resume the clock and read ``xlqy_render()`` every animation frame while the
   hero walks that Plan: the hero must stay within MoveMap's dead zone of
   the view centre (design decision 39, faf2b9cb3) and the view never re-centres in a
   jump. Frames where the camera is clamped at a map edge are reported but
   not judged (the route stays well inside 杭州城).

The client-side unit proof is ``client/src/movement_sync/camera_follow_tests.rs``
(server Plan on foot 278 px -> 0 px at 70%); this is the browser counterpart.
"""

from __future__ import annotations

import argparse
import hashlib
import importlib.util
import json
import math
import subprocess
from pathlib import Path

from gameplay_browser import GameBrowser
from gameplay_browser.driver import E2E_CHROME  # noqa: E402


def sidecar(filename: str):
    path = Path(__file__).with_name(filename)
    spec = importlib.util.spec_from_file_location(filename.replace("-", "_"), path)
    assert spec is not None and spec.loader is not None
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


CITY = sidecar("assistant-roaming-city-pwright.py")
ZOOM = sidecar("world-zoom-pwright.py")
R = "JSON.parse(window.xlqy_render())"
S = R + ".assistant_status_ui"
PERCENT = 70
SAMPLE_MS = 8000
# MoveMap leaves the view alone inside its 10x5 px dead zone (camera.rs), so a
# hero that was once displaced can stay that far off the centre.
CENTRED_PX = math.hypot(10.0, 5.0)
JUMP_PX = 4.0
# Enough samples to judge even at a few frames per second on a busy machine.
MIN_FRAMES = 30
SAMPLE_JS = """(async()=>{const s=[];const end=performance.now()+%d;
await new Promise(done=>{const tick=t=>{const r=JSON.parse(window.xlqy_render()),c=r.camera,
m=r.player.server_motion;s.push([t,c.player_x,c.player_y,c.x,c.y,c.world_zoom,
r.player.moving?1:0,m&&m.source==='assistant'?1:0]);
if(t<end)requestAnimationFrame(tick);else done();};requestAnimationFrame(tick);});return s;})()"""


def sha256(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def assess(report: dict) -> dict[str, bool]:
    follow = report["follow"]
    checks = {
        "zoom_is_seventy_percent": abs(report["zoom"] - PERCENT / 100) < 1e-3,
        "assistant_plan_was_published": report["plan_source"] == "assistant",
        "hero_walked_the_assistant_plan": follow["assistant_moving_frames"] >= MIN_FRAMES,
        "hero_moved_in_world": follow["hero_world_travel_px"] > 200,
        "hero_stays_centred": follow["worst_offset_px"] <= CENTRED_PX,
        "view_never_jumps": follow["worst_frame_jump_px"] <= JUMP_PX,
    }
    if not all(checks.values()):
        raise AssertionError(checks)
    return checks


def follow(browser: GameBrowser) -> dict:
    browser.activate()
    samples = browser.ev(SAMPLE_JS % SAMPLE_MS)
    judged, clamped, offsets = [], 0, []
    for _, px, py, cx, cy, z, moving, assistant in samples:
        offset = math.hypot((px - cx) * z, (py - cy) * z)
        offsets.append(offset)
        if moving and assistant:
            judged.append(offset)
    jumps = [abs(b - a) for a, b in zip(offsets, offsets[1:])]
    moving_rows = [row for row in samples if row[6] and row[7]]
    travel = (math.hypot(moving_rows[-1][1] - moving_rows[0][1],
                         moving_rows[-1][2] - moving_rows[0][2])
              if len(moving_rows) > 1 else 0.0)
    clamped = sum(1 for o in offsets if o > CENTRED_PX)
    return {
        "frames": len(samples),
        "assistant_moving_frames": len(judged),
        "worst_offset_px": round(max(judged, default=0.0), 2),
        "worst_frame_jump_px": round(max(jumps, default=0.0), 2),
        "frames_off_centre": clamped,
        "hero_world_travel_px": round(travel, 1),
        "first_frames": [[round(v, 1) for v in row] for row in samples[:8]],
        "last_frames": [[round(v, 1) for v in row] for row in samples[-4:]],
    }


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--url", required=True)
    parser.add_argument("--backend-url", required=True)
    parser.add_argument("--work-dir", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    args = parser.parse_args()
    args.work_dir = args.work_dir.resolve()
    args.out = args.out.resolve()
    assert not args.work_dir.exists(), "preserve task-specific browser state"
    assert not args.out.exists(), "preserve prior browser evidence"
    args.work_dir.mkdir(parents=True)
    args.out.mkdir(parents=True)

    subprocess.run([E2E_CHROME, "start"], check=True, capture_output=True, text=True)
    browser = GameBrowser(args.work_dir)
    report: dict[str, object] = {"status": "running",
                                 "scope": "assistant-plan-camera-follow-at-70"}
    opened = paused = started = False
    try:
        browser.pw("open", args.url)
        opened = True
        browser.wait("window.xlqy_ready===true&&document.visibilityState==='visible'")
        browser.websocket_preflight()
        browser.wait(
            "(()=>{const s=JSON.parse(window.xlqy_session_state()),r=" + R
            + ";return s.screen==='Game'&&r.hud.name==='城区漫游甲'&&r.map.ready"
            "&&r.map.background.ready&&r.player.sprite_drawn;})()")
        browser.ready()
        report["stored_options"] = ZOOM.choose_zoom(browser, PERCENT)
        report["zoom"] = browser.ev(R + ".camera.world_zoom")
        CITY.clock(browser, args.backend_url, "pause")
        paused = True
        report["initial"] = CITY.observe(browser)
        report["config"] = CITY.configure_roam_only(browser)
        CITY.window(browser)
        browser.click("assistant.start")
        started = True
        CITY.window(browser, False)
        # Seed 0: the first sample is a city point (rejected), the second
        # publishes the long south-bound Plan.
        CITY.clock(browser, args.backend_url, "advance", 1_000)
        CITY.clock(browser, args.backend_url, "advance", 1_000)
        browser.wait(R + ".player.server_motion?.source==='assistant'")
        report["plan_source"] = browser.ev(R + ".player.server_motion.source")
        CITY.clock(browser, args.backend_url, "resume")
        paused = False
        report["follow"] = follow(browser)
        browser.pw("screenshot", "--filename", str(args.out / "follow-70.png"))
        report["after"] = CITY.observe(browser)
        report["checks"] = assess(report)
        report.update(status="passed", passed=True)
    except Exception as error:
        report.update(status="failed", passed=False, error=repr(error))
        try:
            report["failure"] = CITY.observe(browser)
            browser.pw("screenshot", "--filename", str(args.out / "failure.png"))
        except Exception as diagnostic_error:  # noqa: BLE001
            report["diagnostic_error"] = repr(diagnostic_error)
        raise
    finally:
        try:
            if started and opened and browser.ev(S + ".running"):
                CITY.window(browser)
                browser.click("assistant.stop")
                browser.wait("!" + S + ".running")
        except Exception as cleanup_error:  # noqa: BLE001
            report.update(status="failed", passed=False, cleanup_error=repr(cleanup_error))
        if paused:
            try:
                CITY.clock(browser, args.backend_url, "resume")
            except Exception as resume_error:  # noqa: BLE001
                report.update(status="failed", passed=False, resume_error=repr(resume_error))
        path = args.out / "report.json"
        path.write_text(json.dumps(report, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
        if opened:
            try:
                browser.pw("close")
            except subprocess.CalledProcessError:
                pass
        print(json.dumps({"status": report["status"], "sha256": sha256(path)}))


if __name__ == "__main__":
    main()
