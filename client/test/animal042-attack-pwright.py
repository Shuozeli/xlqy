"""Focused real-Chrome gate for the source-backed Animal042 attack atlas."""

from __future__ import annotations

import argparse
import importlib.util
import json
import math
import subprocess
from pathlib import Path
from urllib.parse import parse_qs, urlsplit
from urllib.request import urlopen

from gameplay_browser import GameBrowser
from gameplay_browser.driver import DEFAULT_CDP_ENDPOINT, E2E_CHROME

ATLAS_RELATIVE = "enemies/sheets/39b95bf524ce33c81ca9.png"
ATLAS_SHA256 = "c02da3e270f4eabbb99a3f64600529ae3c2371336b16e828a36bf032b390850f"
SOURCE_IMAGE = "\\Npc\\动物\\042攻击.Img"
SOURCE_IMAGE_SHA256 = "b6b1a71e5f740b5c07c26c1659e229cd556f87d6dcef3e93415e815e088fa3d2"
SOURCE_MANIFEST = Path(__file__).resolve().parents[2] / "assets/enemies/manifest.json"
SOURCE_CHR_CONSUMERS = (
    "/char/任务/虾将.chr",
    "/char/地图/华东/太湖湖底/龙虾.chr",
    "/Char/地图/华中/洞庭湖底/龙虾妖.chr",
)
CANONICAL_CHR = SOURCE_CHR_CONSUMERS[-1]
CANONICAL_NAME = "龙虾妖"
CANONICAL_TEMPLATE = "npc-template/npc-list/龙虾妖"
VIEWPORT_WIDTH = 800
VIEWPORT_HEIGHT = 600
FRAME_WIDTH = 320
FRAME_HEIGHT = 240
FRAME_CENTER_X = 157
FRAME_CENTER_Y = 155
MIN_VISIBLE_FRAME_FRACTION = 0.5


def load_selection_module():
    path = Path(__file__).with_name("asset-selection-pwright.py")
    spec = importlib.util.spec_from_file_location("asset_selection_pwright", path)
    if spec is None or spec.loader is None:
        raise RuntimeError(f"cannot load {path}")
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def assert_source_manifest(manifest: dict) -> None:
    for chr_path in SOURCE_CHR_CONSUMERS:
        action = manifest["visuals"][chr_path]["actions"]["攻击"]
        for key, expected in (
            ("sheet", "/static/" + ATLAS_RELATIVE),
            ("image_ref", SOURCE_IMAGE),
            ("image_digest", SOURCE_IMAGE_SHA256),
            ("frame_width", FRAME_WIDTH),
            ("frame_height", FRAME_HEIGHT),
            ("center_x", FRAME_CENTER_X),
            ("center_y", FRAME_CENTER_Y),
            ("frame_count", 80),
            ("source_frame_count", 80),
            ("trailing_frames", 0),
            ("directions", 8),
            ("frames_per_direction", 10),
            ("frame_ms", 80),
        ):
            assert action[key] == expected, (chr_path, key, action[key])


def validate_runtime_url(configured_url: str) -> int:
    query = parse_qs(urlsplit(configured_url).query)
    if query.get("debug-simulation") != ["1"]:
        raise ValueError("Animal042 attack E2E requires debug-simulation=1")
    ports = query.get("server-port", [])
    if len(ports) != 1 or not ports[0].isdigit() or not 1 <= int(ports[0]) <= 65535:
        raise ValueError("Animal042 attack E2E requires a valid server-port")
    return int(ports[0])


def preview_command() -> str:
    return "previewpetcombat " + CANONICAL_TEMPLATE


def attack_condition() -> str:
    """Wait for a visible, loaded attack pose, not merely an attack request."""
    sheet_id = Path(ATLAS_RELATIVE).stem
    min_visible_area = int(FRAME_WIDTH * FRAME_HEIGHT * MIN_VISIBLE_FRAME_FRACTION)
    half_width, half_height = VIEWPORT_WIDTH // 2, VIEWPORT_HEIGHT // 2
    return (
        "t?.name==="
        + json.dumps(CANONICAL_NAME)
        + "&&t.chr_file?.toLowerCase()==="
        + json.dumps(CANONICAL_CHR.casefold())
        + "&&t.source_hp>0&&t.has_sprite===true&&t.rendered_as==='sprite'"
        + "&&t.render_intent?.action==='攻击'"
        + "&&t.render_intent.requested_url.includes("
        + json.dumps("/sprite/" + sheet_id + "?")
        + ")"
        + "&&t.texture_url?.includes("
        + json.dumps("/sheet/" + sheet_id + "?asset-revision=3")
        + ")"
        + "&&(()=>{const p=t.render_intent?.world_position;"
        + "if(!Array.isArray(p)||p.length!==2"
        + "||![p[0],p[1],t.world_x,t.world_y,t.screen_x,t.screen_y]"
        + ".every(Number.isFinite))return false;"
        + "const sx=p[0]-t.world_x+t.screen_x,sy=p[1]-t.world_y+t.screen_y;"
        + f"if(sx<-{half_width}||sx>={half_width}"
        + f"||sy<-{half_height}||sy>={half_height})return false;"
        + f"const x={half_width}+sx-{FRAME_CENTER_X},"
        + f"y={half_height}+sy-{FRAME_CENTER_Y};"
        + f"const w=Math.max(0,Math.min({VIEWPORT_WIDTH},x+{FRAME_WIDTH})-Math.max(0,x));"
        + f"const h=Math.max(0,Math.min({VIEWPORT_HEIGHT},y+{FRAME_HEIGHT})-Math.max(0,y));"
        + "return w*h>="
        + str(min_visible_area)
        + ";})()"
    )


def assert_attack_consumer(consumer: dict, selection, *, server_port: int) -> str:
    assert consumer["id"] == selection.NPC001_TARGET_ID, consumer
    assert consumer["name"] == CANONICAL_NAME, consumer
    assert consumer["chr_file"].casefold() == CANONICAL_CHR.casefold(), consumer
    assert consumer["source_hp"] > 0, consumer
    assert consumer["has_sprite"] is True, consumer
    assert consumer["rendered_as"] == "sprite", consumer
    intent = consumer["render_intent"]
    assert intent["action"] == "攻击", consumer
    requested_url = intent["requested_url"]
    parts = urlsplit(requested_url)
    assert parts.port == server_port, consumer
    assert parts.path == "/sprite/" + Path(ATLAS_RELATIVE).stem, consumer
    query = parse_qs(parts.query)
    for key, expected in (
        ("asset-revision", "3"),
        ("fw", str(FRAME_WIDTH)),
        ("fh", str(FRAME_HEIGHT)),
        ("cols", "10"),
        ("rows", "8"),
    ):
        assert query.get(key) == [expected], consumer
    assert len(query.get("d", [])) == 1 and 0 <= int(query["d"][0]) < 8, consumer
    assert len(query.get("f", [])) == 1 and 0 <= int(query["f"][0]) < 10, consumer
    assert_loaded_attack_texture(consumer, requested_url)
    return requested_url


def assert_loaded_attack_texture(consumer: dict, requested_url: str) -> None:
    """The rendered Bevy image must be the attack sheet, not a stand fallback."""
    texture_url = consumer["texture_url"]
    assert isinstance(texture_url, str) and texture_url, consumer
    # xlqy_render strips the leading ``http://`` from AssetServer paths.
    texture = urlsplit(texture_url if "://" in texture_url else "http://" + texture_url)
    requested = urlsplit(requested_url)
    assert texture.netloc == requested.netloc, consumer
    assert texture.path == "/sheet/" + Path(ATLAS_RELATIVE).stem, consumer
    assert parse_qs(texture.query) == {"asset-revision": ["3"]}, consumer
    # rendered_as is backed by Bevy AssetServer::LoadState::Loaded for this
    # exact currently displayed sprite handle, as opposed to render_intent.
    assert consumer["rendered_as"] == "sprite", consumer


def assert_visible_attack_consumer(consumer: dict) -> dict:
    """Check the interpolated Bevy draw position in the 800×600 viewport."""
    screen_x, screen_y = consumer["screen_x"], consumer["screen_y"]
    assert type(screen_x) in (int, float) and math.isfinite(screen_x), consumer
    assert type(screen_y) in (int, float) and math.isfinite(screen_y), consumer
    world_x, world_y = consumer["world_x"], consumer["world_y"]
    draw_position = consumer["render_intent"]["world_position"]
    assert isinstance(draw_position, list) and len(draw_position) == 2, consumer
    for value in (world_x, world_y, *draw_position):
        assert type(value) in (int, float) and math.isfinite(value), consumer
    # screen_x/y reflect authoritative entity minus camera, whereas the
    # renderer uses the interpolated render_intent.world_position. Reconstruct
    # the same camera without sampling another, later render frame.
    draw_x = draw_position[0] - world_x + screen_x
    draw_y = draw_position[1] - world_y + screen_y
    anchor_x = VIEWPORT_WIDTH / 2 + draw_x
    anchor_y = VIEWPORT_HEIGHT / 2 + draw_y
    assert 0 <= anchor_x < VIEWPORT_WIDTH, consumer
    assert 0 <= anchor_y < VIEWPORT_HEIGHT, consumer
    left = anchor_x - FRAME_CENTER_X
    top = anchor_y - FRAME_CENTER_Y
    right = left + FRAME_WIDTH
    bottom = top + FRAME_HEIGHT
    visible_width = max(0, min(VIEWPORT_WIDTH, right) - max(0, left))
    visible_height = max(0, min(VIEWPORT_HEIGHT, bottom) - max(0, top))
    fraction = visible_width * visible_height / (FRAME_WIDTH * FRAME_HEIGHT)
    assert fraction >= MIN_VISIBLE_FRAME_FRACTION, (consumer, fraction)
    return {
        "draw_offset_from_camera": [draw_x, draw_y],
        "anchor_logical": [anchor_x, anchor_y],
        "frame_bounds_logical": [left, top, right, bottom],
        "visible_frame_fraction": fraction,
    }


def assert_atlas_response(observation: dict, *, dynamic: bool) -> None:
    assert observation["status"] == 200, observation
    assert observation["content_type"] == "image/png", observation
    assert observation["sha256"] == ATLAS_SHA256, observation
    if dynamic:
        assert observation["cache_control"] == "no-cache", observation


def assert_render_ready(render: dict) -> None:
    assert render["player"]["sprite_drawn"], render
    assert render["map"]["ready"], render
    actors = render["actors"]
    assert render["actor_count"] > 0, render
    assert actors["loaded"] == render["actor_count"], render
    assert actors["loading"] == 0, render
    assert actors["not_loaded"] == 0, render
    assert actors["failed"] == 0, render


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--url", required=True)
    parser.add_argument("--asset-base", required=True)
    parser.add_argument("--client-dist", type=Path, required=True)
    parser.add_argument("--asset-manifest", type=Path, default=SOURCE_MANIFEST)
    parser.add_argument("--cdp", default=DEFAULT_CDP_ENDPOINT)
    parser.add_argument("--work-dir", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    args = parser.parse_args()

    assert not args.work_dir.exists(), "task-specific Pwright directory already exists"
    assert not args.out.exists(), "preserve previous evidence"
    selection = load_selection_module()
    assert_source_manifest(json.loads(args.asset_manifest.read_text(encoding="utf-8")))
    configured_url = selection.runtime_url(args.url, args.asset_base)
    server_port = validate_runtime_url(configured_url)
    errors = selection.audit_served_dist(args.client_dist, configured_url)
    if errors:
        raise RuntimeError("client-dist preflight failed: " + "; ".join(errors))

    args.work_dir.mkdir(parents=True)
    args.out.parent.mkdir(parents=True, exist_ok=True)
    if args.cdp.rstrip("/") == DEFAULT_CDP_ENDPOINT:
        subprocess.run(
            [E2E_CHROME, "start"], check=True, capture_output=True, text=True
        )
        subprocess.run(
            [E2E_CHROME, "status"], check=True, capture_output=True, text=True
        )
    else:
        with urlopen(args.cdp.rstrip("/") + "/json/version", timeout=5) as response:
            if response.status != 200:
                raise RuntimeError(f"remote CDP health check failed: {response.status}")

    browser = GameBrowser(args.work_dir, args.cdp)
    report = {"status": "running", "url": configured_url, "assets": {}}
    try:
        browser.pw("open", configured_url)
        browser.wait("document.visibilityState==='visible'&&window.xlqy_ready===true")
        report["websocket"] = browser.websocket_preflight()
        account = selection.new_account_id()
        report["account"] = account
        selection.register_warrior(browser, account)
        browser.ev("window.xlqy_debug?.(true);true")

        # Arrange: the server-owned pet-combat fixture spawns the canonical
        # source actor and engages its ordinary AI. No action/frame/URL is set.
        browser.ev("window.xlqy_cmd(" + json.dumps(preview_command()) + ");true")
        browser.wait(
            "(()=>{const t=JSON.parse(window.xlqy_render()).entities.find(e=>e.id==="
            + json.dumps(selection.NPC001_TARGET_ID)
            + ");return t?.name==="
            + json.dumps(CANONICAL_NAME)
            + "&&t.chr_file?.toLowerCase()==="
            + json.dumps(CANONICAL_CHR.casefold())
            + "&&t.source_hp>0&&t.has_sprite===true&&t.rendered_as==='sprite';})()"
        )

        # Act: capture an actual authoritative attack with its loaded attack
        # texture visible in the 800×600 game viewport. A missing attack or a
        # stand fallback times out/fails closed; direction/frame remain natural.
        consumer = selection.wait_for_entity_snapshot(browser, attack_condition())
        report["consumer"] = consumer

        # Assert: the server actor endpoint and static route both return the
        # installed V2 bytes, and the whole scene has loaded its visible actors.
        requested_url = assert_attack_consumer(
            consumer, selection, server_port=server_port
        )
        report["visible_attack"] = assert_visible_attack_consumer(consumer)
        dynamic_atlas = selection.fetch_hash(
            browser, selection.actor_sheet_url(requested_url)
        )
        assert_atlas_response(dynamic_atlas, dynamic=True)
        report["dynamic_atlas"] = dynamic_atlas

        static_atlas = selection.fetch_hash(
            browser, args.asset_base.rstrip("/") + "/assets/" + ATLAS_RELATIVE
        )
        assert_atlas_response(static_atlas, dynamic=False)
        report["assets"]["animal042-attack-v2"] = static_atlas

        browser.ready()
        render = browser.ev(
            "(()=>{const r=JSON.parse(window.xlqy_render());return {"
            "player:r.player,map:r.map,actor_count:r.actor_count,"
            "actors:r.actor_sprites};})()"
        )
        assert_render_ready(render)
        report["render"] = render
        browser.pw(
            "screenshot", "--filename", str(args.out.with_suffix(".png").resolve())
        )
        report["status"] = "passed"
    except Exception as error:
        report.update(status="failed", error=str(error))
        try:
            report["failure_render"] = browser.ev(
                "(()=>{const r=JSON.parse(window.xlqy_render());return {"
                "player:r.player,map:r.map,actors:r.actor_sprites,"
                "target:r.entities.find(e=>e.id==="
                + json.dumps(selection.NPC001_TARGET_ID)
                + ")??null};})()"
            )
            browser.pw(
                "screenshot",
                "--filename",
                str(args.out.with_suffix(".failed.png").resolve()),
            )
        except Exception as diagnostic_error:  # noqa: BLE001 - retain first error
            report["diagnostic_error"] = repr(diagnostic_error)
        raise
    finally:
        args.out.write_text(
            json.dumps(report, ensure_ascii=False, indent=2) + "\n", encoding="utf-8"
        )
        try:
            browser.pw("close")
        except (RuntimeError, subprocess.CalledProcessError):
            pass
        print(
            json.dumps(
                {"status": report["status"], "asset_count": len(report["assets"])}
            )
        )


if __name__ == "__main__":
    main()
