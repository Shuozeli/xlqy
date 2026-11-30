"""AAA offline checks for the source-backed Animal042 running E2E."""

from __future__ import annotations

import copy
import hashlib
import importlib.util
import json
import shutil
import subprocess
import sys
from functools import lru_cache
from pathlib import Path
from types import SimpleNamespace

import pytest


def load_module():
    script = Path(__file__).with_name("animal042-run-pwright.py")
    spec = importlib.util.spec_from_file_location("animal042_run_pwright", script)
    assert spec is not None and spec.loader is not None
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


@lru_cache(maxsize=1)
def source_manifest_excerpt() -> dict:
    module = load_module()
    manifest = json.loads(module.SOURCE_MANIFEST.read_text(encoding="utf-8"))
    return {
        "visuals": {
            chr_path: manifest["visuals"][chr_path]
            for chr_path in module.SOURCE_CHR_CONSUMERS
        }
    }


def running_consumer(module, selection, *, query: str | None = None) -> dict:
    if query is None:
        query = "asset-revision=3&fw=320&fh=240&cols=10&rows=8&d=7&f=9"
    return {
        "id": selection.NPC001_TARGET_ID,
        "name": module.CANONICAL_NAME,
        "chr_file": module.CANONICAL_CHR,
        "source_hp": 5640,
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
            "action": "跑步",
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
        ["node", "-e", script, module.running_condition(), json.dumps(consumer)],
        check=True,
        capture_output=True,
        text=True,
    )
    return result.stdout == "true"


def test_preview_command_leaves_action_direction_and_frame_to_server():
    # Arrange
    module = load_module()

    # Act
    command = module.preview_command()

    # Assert
    assert command == "previewpetcombat npc-template/npc-list/龙虾妖"
    assert "action=" not in command and "direction=" not in command
    assert "frame=" not in command and "/sprite/" not in command


def test_running_observer_requires_living_visible_loaded_run_on_expected_sheet():
    # Arrange
    module = load_module()

    # Act
    condition = module.running_condition()

    # Assert
    assert "t.source_hp>0" in condition
    assert "t.render_intent?.action==='跑步'" in condition
    assert "/sprite/" + Path(module.ATLAS_RELATIVE).stem + "?" in condition
    assert (
        "/sheet/" + Path(module.ATLAS_RELATIVE).stem + "?asset-revision=3" in condition
    )
    assert "p[0]-t.world_x+t.screen_x" in condition
    assert "p[1]-t.world_y+t.screen_y" in condition
    assert "w*h>=38400" in condition
    assert json.dumps(module.CANONICAL_NAME) in condition
    assert "t.chr_file?.toLowerCase()" in condition


@pytest.mark.parametrize(
    ("mutation", "expected"),
    [
        ("none", True),
        ("standing_texture", False),
        ("attack_action", False),
        ("dead", False),
        ("unloaded", False),
        ("offscreen", False),
        ("thin_frame_sliver", False),
        ("interpolated_offscreen", False),
    ],
)
def test_javascript_observer_fails_closed_without_natural_visible_run(
    mutation, expected
):
    # Arrange
    module = load_module()
    selection = module.load_selection_module()
    consumer = running_consumer(module, selection)
    if mutation == "standing_texture":
        consumer["texture_url"] = (
            "game.example.test:15023/sheet/be431e68076d22e92088?asset-revision=3"
        )
    elif mutation == "attack_action":
        consumer["render_intent"]["action"] = "攻击"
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


def test_source_manifest_covers_all_three_canonical_running_consumers():
    # Arrange
    module = load_module()
    manifest = source_manifest_excerpt()

    # Act
    module.assert_source_manifest(manifest)

    # Assert
    assert len(module.SOURCE_CHR_CONSUMERS) == 3
    for chr_path in module.SOURCE_CHR_CONSUMERS:
        action = manifest["visuals"][chr_path]["actions"]["跑步"]
        assert action["image_ref"] == module.SOURCE_IMAGE
        assert action["image_digest"] == module.SOURCE_IMAGE_SHA256
        assert action["frame_ms"] == 80


@pytest.mark.parametrize(
    ("chr_path", "field", "wrong"),
    [
        ("/char/任务/虾将.chr", "sheet", "/static/enemies/sheets/wrong.png"),
        ("/char/地图/华东/太湖湖底/龙虾.chr", "image_digest", "0" * 64),
        ("/Char/地图/华中/洞庭湖底/龙虾妖.chr", "frame_ms", 160),
        ("/Char/地图/华中/洞庭湖底/龙虾妖.chr", "frames_per_direction", 9),
        ("/Char/地图/华中/洞庭湖底/龙虾妖.chr", "center_y", 120),
    ],
)
def test_source_manifest_rejects_wrong_identity_geometry_or_timing(
    chr_path, field, wrong
):
    # Arrange
    module = load_module()
    manifest = copy.deepcopy(source_manifest_excerpt())
    manifest["visuals"][chr_path]["actions"]["跑步"][field] = wrong

    # Act / Assert
    with pytest.raises(AssertionError):
        module.assert_source_manifest(manifest)


def test_local_atlas_bytes_match_expected_v2_sha():
    # Arrange
    module = load_module()
    atlas = module.SOURCE_MANIFEST.parents[1] / module.ATLAS_RELATIVE

    # Act
    with atlas.open("rb") as source:
        actual = hashlib.file_digest(source, "sha256").hexdigest()

    # Assert
    assert actual == module.ATLAS_SHA256


def test_runtime_url_accepts_separate_static_and_game_ports():
    # Arrange
    module = load_module()
    configured_url = (
        "https://game.example.test:9391/preview/?debug-simulation=1&server-port=15023"
    )

    # Act
    port = module.validate_runtime_url(configured_url)

    # Assert
    assert port == 15023


@pytest.mark.parametrize(
    "configured_url",
    [
        "https://game.example.test:9391/preview/?server-port=15023",
        "https://game.example.test:9391/preview/?debug-simulation=0&server-port=15023",
        "https://game.example.test:9391/preview/?debug-simulation=1&server-port=0",
        "https://game.example.test:9391/preview/?debug-simulation=1&server-port=bad",
    ],
)
def test_runtime_url_rejects_missing_debug_mode_or_game_port(configured_url):
    # Arrange
    module = load_module()

    # Act / Assert
    with pytest.raises(ValueError):
        module.validate_runtime_url(configured_url)


def test_running_consumer_accepts_source_geometry_and_direction_bounds():
    # Arrange
    module = load_module()
    selection = module.load_selection_module()
    consumer = running_consumer(module, selection)

    # Act
    requested_url = module.assert_running_consumer(
        consumer, selection, server_port=15023
    )

    # Assert
    assert requested_url.endswith("&d=7&f=9")


def test_visible_running_uses_center_relative_and_interpolated_offsets():
    # Arrange
    module = load_module()
    selection = module.load_selection_module()
    consumer = running_consumer(module, selection)
    consumer["render_intent"]["world_position"] = [17064, 11748]

    # Act
    visible = module.assert_visible_running_consumer(consumer)

    # Assert
    assert visible["draw_offset_from_camera"] == [-154, 7]
    assert visible["anchor_logical"] == [246, 307]
    assert visible["frame_bounds_logical"] == [89, 152, 409, 392]
    assert visible["visible_frame_fraction"] == 1.0


@pytest.mark.parametrize(
    ("screen_x", "screen_y"),
    [(-401, 0), (401, 0), (0, -301), (0, 301), (-390, -290), (None, 0)],
)
def test_visible_running_rejects_offscreen_or_tiny_visible_frame(screen_x, screen_y):
    # Arrange
    module = load_module()
    selection = module.load_selection_module()
    consumer = running_consumer(module, selection)
    consumer["screen_x"] = screen_x
    consumer["screen_y"] = screen_y

    # Act / Assert
    with pytest.raises(AssertionError):
        module.assert_visible_running_consumer(consumer)


@pytest.mark.parametrize(
    ("mutation", "wrong"),
    [
        ("name", "虾将"),
        ("chr_file", "/char/地图/华东/太湖湖底/龙虾.chr"),
        ("source_hp", 0),
        ("has_sprite", False),
        ("rendered_as", "dot"),
        ("render_intent.action", "攻击"),
        (
            "render_intent.requested_url",
            "https://game.example.test:15023/sprite/wrong?asset-revision=3",
        ),
    ],
)
def test_running_consumer_rejects_wrong_identity_or_unobserved_action(mutation, wrong):
    # Arrange
    module = load_module()
    selection = module.load_selection_module()
    consumer = running_consumer(module, selection)
    if mutation.startswith("render_intent."):
        consumer["render_intent"][mutation.removeprefix("render_intent.")] = wrong
    else:
        consumer[mutation] = wrong

    # Act / Assert
    with pytest.raises(AssertionError):
        module.assert_running_consumer(consumer, selection, server_port=15023)


@pytest.mark.parametrize(
    "texture_url",
    [
        "game.example.test:15023/sheet/be431e68076d22e92088?asset-revision=3",
        "game.example.test:9391/sheet/d33b19cb2e979e4dac90?asset-revision=3",
        "game.example.test:15023/sheet/d33b19cb2e979e4dac90?asset-revision=1",
    ],
)
def test_running_consumer_rejects_standing_fallback_or_wrong_texture(texture_url):
    # Arrange
    module = load_module()
    selection = module.load_selection_module()
    consumer = running_consumer(module, selection)
    consumer["texture_url"] = texture_url

    # Act / Assert
    with pytest.raises(AssertionError):
        module.assert_running_consumer(consumer, selection, server_port=15023)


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
def test_running_consumer_rejects_stale_or_out_of_bounds_geometry(query):
    # Arrange
    module = load_module()
    selection = module.load_selection_module()
    consumer = running_consumer(module, selection, query=query)

    # Act / Assert
    with pytest.raises(AssertionError):
        module.assert_running_consumer(consumer, selection, server_port=15023)


def test_running_consumer_rejects_static_port_for_dynamic_sprite():
    # Arrange
    module = load_module()
    selection = module.load_selection_module()
    consumer = running_consumer(module, selection)
    consumer["render_intent"]["requested_url"] = consumer["render_intent"][
        "requested_url"
    ].replace(":15023", ":9391")

    # Act / Assert
    with pytest.raises(AssertionError):
        module.assert_running_consumer(consumer, selection, server_port=15023)


def test_dynamic_and_static_atlas_require_exact_v2_sha():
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


def test_render_gate_requires_player_map_and_every_actor_loaded():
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
        module.assert_render_ready(
            {**render, "actors": {**render["actors"], "loaded": 1, "not_loaded": 1}}
        )
    with pytest.raises(AssertionError):
        module.assert_render_ready({**render, "player": {"sprite_drawn": False}})
    with pytest.raises(AssertionError):
        module.assert_render_ready({**render, "map": {"ready": False}})


def test_dist_preflight_rejects_wrong_mount_before_chrome_launch(monkeypatch, tmp_path):
    # Arrange
    module = load_module()
    dist = tmp_path / "dist"
    work_dir = tmp_path / "browser-state"
    report = tmp_path / "report.json"
    url = "https://game.example.test:9391/preview/?debug-simulation=1&server-port=15023"
    monkeypatch.setattr(
        sys,
        "argv",
        [
            "animal042-run-pwright.py",
            "--url",
            url,
            "--asset-base",
            "https://assets.example.test:9391",
            "--client-dist",
            str(dist),
            "--work-dir",
            str(work_dir),
            "--out",
            str(report),
        ],
    )
    selection = SimpleNamespace(
        runtime_url=lambda requested_url, _base: requested_url,
        audit_served_dist=lambda _path, _url: ["wrong mount"],
    )
    monkeypatch.setattr(module, "load_selection_module", lambda: selection)

    def unexpected_launch(*_args, **_kwargs):
        raise AssertionError("Chrome must not launch after preflight failure")

    monkeypatch.setattr(module.subprocess, "run", unexpected_launch)
    monkeypatch.setattr(module, "GameBrowser", unexpected_launch)

    # Act / Assert
    with pytest.raises(RuntimeError, match="client-dist preflight failed"):
        module.main()
    assert not work_dir.exists()
    assert not report.exists()
