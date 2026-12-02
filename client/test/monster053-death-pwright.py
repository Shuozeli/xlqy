"""Source-bound real-Chrome gate for all nine Monster053 natural death clips.

Run only after a complete, independently replayed V2 package is selected and
installed on an isolated server. ``previewreward`` prepares a one-HP original
NPC-list enemy; an ordinary player click produces the authoritative kill. The
test controls only the client observation clock, never the action, direction,
frame, sprite URL, or server outcome.
"""

from __future__ import annotations

import argparse
import hashlib
import importlib.util
import json
import math
import subprocess
from io import BytesIO
from pathlib import Path
from urllib.parse import parse_qs, urlsplit
from urllib.request import urlopen

from PIL import Image

from gameplay_browser import GameBrowser
from gameplay_browser.driver import DEFAULT_CDP_ENDPOINT, E2E_CHROME


SOURCE_IMAGE = "\\Npc\\怪物\\053死亡.Img"
LOGICAL_SOURCE = "/npc/怪物/053死亡.img"
SOURCE_SHA256 = "35cbd1ad7377cb4bab9d2790e13c93a6eb2f952111f4889a83f087d476fa71e6"
ATLAS_RELATIVE = "enemies/sheets/e729615cd25d40a68c42.png"
FRAME_WIDTH = 320
FRAME_HEIGHT = 240
FRAME_COUNT = 10
DIRECTIONS = 8
FRAME_MS = 80
SOURCE_TEMPLATES = Path(__file__).resolve().parents[2] / "data/monsters/templates.json"
SOURCE_MANIFEST = Path(__file__).resolve().parents[2] / "assets/enemies/manifest.json"
CASES = (
    ("罗刹鬼", "/Char/任务/关卡/罗刹鬼.chr"),
    ("凶尸", "/char/任务/凶尸.chr"),
    ("凶鬼", "/Char/任务/凶鬼.chr"),
    ("巨熊怪", "/Char/任务/巨熊怪.chr"),
    ("巨爪熊怪", "/Char/地图/华中/巫山秘道/巨爪熊怪.chr"),
    ("大力狼魔", "/Char/地图/华中/桐柏山秘道/大力狼魔.chr"),
    ("凶鬼屠魔", "/Char/地图/华中/衡山山洞/凶鬼屠魔.chr"),
    ("邪战将", "/Char/怪物/053.chr"),
    ("冥金熊", "/char/活动/金2.chr"),
)


def load_module(filename: str, name: str):
    path = Path(__file__).with_name(filename)
    spec = importlib.util.spec_from_file_location(name, path)
    if spec is None or spec.loader is None:
        raise RuntimeError(f"cannot load {path}")
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def sha256_file(path: Path) -> str:
    with path.open("rb") as source:
        return hashlib.file_digest(source, "sha256").hexdigest()


def select_runtime_consumer(templates: list[dict], name: str) -> tuple[str, str]:
    expected = dict(CASES).get(name)
    matches = [row for row in templates if row.get("name") == name]
    if expected is None or len(matches) != 1:
        raise ValueError(f"not one of nine unique original NPC-list consumers: {name!r}")
    row = matches[0]
    if (
        row.get("chr_file", "").casefold() != expected.casefold()
        or row.get("template_id") != f"npc-template/npc-list/{name}"
        or row.get("npc_list_backed") is not True
        or row.get("entity_kind") != "Enemy"
        or row.get("source_action") != 2
        or row.get("interaction") != "ActiveAttack"
    ):
        raise ValueError(f"consumer is not the proven active enemy: {name!r}")
    return row["template_id"], row["chr_file"]


def assert_source_manifest(manifest: dict) -> None:
    for name, chr_path in CASES:
        action = manifest["visuals"][chr_path]["actions"]["死亡"]
        expected = {
            "sheet": "/static/" + ATLAS_RELATIVE,
            "image_ref": SOURCE_IMAGE,
            "image_digest": SOURCE_SHA256,
            "frame_width": FRAME_WIDTH,
            "frame_height": FRAME_HEIGHT,
            "frame_count": FRAME_COUNT * DIRECTIONS,
            "source_frame_count": FRAME_COUNT * DIRECTIONS,
            "trailing_frames": 0,
            "directions": DIRECTIONS,
            "frames_per_direction": FRAME_COUNT,
            "frame_ms": FRAME_MS,
            "center_x": 159,
            "center_y": 165,
        }
        for key, value in expected.items():
            if action.get(key) != value:
                raise AssertionError((name, chr_path, key, action.get(key), value))


def assert_complete_package(package_root: Path, expected_sha256: str) -> dict:
    if len(expected_sha256) != 64 or any(ch not in "0123456789abcdef" for ch in expected_sha256):
        raise ValueError("expected atlas SHA-256 must be 64 lowercase hex characters")
    package = json.loads((package_root / "package.json").read_text(encoding="utf-8"))
    direction_evidence = package.get("selected_direction_evidence", [])
    frames = package.get("frames", [])
    if (
        package.get("version") != "v2"
        or package.get("logical_source") != LOGICAL_SOURCE
        or package.get("source_sha256") != SOURCE_SHA256
        or package.get("frame_count") != FRAME_COUNT * DIRECTIONS
        or package.get("selected_directions") != list(range(DIRECTIONS))
        or package.get("original_directions") != []
        or len(direction_evidence) != DIRECTIONS
        or {row.get("direction") for row in direction_evidence} != set(range(DIRECTIONS))
        or any(
            not all(
                isinstance(row.get(key), dict)
                and len(row[key].get("sha256", "")) == 64
                for key in ("generation_receipt", "raw", "normalized", "validation")
            )
            or row.get("unused_grid_observation", {}).get("passed") is not True
            for row in direction_evidence
        )
        or len(frames) != FRAME_COUNT * DIRECTIONS
        or any(
            row.get("index") != index
            or row.get("direction") != index // FRAME_COUNT
            or row.get("version") != "v2"
            or row.get("fallback_reason") is not None
            for index, row in enumerate(frames)
        )
    ):
        raise ValueError("Monster053 death package is not complete source-proven V2")
    targets = package.get("targets", [])
    if len(targets) != 1:
        raise ValueError("expected exactly one shared death atlas target")
    target = targets[0]
    consumers = target.get("consumers", [])
    layer = target.get("layer", {})
    runtime_import = target.get("runtime_import", {})
    expected_visuals = {visual.casefold() for _, visual in CASES}
    if (
        target.get("runtime_path") != ATLAS_RELATIVE
        or target.get("file") != "atlas-0.png"
        or target.get("sha256") != expected_sha256
        or layer.get("sheet") != "/static/" + ATLAS_RELATIVE
        or layer.get("image_ref") != SOURCE_IMAGE
        or layer.get("image_digest") != SOURCE_SHA256
        or layer.get("frame_width") != FRAME_WIDTH
        or layer.get("frame_height") != FRAME_HEIGHT
        or layer.get("frames_per_direction") != FRAME_COUNT
        or layer.get("directions") != DIRECTIONS
        or layer.get("frame_ms") != FRAME_MS
        or runtime_import.get("version") != "v2"
        or runtime_import.get("selected_directions") != list(range(DIRECTIONS))
        or runtime_import.get("original_directions") != []
        or runtime_import.get("output_sha256") != expected_sha256
        or len(consumers) != len(CASES)
        or {row.get("visual", "").casefold() for row in consumers} != expected_visuals
        or any(
            row.get("action") != "死亡"
            or row.get("runtime_path") != ATLAS_RELATIVE
            or row.get("manifest_image_ref") != SOURCE_IMAGE
            or row.get("manifest_source_sha256") != SOURCE_SHA256
            or row.get("canonical_identity_proven") is not True
            or row.get("canonical_archive") != "npc6.big"
            or row.get("canonical_image_ref") != LOGICAL_SOURCE
            or row.get("canonical_source_sha256") != SOURCE_SHA256
            or row.get("source_matches") is not True
            or row.get("reference_matches") is not True
            for row in consumers
        )
        or sha256_file(package_root / "atlas-0.png") != expected_sha256
    ):
        raise ValueError("death package atlas or nine CHR identities are not proven")
    return package


def assert_installed_atlas(manifest_path: Path, expected_sha256: str) -> Path:
    atlas = manifest_path.parents[1] / ATLAS_RELATIVE
    actual = sha256_file(atlas)
    if actual != expected_sha256:
        raise ValueError(f"selected death atlas not installed: {actual}")
    return atlas


def assert_atlas_response(observation: dict, expected_sha256: str, *, dynamic: bool) -> None:
    assert observation["status"] == 200, observation
    assert observation["content_type"] == "image/png", observation
    assert observation["sha256"] == expected_sha256, observation
    if dynamic:
        assert observation["cache_control"] == "no-cache", observation


def verify_http_matrix(server_origin: str, atlas: Path) -> dict:
    """Compare every HTTP sprite crop against installed atlas RGBA pixels."""
    with Image.open(atlas) as opened:
        source = opened.convert("RGBA")
    if source.size != (FRAME_WIDTH * FRAME_COUNT, FRAME_HEIGHT * DIRECTIONS):
        raise ValueError(f"wrong Monster053 death atlas dimensions: {source.size}")
    rows = []
    sheet = Path(ATLAS_RELATIVE).stem
    for direction in range(DIRECTIONS):
        for frame in range(FRAME_COUNT):
            url = (
                f"{server_origin.rstrip('/')}/sprite/{sheet}?d={direction}&f={frame}"
                f"&fw={FRAME_WIDTH}&fh={FRAME_HEIGHT}&cols={FRAME_COUNT}"
                f"&rows={DIRECTIONS}&asset-revision=3"
            )
            with urlopen(url, timeout=15) as response:
                body = response.read()
                status = response.status
                content_type = response.headers.get_content_type()
            with Image.open(BytesIO(body)) as opened:
                actual = opened.convert("RGBA")
            box = (
                frame * FRAME_WIDTH,
                direction * FRAME_HEIGHT,
                (frame + 1) * FRAME_WIDTH,
                (direction + 1) * FRAME_HEIGHT,
            )
            passed = (
                status == 200
                and content_type == "image/png"
                and actual.size == (FRAME_WIDTH, FRAME_HEIGHT)
                and actual.tobytes() == source.crop(box).tobytes()
            )
            rows.append({"direction": direction, "frame": frame, "passed": passed})
    return {"passed": len(rows) == 80 and all(row["passed"] for row in rows), "rows": rows}


def _one(query: dict[str, list[str]], key: str) -> str:
    values = query.get(key, [])
    if len(values) != 1:
        raise ValueError(f"missing or duplicate frame query: {key}")
    return values[0]


def visible_frame_fraction(entity: dict) -> float:
    """Reconstruct the Bevy draw box from one coherent 800×600 snapshot."""
    intent = entity.get("render_intent") or {}
    position = intent.get("world_position")
    values = (entity.get("world_x"), entity.get("world_y"), entity.get("screen_x"), entity.get("screen_y"))
    if not isinstance(position, list) or len(position) != 2:
        return 0.0
    numbers = (*position, *values)
    if any(type(value) not in (int, float) or not math.isfinite(value) for value in numbers):
        return 0.0
    screen_x = position[0] - values[0] + values[2]
    screen_y = position[1] - values[1] + values[3]
    left = 400 + screen_x - 159
    top = 300 + screen_y - 165
    width = max(0, min(800, left + FRAME_WIDTH) - max(0, left))
    height = max(0, min(600, top + FRAME_HEIGHT) - max(0, top))
    return width * height / (FRAME_WIDTH * FRAME_HEIGHT)


def assess_death_samples(samples: list[dict], name: str, chr_path: str, authority: str) -> dict:
    """A pass requires ten ordered source-bound, visible, fully loaded frames."""
    errors: list[str] = []
    observed_frames: list[int] = []
    observed_directions: set[int] = set()
    expected_sheet = Path(ATLAS_RELATIVE).stem
    for expected_frame, row in enumerate(samples):
        render = row.get("render", {})
        player = render.get("player", {})
        actors = render.get("actor_sprites", {})
        if (
            row.get("visibility") != "visible"
            or render.get("map", {}).get("ready") is not True
            or render.get("map", {}).get("background", {}).get("ready") is not True
            or player.get("sprite_drawn") is not True
            or player.get("life", 0) <= 0
            or render.get("actor_count", 0) <= 0
            or actors.get("loaded") != render.get("actor_count")
            or any(actors.get(key) != 0 for key in ("loading", "failed", "not_loaded"))
        ):
            errors.append(f"frame-{expected_frame}-scene-not-fully-loaded")
        entity = render.get("target")
        if (
            not isinstance(entity, dict)
            or entity.get("name") != name
            or entity.get("chr_file", "").casefold() != chr_path.casefold()
            or entity.get("hp") != 0
            or entity.get("source_hp") != 0
            or entity.get("state") != 8
            or entity.get("rendered_as") != "sprite"
            or entity.get("has_sprite") is not True
        ):
            errors.append(f"frame-{expected_frame}-dead-actor-identity")
            continue
        if row.get("controlled_expected_frame") != expected_frame:
            errors.append(f"frame-{expected_frame}-observation-clock")
        if visible_frame_fraction(entity) < 0.5:
            errors.append(f"frame-{expected_frame}-offscreen")
        intent = entity.get("render_intent") or {}
        url = urlsplit(intent.get("requested_url") or "")
        texture_url = entity.get("texture_url") or ""
        texture = urlsplit(texture_url if "://" in texture_url else "http://" + texture_url)
        try:
            query = parse_qs(url.query)
            frame = int(_one(query, "f"))
            direction = int(_one(query, "d"))
            geometry = tuple(int(_one(query, key)) for key in ("fw", "fh", "cols", "rows"))
        except (TypeError, ValueError) as error:
            errors.append(f"frame-{expected_frame}-query:{error}")
            continue
        if (
            intent.get("action") != "死亡"
            or intent.get("state") != 8
            or intent.get("direction") != direction
            or url.scheme not in {"http", "https"}
            or url.netloc != authority
            or url.path != f"/sprite/{expected_sheet}"
            or parse_qs(url.query).get("asset-revision") != ["3"]
            or geometry != (FRAME_WIDTH, FRAME_HEIGHT, FRAME_COUNT, DIRECTIONS)
            or texture.netloc != authority
            or texture.path != f"/sheet/{expected_sheet}"
            or parse_qs(texture.query) != {"asset-revision": ["3"]}
            or entity.get("frame_url") != intent["requested_url"].removeprefix("http://")
        ):
            errors.append(f"frame-{expected_frame}-source-or-intent")
        if frame != expected_frame:
            errors.append(f"frame-{expected_frame}-wrong-frame-{frame}")
        if not 0 <= direction < DIRECTIONS:
            errors.append(f"frame-{expected_frame}-wrong-direction-{direction}")
        observed_frames.append(frame)
        observed_directions.add(direction)
    if len(samples) != FRAME_COUNT or observed_frames != list(range(FRAME_COUNT)):
        errors.append("incomplete-or-unordered-death-clip")
    if len(observed_directions) != 1:
        errors.append("death-direction-changed")
    return {
        "passed": not errors,
        "errors": errors,
        "frames": observed_frames,
        "directions": sorted(observed_directions),
        "full_runtime_approved": False,
    }


def pause_on_authoritative_death_expression(actor_id: str) -> str:
    encoded_id = json.dumps(actor_id)
    return (
        "new Promise((resolve,reject)=>{let done=false;"
        "const timeout=setTimeout(()=>{done=true;reject(new Error('death-state-timeout'));},45000);"
        "const sample=()=>{if(done)return;const r=JSON.parse(window.xlqy_render());"
        "const e=r.entities.find(x=>x.id===" + encoded_id + ");"
        "if(e?.hp===0&&e.source_hp===0&&e.state===8){done=true;clearTimeout(timeout);"
        "window.xlqy_time('pause',0);resolve({last_action:r.last_action,"
        "last_action_seq:r.last_action_seq});return;}requestAnimationFrame(sample);};sample();})"
    )


def _render_sample_expression(actor_id: str) -> str:
    return (
        "(()=>{const r=JSON.parse(window.xlqy_render());return {"
        "visibility:document.visibilityState,timeline_seconds:r.timeline.seconds,"
        "render:{player:r.player,map:r.map,actor_count:r.actor_count,"
        "actor_sprites:r.actor_sprites,target:r.entities.find(e=>e.id==="
        + json.dumps(actor_id)
        + ")??null}};})()"
    )


def capture_natural_death(browser, selection, name: str, chr_path: str, template_id: str, walk):
    actor_id = selection.NPC001_TARGET_ID
    browser.ev("window.xlqy_cmd(" + json.dumps("previewreward " + template_id) + ");true")
    browser.wait(
        "(()=>{const r=JSON.parse(window.xlqy_render()),e=r.entities.find(x=>x.id==="
        + json.dumps(actor_id)
        + ");return e?.name==="
        + json.dumps(name)
        + "&&e.chr_file?.toLowerCase()==="
        + json.dumps(chr_path.casefold())
        + "&&e.hp===1&&e.source_hp===1&&e.state!==8"
        + "&&e.has_sprite===true&&e.rendered_as==='sprite';})()"
    )
    walk.wait_for_render_ready(browser, walk.load_harness())
    scene = browser.ev("JSON.parse(window.xlqy_render())")
    if any(e.get("kind") in {"pet", "summon"} for e in scene["entities"]):
        raise ValueError("death fixture still has a combat companion")
    actor = next(e for e in scene["entities"] if e["id"] == actor_id)
    start_seq = scene["last_action_seq"]
    player_x, player_y = scene["player"]["confirmed"]
    distance = math.hypot(actor["world_x"] - player_x, actor["world_y"] - player_y)
    if distance > 42:
        travel = distance - 42
        x = round(player_x + (actor["world_x"] - player_x) * travel / distance)
        y = round(player_y + (actor["world_y"] - player_y) * travel / distance)
        browser.ev("window.xlqy_cmd(" + json.dumps(f"walk {x} {y}") + ");true")
        browser.wait(
            "(()=>{const r=JSON.parse(window.xlqy_render()),p=r.player,"
            "e=r.entities.find(x=>x.id==="
            + json.dumps(actor_id)
            + ");return e?.hp===1&&e.state!==8&&!p.moving&&!p.path_waiting"
            "&&!p.run_active&&p.route_destination===null&&p.waypoints_remaining===0;})()"
        )
    # The ordinary click dispatches a typed basic attack. Only the server may
    # set target HP/state and the client's death renderer chooses each frame.
    browser.ev("window.xlqy_cmd(" + json.dumps("clickid " + actor_id) + ");true")
    outcome = browser.ev(pause_on_authoritative_death_expression(actor_id))
    paused = True
    try:
        browser.wait("JSON.parse(window.xlqy_render()).timeline.paused===true")
        action = outcome["last_action"]
        if (
            outcome["last_action_seq"] <= start_seq
            or action.get("kind") != "basic_attack"
            or action.get("target_id") != actor_id
            or action.get("result") != "killed"
        ):
            raise AssertionError(f"death was not an authoritative player kill: {outcome}")
        walk.wait_for_render_ready(browser, walk.load_harness())
        start_seconds = float(browser.ev("JSON.parse(window.xlqy_render()).timeline.seconds"))
        samples = []
        for frame in range(FRAME_COUNT):
            if frame:
                browser.ev(f"window.xlqy_time('advance',{FRAME_MS});true")
                expected_seconds = start_seconds + frame * FRAME_MS / 1_000
                browser.wait(
                    "Math.abs(JSON.parse(window.xlqy_render()).timeline.seconds-"
                    + repr(expected_seconds)
                    + ")<0.0005"
                )
            row = browser.ev(_render_sample_expression(actor_id))
            row["controlled_expected_frame"] = frame
            samples.append(row)
        return {"action": action, "samples": samples, "start_seconds": start_seconds}
    finally:
        if paused:
            browser.ev("window.xlqy_time('resume',0);true")
            browser.wait("JSON.parse(window.xlqy_render()).timeline.paused===false")


def run_case(args, selection, walk, case, expected_sha256: str, configured_url: str) -> dict:
    name, expected_chr = case
    templates = json.loads(SOURCE_TEMPLATES.read_text(encoding="utf-8"))
    template_id, chr_path = select_runtime_consumer(templates, name)
    assert chr_path.casefold() == expected_chr.casefold()
    case_dir = args.work_dir / str(CASES.index(case))
    case_dir.mkdir(parents=True)
    browser = GameBrowser(case_dir, args.cdp)
    case_report = {"name": name, "chr_file": chr_path, "passed": False}
    owner = None
    pet_transfer = None
    try:
        browser.pw("open", configured_url)
        browser.wait("document.visibilityState==='visible'&&window.xlqy_ready===true")
        case_report["websocket"] = browser.websocket_preflight()
        account = selection.new_account_id()
        case_report["account"] = account
        selection.register_warrior(browser, account)
        owner = browser.ev(selection.RENDER_STATE + ".player.name")
        browser.ev("window.xlqy_debug?.(true);true")
        pet_transfer = selection.unequip_starter_pet(browser, owner)
        observation = capture_natural_death(browser, selection, name, chr_path, template_id, walk)
        case_report["action"] = observation["action"]
        case_report["samples"] = observation["samples"]
        authority = urlsplit(args.asset_base).netloc
        assessment = assess_death_samples(observation["samples"], name, chr_path, authority)
        case_report["assessment"] = assessment
        if not assessment["passed"]:
            raise AssertionError(f"{name} complete natural death clip failed: {assessment['errors']}")
        first = observation["samples"][0]["render"]["target"]
        requested_url = first["render_intent"]["requested_url"]
        dynamic = selection.fetch_hash(browser, selection.actor_sheet_url(requested_url))
        assert_atlas_response(dynamic, expected_sha256, dynamic=True)
        case_report["dynamic_atlas"] = dynamic
        static = selection.fetch_hash(
            browser, args.asset_base.rstrip("/") + "/assets/" + ATLAS_RELATIVE
        )
        assert_atlas_response(static, expected_sha256, dynamic=False)
        case_report["static_atlas"] = static
        browser.pw("screenshot", "--filename", str((args.out / f"{name}.png").resolve()))
        case_report["passed"] = True
    except Exception as error:
        case_report["error"] = repr(error)
        try:
            case_report["failure_render"] = browser.ev(
                "(()=>{const r=JSON.parse(window.xlqy_render());return {"
                "player:r.player,map:r.map,actor_sprites:r.actor_sprites,"
                "target:r.entities.find(e=>e.id==="
                + json.dumps(selection.NPC001_TARGET_ID)
                + ")??null,last_action:r.last_action};})()"
            )
            browser.pw(
                "screenshot", "--filename", str((args.out / f"{name}.failed.png").resolve())
            )
        except Exception as diagnostic_error:  # noqa: BLE001 - preserve primary error
            case_report["diagnostic_error"] = repr(diagnostic_error)
    finally:
        if owner is not None and pet_transfer is not None:
            try:
                selection.restore_starter_pet(browser, owner, pet_transfer)
                case_report["pet_restored"] = True
            except Exception as cleanup_error:  # noqa: BLE001 - preserve case result
                case_report["pet_restore_error"] = repr(cleanup_error)
                case_report["passed"] = False
        try:
            browser.pw("close")
        except (RuntimeError, subprocess.CalledProcessError):
            pass
    return case_report


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--url", required=True)
    parser.add_argument("--asset-base", required=True)
    parser.add_argument("--client-dist", required=True, type=Path)
    parser.add_argument("--asset-manifest", type=Path, default=SOURCE_MANIFEST)
    parser.add_argument("--package", required=True, type=Path)
    parser.add_argument("--expected-atlas-sha256", required=True)
    parser.add_argument("--consumer-name", choices=[name for name, _ in CASES])
    parser.add_argument("--cdp", default=DEFAULT_CDP_ENDPOINT)
    parser.add_argument("--work-dir", required=True, type=Path)
    parser.add_argument("--out", required=True, type=Path, help="new evidence directory")
    args = parser.parse_args()
    if args.work_dir.exists() or args.out.exists():
        raise ValueError("task-specific Pwright and evidence directories must be new")
    expected_sha256 = args.expected_atlas_sha256
    assert_complete_package(args.package, expected_sha256)
    assert_source_manifest(json.loads(args.asset_manifest.read_text(encoding="utf-8")))
    atlas = assert_installed_atlas(args.asset_manifest, expected_sha256)
    selection = load_module("asset-selection-pwright.py", "monster053_death_selection")
    walk = load_module("monster053-walk-pwright.py", "monster053_death_walk_gate")
    configured_url = selection.runtime_url(args.url, args.asset_base)
    server_port = walk.load_harness().validate_runtime_url(configured_url)
    if urlsplit(args.asset_base).port != server_port:
        raise ValueError("authoritative server-port does not match asset-base")
    if urlsplit(args.asset_base).hostname != "dev.example.com":
        raise ValueError("use the explicit full Tailscale MagicDNS test origin")
    errors = selection.audit_served_dist(args.client_dist, configured_url)
    if errors:
        raise ValueError("client-dist preflight failed: " + "; ".join(errors))
    args.work_dir.mkdir(parents=True)
    args.out.mkdir(parents=True)
    if args.cdp.rstrip("/") == DEFAULT_CDP_ENDPOINT:
        subprocess.run([E2E_CHROME, "start"], check=True, capture_output=True, text=True)
        subprocess.run([E2E_CHROME, "status"], check=True, capture_output=True, text=True)
    else:
        with urlopen(args.cdp.rstrip("/") + "/json/version", timeout=5) as response:
            if response.status != 200:
                raise RuntimeError("CDP endpoint is not healthy")
    report = {
        "scope": "monster053-death-source-proven-natural-clips",
        "coverage": "all-nine-consumers" if args.consumer_name is None else "single-consumer",
        "passed": False,
        "complete_source_consumer_matrix": False,
        "full_runtime_approved": False,
        "package_sha256": sha256_file(args.package / "package.json"),
        "expected_atlas_sha256": expected_sha256,
        "url": configured_url,
        "cases": [],
    }
    try:
        report["http_matrix"] = verify_http_matrix(args.asset_base, atlas)
        if not report["http_matrix"]["passed"]:
            raise AssertionError("80-frame HTTP crop matrix failed")
        for case in CASES if args.consumer_name is None else [
            case for case in CASES if case[0] == args.consumer_name
        ]:
            outcome = run_case(args, selection, walk, case, expected_sha256, configured_url)
            report["cases"].append(outcome)
            if not outcome["passed"]:
                raise AssertionError(f"natural death failed for {case[0]}: {outcome.get('error')}")
        report["passed"] = len(report["cases"]) == (
            len(CASES) if args.consumer_name is None else 1
        ) and all(case["passed"] for case in report["cases"])
        report["complete_source_consumer_matrix"] = (
            args.consumer_name is None and report["passed"]
        )
    except Exception as error:
        report["error"] = repr(error)
    finally:
        (args.out / "report.json").write_text(
            json.dumps(report, ensure_ascii=False, indent=2) + "\n", encoding="utf-8"
        )
    print(json.dumps({"passed": report["passed"], "cases": len(report["cases"])}))
    raise SystemExit(0 if report["passed"] else 1)


if __name__ == "__main__":
    main()
