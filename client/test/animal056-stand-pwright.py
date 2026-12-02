"""Focused real-Chrome gate for the source-backed Animal056 standing atlas."""

from __future__ import annotations

import argparse
import hashlib
import importlib.util
import json
import math
import subprocess
from pathlib import Path
from urllib.parse import parse_qs, urlsplit
from urllib.request import urlopen

from gameplay_browser import GameBrowser
from gameplay_browser.driver import DEFAULT_CDP_ENDPOINT, E2E_CHROME

ANIMAL_ID = "056"
ASSET_FAMILY = "animal"
ATLAS_RELATIVE = "enemies/sheets/526fb22868e01bff33b7.png"
ATLAS_SHA256 = "817616a4b95b85762cb33c99c6a76dc818fa00d825517a8c17d0a873733a2d7e"
# Original reviewed V2 package bytes; the shipped atlas was palette-recompressed on 2026-11-15.
PACKAGE_ATLAS_SHA256 = "e4fd6cef614d9337b594cfade1dff3deba3fba62c67bc75911b46fc80fc37173"
SOURCE_IMAGE = "\\Npc\\动物\\056站立.Img"
SOURCE_IMAGE_SHA256 = "d0311f69b6e05c1182c46f25b91a2f03e5a6c1d14e420d369e1ba98f9839c801"
SOURCE_MANIFEST = Path(__file__).resolve().parents[2] / "assets/enemies/manifest.json"
SOURCE_TEMPLATES = Path(__file__).resolve().parents[2] / "data/monsters/templates.json"
SOURCE_CHR_CONSUMERS = (
    "/Char/动物/056.chr",
    "/char/地图/华东/太湖/蓝毒蛙.chr",
)
CANONICAL_CHR = SOURCE_CHR_CONSUMERS[-1]
CANONICAL_NAME = "蓝毒蛙"
CANONICAL_TEMPLATE = "npc-template/npc-list/蓝毒蛙"
VIEWPORT_WIDTH = 800
VIEWPORT_HEIGHT = 600
FRAME_WIDTH = 320
FRAME_HEIGHT = 240
FRAME_CENTER_X = 159
FRAME_CENTER_Y = 160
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
        action = manifest["visuals"][chr_path]["actions"]["站立"]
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
            ("frame_ms", 160),
        ):
            assert action[key] == expected, (chr_path, key, action.get(key))


def assert_source_template(templates: list[dict]) -> None:
    matches = [t for t in templates if t.get("template_id") == CANONICAL_TEMPLATE]
    assert len(matches) == 1, matches
    template = matches[0]
    assert template["name"] == CANONICAL_NAME, template
    assert template["chr_file"].casefold() == CANONICAL_CHR.casefold(), template
    assert template["entity_kind"] == "Enemy", template
    assert template["npc_list_backed"] is True, template


def select_runtime_consumer(templates: list[dict], name: str) -> tuple[str, str, str]:
    """Use only a real NPC-list template bound to a proven source CHR."""
    matches = [template for template in templates if template.get("name") == name]
    if len(matches) != 1:
        raise ValueError(f"expected one source NPC-list template named {name!r}")
    template = matches[0]
    chr_file = template["chr_file"]
    if (
        template["entity_kind"] != "Enemy"
        or template["npc_list_backed"] is not True
        or chr_file.casefold()
        not in {consumer.casefold() for consumer in SOURCE_CHR_CONSUMERS}
    ):
        raise ValueError(f"consumer lacks source-proven enemy identity: {name!r}")
    return name, template["template_id"], chr_file


def assert_local_atlas(manifest_path: Path) -> None:
    atlas = manifest_path.parents[1] / ATLAS_RELATIVE
    with atlas.open("rb") as source:
        digest = hashlib.file_digest(source, "sha256").hexdigest()
    assert digest in {ATLAS_SHA256, PACKAGE_ATLAS_SHA256}, (atlas, digest)


def validate_runtime_url(configured_url: str) -> int:
    query = parse_qs(urlsplit(configured_url).query)
    if query.get("debug-simulation") != ["1"]:
        raise ValueError(
            f"{ASSET_FAMILY.title()}{ANIMAL_ID} standing E2E requires debug-simulation=1"
        )
    ports = query.get("server-port", [])
    if len(ports) != 1 or not ports[0].isdigit() or not 1 <= int(ports[0]) <= 65535:
        raise ValueError(
            f"{ASSET_FAMILY.title()}{ANIMAL_ID} standing E2E requires a valid server-port"
        )
    return int(ports[0])


def preview_command() -> str:
    """Select the ordinary source monster; the server owns its animation."""
    return "previewactor " + CANONICAL_TEMPLATE


def standing_condition() -> str:
    """Observe a naturally standing, loaded and visible Bevy sprite."""
    sheet_id = Path(ATLAS_RELATIVE).stem
    min_visible_area = int(FRAME_WIDTH * FRAME_HEIGHT * MIN_VISIBLE_FRAME_FRACTION)
    half_width, half_height = VIEWPORT_WIDTH // 2, VIEWPORT_HEIGHT // 2
    return (
        "t?.name==="
        + json.dumps(CANONICAL_NAME)
        + "&&t.chr_file?.toLowerCase()==="
        + json.dumps(CANONICAL_CHR.casefold())
        + "&&t.source_hp>0&&t.has_sprite===true&&t.rendered_as==='sprite'"
        + "&&t.render_intent?.action==='站立'"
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


def assert_standing_consumer(consumer: dict, selection, *, server_port: int) -> str:
    assert consumer["id"] == selection.NPC001_TARGET_ID, consumer
    assert consumer["name"] == CANONICAL_NAME, consumer
    assert consumer["chr_file"].casefold() == CANONICAL_CHR.casefold(), consumer
    assert consumer["source_hp"] > 0, consumer
    assert consumer["has_sprite"] is True, consumer
    assert consumer["rendered_as"] == "sprite", consumer
    intent = consumer["render_intent"]
    assert intent["action"] == "站立", consumer
    requested_url = intent["requested_url"]
    parts = urlsplit(requested_url)
    assert parts.port == server_port, consumer
    assert parts.path == "/sprite/" + Path(ATLAS_RELATIVE).stem, consumer
    query = parse_qs(parts.query)
    for key, expected in (
        ("asset-revision", "3"),
        ("fw", "320"),
        ("fh", "240"),
        ("cols", "10"),
        ("rows", "8"),
    ):
        assert query.get(key) == [expected], consumer
    for key, limit in (("d", 8), ("f", 10)):
        values = query.get(key, [])
        assert len(values) == 1 and values[0].isdigit(), consumer
        assert 0 <= int(values[0]) < limit, consumer
    assert_loaded_standing_texture(consumer, requested_url)
    return requested_url


def assert_loaded_standing_texture(consumer: dict, requested_url: str) -> None:
    """Require the actually loaded Bevy texture, not just an intent URL."""
    texture_url = consumer["texture_url"]
    assert isinstance(texture_url, str) and texture_url, consumer
    # xlqy_render strips the leading ``http://`` from AssetServer paths.
    texture = urlsplit(texture_url if "://" in texture_url else "http://" + texture_url)
    requested = urlsplit(requested_url)
    assert texture.netloc == requested.netloc, consumer
    assert texture.path == "/sheet/" + Path(ATLAS_RELATIVE).stem, consumer
    assert parse_qs(texture.query) == {"asset-revision": ["3"]}, consumer
    # rendered_as derives from AssetServer::LoadState::Loaded for this handle.
    assert consumer["rendered_as"] == "sprite", consumer


def assert_visible_standing_consumer(consumer: dict) -> dict:
    """Validate interpolated draw coordinates in the 800×600 game viewport."""
    screen_x, screen_y = consumer["screen_x"], consumer["screen_y"]
    assert type(screen_x) in (int, float) and math.isfinite(screen_x), consumer
    assert type(screen_y) in (int, float) and math.isfinite(screen_y), consumer
    world_x, world_y = consumer["world_x"], consumer["world_y"]
    draw_position = consumer["render_intent"]["world_position"]
    assert isinstance(draw_position, list) and len(draw_position) == 2, consumer
    for value in (world_x, world_y, *draw_position):
        assert type(value) in (int, float) and math.isfinite(value), consumer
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
    global CANONICAL_NAME, CANONICAL_TEMPLATE, CANONICAL_CHR
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--url", required=True)
    parser.add_argument("--asset-base", required=True)
    parser.add_argument("--client-dist", type=Path, required=True)
    parser.add_argument("--asset-manifest", type=Path, default=SOURCE_MANIFEST)
    parser.add_argument("--consumer-name", help="real source NPC-list consumer to preview")
    parser.add_argument("--cdp", default=DEFAULT_CDP_ENDPOINT)
    parser.add_argument("--work-dir", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    args = parser.parse_args()

    assert not args.work_dir.exists(), "task-specific Pwright directory already exists"
    assert not args.out.exists(), "preserve previous evidence"
    selection = load_selection_module()
    templates = json.loads(SOURCE_TEMPLATES.read_text(encoding="utf-8"))
    if args.consumer_name:
        CANONICAL_NAME, CANONICAL_TEMPLATE, CANONICAL_CHR = select_runtime_consumer(
            templates, args.consumer_name
        )
    assert_source_manifest(json.loads(args.asset_manifest.read_text(encoding="utf-8")))
    assert_source_template(templates)
    assert_local_atlas(args.asset_manifest)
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

        # The server spawns the source monster and selects action, direction,
        # frame and sprite URL. The observer is armed in the same evaluation.
        consumer = selection.wait_for_entity_snapshot(
            browser, standing_condition(), initial_command=preview_command()
        )
        report["consumer"] = consumer

        requested_url = assert_standing_consumer(
            consumer, selection, server_port=server_port
        )
        report["visible_standing"] = assert_visible_standing_consumer(consumer)
        dynamic_atlas = selection.fetch_hash(
            browser, selection.actor_sheet_url(requested_url)
        )
        assert_atlas_response(dynamic_atlas, dynamic=True)
        report["dynamic_atlas"] = dynamic_atlas

        static_atlas = selection.fetch_hash(
            browser, args.asset_base.rstrip("/") + "/assets/" + ATLAS_RELATIVE
        )
        assert_atlas_response(static_atlas, dynamic=False)
        report["assets"][f"{ASSET_FAMILY}{ANIMAL_ID}-stand-v2"] = static_atlas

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
