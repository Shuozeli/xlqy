"""AAA offline gates for the source-backed Animal056 standing browser E2E."""

from __future__ import annotations

import copy
import importlib.util
import json
import shutil
import subprocess
import sys
from functools import lru_cache
from pathlib import Path
from types import SimpleNamespace

import pytest

# The /tmp strict-assets overlay these gates once read is gone; since
# 8714c2c69 the repository ships the original standing atlas itself, so the
# source-manifest gates run against the checked-in assets tree.
ASSETS = Path(__file__).resolve().parents[2] / "assets"
OVERLAY_MANIFEST = ASSETS / "enemies/manifest.json"


def load_module():
    script = Path(__file__).with_name("animal056-stand-pwright.py")
    spec = importlib.util.spec_from_file_location("animal056_stand_pwright", script)
    assert spec is not None and spec.loader is not None
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


@lru_cache(maxsize=1)
def source_manifest_excerpt() -> dict:
    module = load_module()
    manifest = json.loads(OVERLAY_MANIFEST.read_text(encoding="utf-8"))
    return {
        "visuals": {
            chr_path: manifest["visuals"][chr_path]
            for chr_path in module.SOURCE_CHR_CONSUMERS
        }
    }


def standing_consumer(module, selection, *, query: str | None = None) -> dict:
    if query is None:
        query = "asset-revision=3&fw=320&fh=240&cols=10&rows=8&d=7&f=9"
    return {
        "id": selection.NPC001_TARGET_ID,
        "name": module.CANONICAL_NAME,
        "chr_file": module.CANONICAL_CHR,
        "source_hp": 1203,
        "has_sprite": True,
        "rendered_as": "sprite",
        "world_x": 17004,
        "world_y": 11728,
        "screen_x": -214,
        "screen_y": -13,
        "texture_url": (
            "game.example.test:15023/sheet/"
            + Path(module.ATLAS_RELATIVE).stem
            + "?asset-revision=3"
        ),
        "render_intent": {
            "action": "站立",
            "world_position": [17004, 11728],
            "requested_url": (
                "https://game.example.test:15023/sprite/"
                + Path(module.ATLAS_RELATIVE).stem
                + "?"
                + query
            ),
        },
    }


def evaluate_observer_condition(module, consumer: dict) -> bool:
    if shutil.which("node") is None:
        pytest.skip("Node.js is unavailable for JavaScript predicate smoke test")
    script = (
        "const t=JSON.parse(process.argv[2]);"
        "const match=new Function('t','return ('+process.argv[1]+')');"
        "process.stdout.write(String(match(t)));"
    )
    result = subprocess.run(
        ["node", "-e", script, module.standing_condition(), json.dumps(consumer)],
        check=True,
        capture_output=True,
        text=True,
    )
    return result.stdout == "true"


def test_preview_selects_source_monster_without_forcing_animation():
    # Arrange
    module = load_module()

    # Act
    command = module.preview_command()

    # Assert
    assert command == "previewactor npc-template/npc-list/蓝毒蛙"
    assert "action=" not in command and "direction=" not in command
    assert "frame=" not in command and "/sprite/" not in command


def test_source_template_is_ordinary_blue_poison_frog_enemy():
    # Arrange
    module = load_module()
    templates = json.loads(module.SOURCE_TEMPLATES.read_text(encoding="utf-8"))

    # Act
    module.assert_source_template(templates)

    # Assert
    matches = [t for t in templates if t.get("template_id") == module.CANONICAL_TEMPLATE]
    assert len(matches) == 1
    assert matches[0]["chr_file"].casefold() == module.CANONICAL_CHR.casefold()


def test_source_manifest_covers_both_standing_consumers():
    # Arrange
    module = load_module()
    manifest = source_manifest_excerpt()

    # Act
    module.assert_source_manifest(manifest)

    # Assert
    assert len(module.SOURCE_CHR_CONSUMERS) == 2
    for chr_path in module.SOURCE_CHR_CONSUMERS:
        action = manifest["visuals"][chr_path]["actions"]["站立"]
        assert action["image_digest"] == module.SOURCE_IMAGE_SHA256
        assert action["frame_ms"] == 160


@pytest.mark.parametrize(
    ("chr_path", "field", "wrong"),
    [
        ("/Char/动物/056.chr", "sheet", "/static/enemies/sheets/wrong.png"),
        ("/char/地图/华东/太湖/蓝毒蛙.chr", "image_digest", "0" * 64),
        ("/Char/动物/056.chr", "frame_ms", 80),
        ("/char/地图/华东/太湖/蓝毒蛙.chr", "center_y", 120),
        ("/Char/动物/056.chr", "frames_per_direction", 9),
    ],
)
def test_source_manifest_rejects_wrong_sheet_provenance_or_geometry(
    chr_path, field, wrong
):
    # Arrange
    module = load_module()
    manifest = copy.deepcopy(source_manifest_excerpt())
    manifest["visuals"][chr_path]["actions"]["站立"][field] = wrong

    # Act / Assert
    with pytest.raises(AssertionError):
        module.assert_source_manifest(manifest)


def test_candidate_atlas_bytes_match_expected_v2_sha():
    # Arrange
    module = load_module()

    # Act
    module.assert_local_atlas(OVERLAY_MANIFEST)

    # Assert
    assert (ASSETS / module.ATLAS_RELATIVE).is_file()


def test_stale_local_atlas_fails_hash_gate(tmp_path):
    # Arrange
    module = load_module()
    manifest_path = tmp_path / "assets/enemies/manifest.json"
    atlas = tmp_path / "assets" / module.ATLAS_RELATIVE
    atlas.parent.mkdir(parents=True)
    atlas.write_bytes(b"stale standing atlas")

    # Act / Assert
    with pytest.raises(AssertionError):
        module.assert_local_atlas(manifest_path)


def test_runtime_url_accepts_distinct_static_and_game_ports():
    # Arrange
    module = load_module()
    url = "https://game.example.test:9391/?debug-simulation=1&server-port=15023"

    # Act
    port = module.validate_runtime_url(url)

    # Assert
    assert port == 15023


@pytest.mark.parametrize(
    "url",
    [
        "https://game.example.test:9391/?server-port=15023",
        "https://game.example.test:9391/?debug-simulation=0&server-port=15023",
        "https://game.example.test:9391/?debug-simulation=1&server-port=0",
        "https://game.example.test:9391/?debug-simulation=1&server-port=bad",
    ],
)
def test_runtime_url_rejects_missing_debug_mode_or_game_port(url):
    # Arrange
    module = load_module()

    # Act / Assert
    with pytest.raises(ValueError):
        module.validate_runtime_url(url)


@pytest.mark.parametrize(
    ("mutation", "expected"),
    [
        ("none", True),
        ("wrong_texture", False),
        ("running", False),
        ("dead", False),
        ("unloaded", False),
        ("offscreen", False),
        ("thin_frame_sliver", False),
        ("interpolated_offscreen", False),
    ],
)
def test_javascript_observer_requires_living_visible_loaded_stand(mutation, expected):
    # Arrange
    module = load_module()
    selection = module.load_selection_module()
    consumer = standing_consumer(module, selection)
    if mutation == "wrong_texture":
        consumer["texture_url"] = "game.example.test:15023/sheet/wrong?asset-revision=3"
    elif mutation == "running":
        consumer["render_intent"]["action"] = "跑步"
    elif mutation == "dead":
        consumer["source_hp"] = 0
    elif mutation == "unloaded":
        consumer["rendered_as"] = "dot"
    elif mutation == "offscreen":
        consumer["screen_x"] = -450
    elif mutation == "thin_frame_sliver":
        consumer["screen_x"], consumer["screen_y"] = -390, -290
    elif mutation == "interpolated_offscreen":
        consumer["render_intent"]["world_position"] = [16600, 11728]

    # Act
    matches = evaluate_observer_condition(module, consumer)

    # Assert
    assert matches is expected


def test_consumer_accepts_source_geometry_and_all_direction_bounds():
    # Arrange
    module = load_module()
    selection = module.load_selection_module()
    consumer = standing_consumer(module, selection)

    # Act
    requested_url = module.assert_standing_consumer(
        consumer, selection, server_port=15023
    )

    # Assert
    assert requested_url.endswith("&d=7&f=9")


@pytest.mark.parametrize(
    ("mutation", "wrong"),
    [
        ("name", "守月蓝毒蛙"),
        ("chr_file", "/Char/动物/055.chr"),
        ("source_hp", 0),
        ("rendered_as", "dot"),
        ("render_intent.action", "跑步"),
        ("texture_url", "game.example.test:15023/sheet/wrong?asset-revision=3"),
        ("render_intent.requested_url", "https://game.example.test:15023/sprite/wrong"),
    ],
)
def test_consumer_rejects_wrong_identity_action_or_texture(mutation, wrong):
    # Arrange
    module = load_module()
    selection = module.load_selection_module()
    consumer = standing_consumer(module, selection)
    if mutation.startswith("render_intent."):
        consumer["render_intent"][mutation.removeprefix("render_intent.")] = wrong
    else:
        consumer[mutation] = wrong

    # Act / Assert
    with pytest.raises(AssertionError):
        module.assert_standing_consumer(consumer, selection, server_port=15023)


@pytest.mark.parametrize(
    "query",
    [
        "asset-revision=1&fw=320&fh=240&cols=10&rows=8&d=0&f=0",
        "asset-revision=3&fw=240&fh=240&cols=10&rows=8&d=0&f=0",
        "asset-revision=3&fw=320&fh=240&cols=9&rows=8&d=0&f=0",
        "asset-revision=3&fw=320&fh=240&cols=10&rows=8&d=8&f=0",
        "asset-revision=3&fw=320&fh=240&cols=10&rows=8&d=0&f=10",
        "asset-revision=3&asset-revision=1&fw=320&fh=240&cols=10&rows=8&d=0&f=0",
    ],
)
def test_consumer_rejects_stale_or_out_of_bounds_selection(query):
    # Arrange
    module = load_module()
    selection = module.load_selection_module()
    consumer = standing_consumer(module, selection, query=query)

    # Act / Assert
    with pytest.raises(AssertionError):
        module.assert_standing_consumer(consumer, selection, server_port=15023)


def test_visible_standing_uses_interpolated_draw_coordinates():
    # Arrange
    module = load_module()
    selection = module.load_selection_module()
    consumer = standing_consumer(module, selection)
    consumer["render_intent"]["world_position"] = [17064, 11748]

    # Act
    visible = module.assert_visible_standing_consumer(consumer)

    # Assert
    assert visible["draw_offset_from_camera"] == [-154, 7]
    assert visible["anchor_logical"] == [246, 307]
    assert visible["frame_bounds_logical"] == [87, 147, 407, 387]
    assert visible["visible_frame_fraction"] == 1.0


@pytest.mark.parametrize(
    ("screen_x", "screen_y"),
    [(-401, 0), (401, 0), (0, -301), (0, 301), (-390, -290), (None, 0)],
)
def test_visible_standing_rejects_offscreen_or_tiny_frame(screen_x, screen_y):
    # Arrange
    module = load_module()
    selection = module.load_selection_module()
    consumer = standing_consumer(module, selection)
    consumer["screen_x"], consumer["screen_y"] = screen_x, screen_y

    # Act / Assert
    with pytest.raises(AssertionError):
        module.assert_visible_standing_consumer(consumer)


def test_dynamic_and_static_atlas_require_exact_v2_bytes():
    # Arrange
    module = load_module()
    observation = {
        "status": 200,
        "content_type": "image/png",
        "cache_control": "no-cache",
        "sha256": module.ATLAS_SHA256,
    }

    # Act
    module.assert_atlas_response(observation, dynamic=True)
    module.assert_atlas_response(observation, dynamic=False)

    # Assert
    with pytest.raises(AssertionError):
        module.assert_atlas_response({**observation, "sha256": "0" * 64}, dynamic=True)
    with pytest.raises(AssertionError):
        module.assert_atlas_response(
            {**observation, "cache_control": "public, max-age=3600"}, dynamic=True
        )


def test_render_gate_requires_player_map_and_all_actors_loaded():
    # Arrange
    module = load_module()
    render = {
        "player": {"sprite_drawn": True},
        "map": {"ready": True},
        "actor_count": 2,
        "actors": {"loaded": 2, "loading": 0, "not_loaded": 0, "failed": 0},
    }

    # Act
    module.assert_render_ready(render)

    # Assert
    with pytest.raises(AssertionError):
        module.assert_render_ready({**render, "player": {"sprite_drawn": False}})
    with pytest.raises(AssertionError):
        module.assert_render_ready({**render, "map": {"ready": False}})
    with pytest.raises(AssertionError):
        module.assert_render_ready(
            {**render, "actors": {**render["actors"], "loaded": 1, "not_loaded": 1}}
        )


def test_wrong_dist_mount_aborts_before_chrome(monkeypatch, tmp_path):
    # Arrange
    module = load_module()
    dist = tmp_path / "dist"
    work_dir = tmp_path / "browser-state"
    report = tmp_path / "report.json"
    monkeypatch.setattr(
        sys,
        "argv",
        [
            "animal056-stand-pwright.py",
            "--url",
            "https://game.example.test:9391/?debug-simulation=1&server-port=15023",
            "--asset-base",
            "https://assets.example.test:9391",
            "--client-dist",
            str(dist),
            "--asset-manifest",
            str(OVERLAY_MANIFEST),
            "--work-dir",
            str(work_dir),
            "--out",
            str(report),
        ],
    )
    checked = []
    selection = SimpleNamespace(
        runtime_url=lambda url, _base: url,
        audit_served_dist=lambda path, url: (
            checked.append((path, url)) or ["wrong mount"]
        ),
    )
    monkeypatch.setattr(module, "load_selection_module", lambda: selection)

    def unexpected_launch(*_args, **_kwargs):
        raise AssertionError("Chrome must not launch after preflight failure")

    monkeypatch.setattr(module.subprocess, "run", unexpected_launch)
    monkeypatch.setattr(module, "GameBrowser", unexpected_launch)

    # Act / Assert
    with pytest.raises(RuntimeError, match="client-dist preflight failed"):
        module.main()
    assert checked == [
        (dist, "https://game.example.test:9391/?debug-simulation=1&server-port=15023")
    ]
    assert not work_dir.exists()
    assert not report.exists()
