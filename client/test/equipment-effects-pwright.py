"""Real-Chrome check of the source equipment effects across two players.

神兵者 wears 宝 clothes (aura 002) and a 神 weapon; 旁观者 wears a 仙 weapon.
Each browser must draw the other player's effects (NM_MAP_MPC carries the
classes to every observer), and a crop of 旁观者 in 神兵者's view must match a
fresh composite of the ORIGINAL .Img frames (clothes, weapon, then the 武器特效
glow, blade2 KmObj.cpp:118-140) decoded with the engine alpha rule.

    uv run --no-project --with numpy --with pillow python equipment-effects-pwright.py \\
        --base-url <web build> --backend-url <server http> --ws-url <ws> \\
        --work-dir <new dir> --out <new dir> --source ~/projects/xlqy/仙侣奇缘2
"""

from __future__ import annotations

import argparse
import hashlib
import json
import os
import subprocess
import sys
import time
from pathlib import Path
from urllib.parse import urlencode

import numpy as np
from PIL import Image

from gameplay_browser import GameBrowser

REPO = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(REPO / "tools"))
from original_art import OPAQUE_FROM, Img, Resolver  # noqa: E402
from gameplay_browser.driver import E2E_CHROME  # noqa: E402

R = "JSON.parse(window.xlqy_render())"
DIVINE = ("effects-divine-account", "神兵者")
OBSERVER = ("effects-observer-account", "旁观者")
CLASS_NAMES = {1: "法", 2: "宝", 3: "仙", 4: "神"}


def build_url(options, account: str, character: str) -> str:
    asset_base = os.environ.get("XLQY_ASSET_BASE", os.environ.get("XLQY_STATIC_ASSET_BASE", options.backend_url)).rstrip("/")
    return (
        options.base_url.rstrip("/")
        + "/?"
        + urlencode(
            {
                "asset-base": asset_base,
                "account": account,
                "password": options.password,
                "char": character,
                "debug-simulation": "1",
                "ws-url": options.ws_url,
                "server-http-base": options.backend_url.rstrip("/"),
            }
        )
    )


def open_player(browser: GameBrowser, url: str, character: str) -> None:
    browser.pw("open", url)
    browser.wait("window.xlqy_ready===true&&document.visibilityState==='visible'")
    browser.wait(
        "(()=>{const s=JSON.parse(window.xlqy_session_state()),r="
        + R
        + ";return s.screen==='Game'&&r.player.name==="
        + json.dumps(character)
        + "&&r.map.ready===true&&r.player.sprite_drawn===true;})()"
    )
    browser.ready()


def remote_state(browser: GameBrowser, character: str) -> dict:
    return browser.ev(
        "(()=>{const r="
        + R
        + ",e=r.entities.find(e=>e.name==="
        + json.dumps(character)
        + ");if(!e)return null;return {id:e.id,frame_url:e.frame_url,"
        "rendered_as:e.rendered_as,action:e.action,screen_x:e.screen_x,screen_y:e.screen_y,"
        "life_y:e.overlay_life_logical_y,aura:(r.world_visual_keys||[]).includes("
        "'actor.'+e.id+'.cloth_effect')};})()"
    )


def wait_for_remote(browser: GameBrowser, character: str, weapon_class: int, aura: bool) -> dict:
    browser.activate()
    browser.pw(
        "wait-until",
        "(()=>{const r="
        + R
        + ",e=r.entities.find(e=>e.name==="
        + json.dumps(character)
        + ");return e?.rendered_as==='sprite'&&(e.frame_url||'').endsWith('/"
        + str(weapon_class)
        + ".png')&&(r.world_visual_keys||[]).includes('actor.'+e.id+'.cloth_effect')==="
        + json.dumps(aura)
        + ";})()",
        "--timeout",
        "15000",
    )
    return remote_state(browser, character)


def local_state(browser: GameBrowser) -> dict:
    return browser.ev(
        "(()=>{const r="
        + R
        + ";return {frame_url:r.player.frame_url,action:r.player.action,"
        "aura:(r.world_visual_keys||[]).includes('actor.player.local.cloth_effect')};})()"
    )


def frame_identity(frame_url: str) -> dict:
    """xlqy://generated/player/<variant>/<action>/<dir>/<frame>/<cloth>/<weapon>[/<class>].png"""
    parts = frame_url.split("/generated/player/", 1)[1].removesuffix(".png").split("/")
    variant, action, direction, frame, cloth, weapon, *rest = parts
    return dict(variant=variant, action=action, direction=int(direction), frame=int(frame),
                cloth=int(cloth), weapon=int(weapon), weapon_class=int(rest[0]) if rest else 0)


def ini(raw: bytes) -> dict[str, dict[str, str]]:
    sections: dict[str, dict[str, str]] = {}
    current = None
    for line in raw.decode("utf-8").replace("\r\n", "\n").split("\n"):
        line = line.strip()
        if line.startswith("[") and line.endswith("]"):
            current = sections.setdefault(line[1:-1], {})
        elif current is not None and "=" in line:
            key, value = line.split("=", 1)
            current[key.strip()] = value.strip()
    return sections


def resolve(resolver: Resolver, virtual: str) -> bytes:
    body, origin = resolver.resolve(virtual.replace("\\", "/"))
    if body is None:
        raise ValueError(f"{virtual}: {origin}")
    return body


def original_composite(resolver: Resolver, identity: dict, with_glow: bool) -> tuple[np.ndarray, np.ndarray]:
    """(RGBA composite, glow-on-top mask) of one stand frame from the original archives."""
    profession, sex = {"warrior-male": ("武士", "男")}[identity["variant"]]
    assert identity["action"] == "0", "the remote observer must be standing"
    index = identity["direction"] * 10 + identity["frame"]
    clothes_txt = ini(resolve(resolver, f"/char/主角/衣服/{profession}/{sex}/{identity['cloth']:03}.txt"))
    weapon_txt = ini(resolve(resolver, f"/char/主角/武器/{profession}/{sex}/{identity['weapon']:03}.txt"))
    layers = {
        "0": Img(resolve(resolver, clothes_txt["衣服"]["站立"])),
        "1": Img(resolve(resolver, weapon_txt["武器"]["站立"])),
    }
    glow = Img(resolve(resolver, f"/hero/特效/武器/{profession}/{CLASS_NAMES[identity['weapon_class']]}/{sex}/站立.img"))
    order = ini(resolve(resolver, f"/char/主角/动作/{profession}/{sex}/站立.act"))[str(identity["direction"])][str(identity["frame"])]
    canvas = np.zeros((240, 320, 4), np.float64)
    glow_top = np.zeros((240, 320), bool)

    def over(image: Img) -> np.ndarray:
        frame = image.decode_frame(index).astype(np.float64)
        alpha = frame[..., 3:4] / 255.0
        canvas[..., :3] = frame[..., :3] * alpha + canvas[..., :3] * (1 - alpha)
        canvas[..., 3:4] = alpha * 255 + canvas[..., 3:4] * (1 - alpha)
        return frame[..., 3] >= OPAQUE_FROM

    for digit in order:
        covered = over(layers[digit])
        glow_top &= ~covered
        if digit == "1" and with_glow:
            glow_top |= over(glow)
    return canvas.round().astype(np.uint8), glow_top


MARGIN = 24
LAST_GEOMETRY: dict = {}


def logical_crop(browser: GameBrowser, shot: Path, left: float, top: float, width: int, height: int) -> np.ndarray:
    """The width x height logical rectangle at (left, top) sampled from the screenshot."""
    geometry = browser.ev(
        "(()=>{const c=document.querySelector('#game').getBoundingClientRect();"
        "return {left:c.left,top:c.top,width:c.width,height:c.height,"
        "inner:window.innerWidth};})()"
    )
    image = np.asarray(Image.open(shot).convert("RGBA"))
    dpr = image.shape[1] / geometry["inner"]
    geometry["device_pixels_per_logical"] = round(min(geometry["width"] / 800, geometry["height"] / 600) * dpr, 4)
    LAST_GEOMETRY.clear()
    LAST_GEOMETRY.update(geometry)
    scale = min(geometry["width"] / 800, geometry["height"] / 600)
    origin_x = geometry["left"] + (geometry["width"] - 800 * scale) / 2
    origin_y = geometry["top"] + (geometry["height"] - 600 * scale) / 2
    xs = ((origin_x + (left + np.arange(width) + 0.5) * scale) * dpr).astype(int)
    ys = ((origin_y + (top + np.arange(height) + 0.5) * scale) * dpr).astype(int)
    return image[ys.clip(0, image.shape[0] - 1)][:, xs.clip(0, image.shape[1] - 1)]


def best_alignment(screen: np.ndarray, expected: np.ndarray, mask: np.ndarray) -> tuple[int, int, float]:
    """Slide the 320x240 canvas inside the margin: the descriptor centre need
    not equal the source canvas centre (first-frame offsets)."""
    best = (0, 0, float("inf"))
    for dy in range(2 * MARGIN + 1):
        for dx in range(2 * MARGIN + 1):
            window = screen[dy : dy + 240, dx : dx + 320]
            delta = np.abs(window[..., :3].astype(int) - expected[..., :3].astype(int)).max(axis=2)
            score = float(delta[mask].mean())
            if score < best[2]:
                best = (dx, dy, score)
    return best


def pixel_compare(resolver: Resolver, browser: GameBrowser, observed: dict, shot: Path, out: Path) -> dict:
    identity = frame_identity(observed["frame_url"])
    expected, glow_top = original_composite(resolver, identity, with_glow=True)
    plain, _ = original_composite(resolver, identity, with_glow=False)
    left = 400 + observed["screen_x"] - 159 - MARGIN
    top = 300 + observed["screen_y"] - 160 - MARGIN
    screen = logical_crop(browser, shot, left, top, 320 + 2 * MARGIN, 240 + 2 * MARGIN)
    opaque = expected[..., 3] == 255
    dx, dy, score = best_alignment(screen, expected, opaque)
    # Name and life bar overlays sit above the canvas row of the life bar.
    overlay_rows = int(max(0, observed["life_y"] + 6 - (top + dy)))
    opaque[:overlay_rows] = False
    aligned = screen[dy : dy + 240, dx : dx + 320]
    delta = np.abs(aligned[..., :3].astype(int) - expected[..., :3].astype(int)).max(axis=2)
    plain_delta = np.abs(aligned[..., :3].astype(int) - plain[..., :3].astype(int)).max(axis=2)
    glow = glow_top & opaque
    Image.fromarray(np.ascontiguousarray(aligned)).save(out / "observer-crop.png")
    Image.fromarray(expected).save(out / "observer-expected-original.png")
    return {
        "frame": identity,
        "alignment": [dx - MARGIN, dy - MARGIN],
        "alignment_score": round(score, 3),
        "opaque_pixels": int(opaque.sum()),
        "mean_delta": round(float(delta[opaque].mean()), 3),
        "p999_delta": int(np.percentile(delta[opaque], 99.9)),
        "glow_pixels": int(glow.sum()),
        "glow_mean_delta": round(float(delta[glow].mean()), 3) if glow.any() else None,
        "glow_mean_delta_without_effect": round(float(plain_delta[glow].mean()), 3) if glow.any() else None,
        "canvas_geometry": dict(LAST_GEOMETRY),
    }


def stable_shot(browser: GameBrowser, character: str, path: Path) -> dict:
    """Pause the client render clock (docs/debug-simulation-clock.md) so the
    remote stand frame and the aura loop hold still for the screenshot."""
    browser.activate()
    browser.ev("window.xlqy_time('pause',0);true")
    try:
        for _ in range(20):
            time.sleep(0.3)
            before = remote_state(browser, character)
            browser.pw("screenshot", "--filename", str(path))
            if remote_state(browser, character) == before:
                return before
        raise AssertionError("remote stand frame never held still for a screenshot")
    finally:
        browser.ev("window.xlqy_time('resume',0);true")


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    for name in ("--base-url", "--backend-url", "--ws-url"):
        parser.add_argument(name, required=True)
    parser.add_argument("--work-dir", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--password", default="dev")
    parser.add_argument("--source", type=Path, default=Path.home() / "projects/xlqy/仙侣奇缘2")
    options = parser.parse_args()
    options.work_dir, options.out = options.work_dir.resolve(), options.out.resolve()
    assert not options.work_dir.exists() and not options.out.exists(), "preserve previous evidence"
    options.out.mkdir(parents=True)
    subprocess.run([E2E_CHROME, "start"], check=True, capture_output=True, text=True)
    chrome = subprocess.run([E2E_CHROME, "status"], check=True, capture_output=True, text=True).stdout.strip()
    resolver = Resolver(options.source, only={"char", "char2", "hero3", "hero4", "hero5", "hero6",
                                              "face2", "item2", "item3", "talk2", "item4", "map1", "2012"})
    browsers = {}
    for role in ("observer", "divine"):
        (options.work_dir / role).mkdir(parents=True)
        browsers[role] = GameBrowser(options.work_dir / role)
    report: dict = {"status": "running", "chrome": chrome}
    try:
        open_player(browsers["observer"], build_url(options, *OBSERVER), OBSERVER[1])
        open_player(browsers["divine"], build_url(options, *DIVINE), DIVINE[1])

        # Act / Assert: each player draws the other's source effects.
        report["observer_sees_divine"] = wait_for_remote(browsers["observer"], DIVINE[1], 4, True)
        report["divine_sees_observer"] = wait_for_remote(browsers["divine"], OBSERVER[1], 3, False)
        report["divine_local"] = local_state(browsers["divine"])
        shot = options.out / "observer-view-of-divine.png"
        report["observer_view_state"] = stable_shot(browsers["observer"], DIVINE[1], shot)
        report["screenshots"] = [shot.name]
        shot = options.out / "divine-view-of-observer.png"
        observed = stable_shot(browsers["divine"], OBSERVER[1], shot)
        report["screenshots"].append(shot.name)
        report["pixel_compare"] = pixel_compare(resolver, browsers["divine"], observed, shot, options.out)

        compare = report["pixel_compare"]
        report["checks"] = {
            "divine_glow_and_aura_reach_observer": report["observer_sees_divine"]["aura"] is True,
            "observer_glow_reaches_divine_without_aura": report["divine_sees_observer"]["aura"] is False,
            "local_divine_draws_own_effects": report["divine_local"]["aura"] is True
            and report["divine_local"]["frame_url"].endswith("/4.png"),
            "crop_matches_original_composite": compare["mean_delta"] <= 20 and compare["glow_pixels"] > 0,
            # The canvas is resampled to the window (device_pixels_per_logical),
            # so isolated glow texels blend with their translucent halo; the
            # glow must still explain the pixels far better than its absence.
            "glow_pixels_match_original_glow": compare["glow_mean_delta"] is not None
            and compare["glow_mean_delta"] <= 0.25 * compare["glow_mean_delta_without_effect"],
        }
        report["status"] = "passed" if all(report["checks"].values()) else "failed"
    except Exception as error:
        report["status"] = "failed"
        report["error"] = f"{type(error).__name__}: {error}"
        raise
    finally:
        for name in report.get("screenshots", []):
            path = options.out / name
            report.setdefault("sha256", {})[name] = hashlib.sha256(path.read_bytes()).hexdigest()
        (options.out / "report.json").write_text(json.dumps(report, ensure_ascii=False, indent=2) + "\n")
        for browser in browsers.values():
            try:
                browser.pw("close")
            except subprocess.CalledProcessError:
                pass
    if report["status"] != "passed":
        raise SystemExit(json.dumps(report["checks"], ensure_ascii=False))


if __name__ == "__main__":
    main()
