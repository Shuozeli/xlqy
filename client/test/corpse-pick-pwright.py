"""Clicking anywhere on a drawn corpse picks it for 剥取; beside it is ground.

Source: KmObj::PtInObj (blade2 KmObj.cpp:395-439) hit-tests the current
frame's minimal box at `m_X - CenterX + OffsetX`, `m_Y - CenterY + OffsetY`.
A dead NPC shows the last 死亡 frame, which lies on the ground around (and
often below or beside) its feet: a bee falls out of the air, a hare lies
below its feet line. The old 40 x 80 box above the feet missed most of
those bodies, so players had to click above or beside the corpse.

For a hare, a bee, a poison bee and a killer bee this spawns one peelable
corpse 256 units away (`/debug/simulation/resources/showcase`), clicks
the top, bottom, left, right and centre of its drawn body (the visible box
of the original 死亡 frame, measured from the original art per direction)
and empty ground beside it. A corpse click walks to the corpse feet; a
ground click walks to the snapped ground cell. The bee is then peeled.
"""

from __future__ import annotations

import argparse
import json
import subprocess
from pathlib import Path
from urllib.parse import urlencode
from urllib.request import Request, urlopen

from gameplay_browser import GameBrowser, static_asset_base
from gameplay_browser.driver import E2E_CHROME  # noqa: E402

ACCOUNT = "showcase-warrior-male-acct"
PASSWORD = "resource-interruption-password"
CHARACTER = "资源武男"
MAP = "天乾"
R = "JSON.parse(window.xlqy_render())"
EXTRA_OFFSET = 192

# Visible box of the last 死亡 frame relative to the feet (source pixels,
# y down), per source direction: [left, top, right, bottom]. Measured from
# the original sheets' alpha (the 剥取 showcase order is data/gathering/
# peeling.json).
CORPSES = {
    0: (
        "野兔",
        [[-10, -5, 6, 16], [-17, -5, 11, 11], [-18, -5, 12, 8], [-8, -8, 13, 11],
         [-4, -8, 12, 11], [-9, -3, 20, 11], [-11, -2, 20, 11], [-11, -4, 10, 16]],
    ),
    4: (
        "蜜蜂",
        [[-27, -21, 27, 11], [-23, -21, 23, 10], [-26, -24, 27, 13], [-23, -23, 23, 11],
         [-29, -24, 25, 10], [-25, -23, 21, 10], [-29, -21, 24, 12], [-25, -21, 20, 9]],
    ),
    5: (
        "毒蜂",
        [[-32, -11, 33, 26], [-50, -15, 0, 22], [-60, -36, -9, 12], [-51, -55, 0, -4],
         [-33, -62, 32, -9], [0, -54, 51, -4], [9, -34, 60, 12], [1, -15, 52, 22]],
    ),
    7: (
        "杀人蜂",
        [[-36, -24, 50, 26], [-34, -26, 33, 30], [-29, -33, 28, 35], [-36, -31, 29, 26],
         [-45, -25, 47, 23], [-29, -27, 43, 20], [-25, -27, 25, 30], [-19, -21, 39, 29]],
    ),
}
PEELED = 4
INSET = 3
BESIDE = 16


def target_id(index: int) -> str:
    return f"entity/npc-spawn/debug-resource-showcase/peel/{index:03}"


def build_url(base_url: str, backend_url: str, ws_url: str) -> str:
    return base_url.rstrip("/") + "/?" + urlencode(
        {
            "asset-base": static_asset_base(backend_url),
            "account": ACCOUNT,
            "password": PASSWORD,
            "char": CHARACTER,
            "debug-simulation": "1",
            "ws-url": ws_url,
            "server-http-base": backend_url.rstrip("/"),
        }
    )


def request(url: str, method: str = "POST") -> int:
    # `host.docker.internal` is this machine's loopback, seen from the browser.
    url = url.replace("//host.docker.internal:", "//127.0.0.1:")
    with urlopen(Request(url, method=method), timeout=30) as response:
        response.read()
        return response.status


def settle(browser: GameBrowser) -> None:
    """Two painted frames; another suite's tab may have taken the foreground."""
    if not browser.settle_paint()["painted"]:
        browser.activate()


def clock_advance(browser: GameBrowser, backend_url: str, milliseconds: int) -> None:
    before = browser.ev(R + ".timeline.seconds")
    browser.ev("window.xlqy_time('advance',0);true")
    assert request(backend_url.rstrip("/") + f"/debug/simulation/advance/{milliseconds}") == 204
    browser.ev(f"window.xlqy_time('advance',{milliseconds});true")
    expected = before + milliseconds / 1000
    browser.wait(f"Math.abs({R}.timeline.seconds-{expected})<0.0005")
    settle(browser)


def canvas_point(browser: GameBrowser, logical_x: float, logical_y: float) -> tuple[int, int]:
    return tuple(
        browser.ev(
            "(()=>{const c=document.querySelector('#game').getBoundingClientRect(),"
            "s=Math.min(c.width/800,c.height/600);return ["
            f"Math.round(c.left+(c.width-800*s)/2+{logical_x}*s),"
            f"Math.round(c.top+(c.height-600*s)/2+{logical_y}*s)];}})()"
        )
    )


def corpse(browser: GameBrowser, index: int) -> dict:
    return browser.ev(
        "(()=>{const r="
        + R
        + ";const e=r.entities.find(e=>e.id==="
        + json.dumps(target_id(index))
        + ");return e?{name:e.name,x:e.world_x,y:e.world_y,screen_x:e.screen_x,"
        "screen_y:e.screen_y,direction:e.render_intent&&e.render_intent.direction,"
        "action:e.action,rendered_as:e.rendered_as,pick_frame:e.pick_frame}:null;})()"
    )


def snapshot(browser: GameBrowser, index: int) -> dict:
    return browser.ev(
        "(()=>{const r="
        + R
        + ";const e=r.entities.find(e=>e.id==="
        + json.dumps(target_id(index))
        + ");return {player:r.player,cast:r.cast_preparation,last_action:r.last_action,"
        "last_action_seq:r.last_action_seq,target:e?{x:e.world_x,y:e.world_y}:null};})()"
    )


def click(browser: GameBrowser, index: int, dx: float, dy: float) -> list[float] | None:
    # Re-read the corpse each time: the camera follows the hero.
    target = corpse(browser, index)
    logical = (400 + target["screen_x"] + dx, 300 + target["screen_y"] + dy)
    px, py = canvas_point(browser, *logical)
    before = json.dumps(browser.ev(R + ".player.last_navigation_request"))
    browser.pw("hover-at", str(px), str(py))
    settle(browser)
    browser.pw("click-at", str(px), str(py), "--button", "left")
    # Every click of the probe asks for another destination than the last one.
    browser.wait(
        f"JSON.stringify({R}.player.last_navigation_request)!==JSON.stringify({before})"
    )
    return browser.ev(R + ".player.last_navigation_request")


def finish_walk(browser: GameBrowser, backend_url: str) -> None:
    """Let the hero arrive, so the next corpse is again out of peel range."""
    for _ in range(60):
        if not browser.ev(f"(()=>{{const p={R}.player;return p.moving||p.run_active;}})()"):
            return
        clock_advance(browser, backend_url, 200)
    raise AssertionError("the hero never finished walking")


def spawn(browser: GameBrowser, backend_url: str, index: int, extra: int) -> dict:
    x, y = browser.ev(R + ".player.confirmed")
    assert request(
        backend_url.rstrip("/")
        + "/debug/simulation/resources/showcase?"
        + urlencode(
            {
                "map": MAP,
                "x": round(x) + extra,
                "y": round(y),
                "mode": "peel",
                "index": index,
                "direction": 6,
                "full": "false",
            }
        )
    ) == 204
    visible = (
        "(()=>{const e="
        + R
        + ".entities.find(e=>e.id==="
        + json.dumps(target_id(index))
        + ");return e&&e.screen_x>=150&&e.rendered_as==='sprite'&&e.action==='死亡'"
        "&&e.pick_frame;})()"
    )
    browser.wait(visible)
    # The clock is paused: play the 死亡 clip out to its held last frame.
    clock_advance(browser, backend_url, 3000)
    # `.../<direction>/<frame>/<width>/<height>/<frames>/<directions>.png`.
    # Until its atlas loads, the corpse is drawn (and picked) with an earlier
    # frame of the clip; `sprite_crop.rect` is the atlas cell.
    browser.wait(
        "(()=>{const e="
        + R
        + ".entities.find(e=>e.id==="
        + json.dumps(target_id(index))
        + "),u=e&&e.frame_url.split('/');"
        "return u&&+u.at(-5)===+u.at(-2)-1&&e.sprite_crop&&e.sprite_crop.rect"
        "&&e.sprite_crop.rect[0]===+u.at(-5)*+u.at(-4);})()"
    )
    settle(browser)
    return corpse(browser, index)


def on_ground_cell(x: float, y: float) -> bool:
    # Source GameMain.cpp:663-664 snaps a ground click to its cell centre.
    return x % 64 == 32 and y % 32 == 16


def probe(browser: GameBrowser, index: int, target: dict, box: list[int]) -> list[dict]:
    left, top, right, bottom = box
    middle_x, middle_y = (left + right) / 2, (top + bottom) / 2
    hits = {
        "centre": (middle_x, middle_y),
        "top": (middle_x, top + INSET),
        "bottom": (middle_x, bottom - INSET),
        "left": (left + INSET, middle_y),
        "right": (right - INSET, middle_y),
    }
    misses = {
        "beside-left": (left - BESIDE, middle_y),
        "beside-right": (right + BESIDE, middle_y),
    }
    feet = [target["x"], target["y"]]
    samples = []
    # Alternate hit and miss so every click changes the navigation target.
    order = [
        ("centre", True), ("beside-left", False), ("top", True), ("beside-right", False),
        ("bottom", True), ("beside-left", False), ("left", True), ("beside-right", False),
        ("right", True), ("beside-left", False),
    ]
    for name, hit in order:
        dx, dy = (hits if hit else misses)[name]
        navigation = click(browser, index, dx, dy)
        picked = navigation is not None and [round(v) for v in navigation] == feet
        samples.append({"point": name, "offset": [dx, dy], "navigation": navigation, "picked": picked})
        assert picked == hit, (target, name, navigation)
    return samples


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--base-url", required=True)
    parser.add_argument("--backend-url", required=True)
    parser.add_argument("--ws-url", required=True)
    parser.add_argument("--work-dir", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    options = parser.parse_args()
    options.work_dir = options.work_dir.resolve()
    options.out = options.out.resolve()
    assert not options.work_dir.exists(), "preserve prior Pwright state"
    assert not options.out.exists(), "preserve prior corpse-pick evidence"
    options.work_dir.mkdir(parents=True)
    options.out.mkdir(parents=True)

    subprocess.run([E2E_CHROME, "start"], check=True, capture_output=True, text=True)
    chrome = subprocess.run(
        [E2E_CHROME, "status"], check=True, capture_output=True, text=True
    ).stdout.strip()
    browser = GameBrowser(options.work_dir)
    evidence: dict[str, object] = {"status": "running", "chrome": chrome, "corpses": []}
    opened = False
    try:
        browser.pw("open", build_url(options.base_url, options.backend_url, options.ws_url))
        opened = True
        browser.wait("window.xlqy_ready===true&&document.visibilityState==='visible'")
        browser.wait(
            "(()=>{const s=JSON.parse(window.xlqy_session_state()),r="
            + R
            + ";return s.screen==='Game'&&r.map_name==="
            + json.dumps(MAP, ensure_ascii=False)
            + "&&r.player.sprite_drawn;})()"
        )
        browser.ready()
        assert request(options.backend_url.rstrip("/") + "/debug/simulation/pause") == 204
        browser.ev("window.xlqy_time('pause',0);true")
        browser.wait(R + ".timeline.paused===true")
        browser.activate()

        for index, (name, boxes) in CORPSES.items():
            # Arrange: one peelable corpse ~256 units right, off the cell grid.
            extra = EXTRA_OFFSET
            target = spawn(browser, options.backend_url, index, extra)
            if on_ground_cell(target["x"], target["y"]):
                extra += 1
                target = spawn(browser, options.backend_url, index, extra)
            assert target["name"] == name, target
            box = boxes[target["direction"] % 8]

            # Act / Assert: the drawn body is the corpse, beside it is ground.
            samples = probe(browser, index, target, box)
            # The recorded pick box is the drawn body, to the alpha map's 4 px.
            frame = target["pick_frame"]
            pick_box = [
                frame["min"][0] - target["x"], frame["min"][1] - target["y"],
                frame["max"][0] - target["x"], frame["max"][1] - target["y"],
            ]
            assert all(abs(a - b) <= 4.5 for a, b in zip(pick_box, box)), (pick_box, box)
            browser.pw("screenshot", "--filename", str(options.out / f"corpse-{index:03}.png"))
            finish_walk(browser, options.backend_url)
            evidence["corpses"].append(
                {"index": index, "target": target, "drawn_box": box, "pick_box": pick_box, "samples": samples}
            )

        # The bee is peeled: a click on its lower body walks there and peels.
        name, boxes = CORPSES[PEELED]
        target = spawn(browser, options.backend_url, PEELED, EXTRA_OFFSET)
        box = boxes[target["direction"] % 8]
        before = snapshot(browser, PEELED)
        click(browser, PEELED, (box[0] + box[2]) / 2, box[3] - INSET)
        preparing = None
        for _ in range(40):
            clock_advance(browser, options.backend_url, 200)
            sample = snapshot(browser, PEELED)
            reason = (sample["last_action"] or {}).get("reason")
            assert reason != "resource-too-far", sample
            if sample["last_action_seq"] > before["last_action_seq"] and reason == "preparing":
                preparing = sample
                break
        assert preparing is not None, "the hero never started peeling the bee"
        assert preparing["cast"]["skill_id"] == "生活/剥取", preparing
        evidence.update(status="passed", passed=True, peeled=preparing)
    except Exception as error:
        evidence.update(status="failed", passed=False, error=str(error))
        try:
            evidence["failure_render"] = browser.ev(R)
            browser.pw("screenshot", "--filename", str(options.out / "failure.png"))
        except Exception:  # noqa: BLE001, S110 - retain the primary failure
            pass
        raise
    finally:
        (options.out / "report.json").write_text(
            json.dumps(evidence, ensure_ascii=False, indent=2) + "\n"
        )
        if opened:
            try:
                browser.pw("close")
            except Exception:  # noqa: BLE001, S110
                pass
        print(json.dumps({"status": evidence["status"]}, ensure_ascii=False))


if __name__ == "__main__":
    main()
