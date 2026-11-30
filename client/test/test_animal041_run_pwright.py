"""AAA preflight checks for the canonical red butterfly running E2E."""

from __future__ import annotations

import copy
import importlib.util
import json
import sys
from pathlib import Path
from types import SimpleNamespace

import pytest


def load_module():
    script = Path(__file__).with_name("animal041-run-pwright.py")
    spec = importlib.util.spec_from_file_location("animal041_run_pwright", script)
    assert spec is not None and spec.loader is not None
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def running_consumer(module, selection, *, query: str | None = None) -> dict:
    if query is None:
        query = "asset-revision=3&fw=320&fh=240&cols=10&rows=8&d=7&f=9"
    return {
        "id": selection.NPC001_TARGET_ID,
        "name": selection.ANIMAL041_NAME,
        "chr_file": "/Char/地图/华东/杭州城/红蝴蝶.chr",
        "source_hp": 10,
        "has_sprite": True,
        "rendered_as": "sprite",
        "render_intent": {
            "action": "跑步",
            "requested_url": (
                "https://game.example.test:15023/sprite/"
                + Path(module.ATLAS_RELATIVE).stem
                + "?"
                + query
            ),
        },
    }


def test_canonical_preview_command_leaves_action_and_frame_to_server():
    # Arrange
    module = load_module()
    selection = module.load_selection_module()

    # Act
    command = module.preview_command(selection)

    # Assert
    assert command == "previewpetcombat npc-template/npc-list/红蝴蝶"


def test_source_manifest_covers_both_chr_consumers_and_80ms_running():
    # Arrange
    module = load_module()
    manifest = json.loads(module.SOURCE_MANIFEST.read_text(encoding="utf-8"))

    # Act
    module.assert_source_manifest(manifest)

    # Assert
    for chr_path in (module.ANIMAL_CHR, module.CANONICAL_CHR):
        assert manifest["visuals"][chr_path]["actions"]["跑步"]["frame_ms"] == 80


@pytest.mark.parametrize(
    ("chr_path", "field", "wrong"),
    [
        ("/Char/动物/041.chr", "sheet", "/static/enemies/sheets/wrong.png"),
        ("/char/地图/华东/杭州城/红蝴蝶.chr", "frame_ms", 160),
        ("/char/地图/华东/杭州城/红蝴蝶.chr", "frames_per_direction", 9),
        ("/Char/动物/041.chr", "image_ref", "\\Npc\\动物\\040行走.Img"),
    ],
)
def test_source_manifest_rejects_wrong_consumer_or_timing(chr_path, field, wrong):
    # Arrange
    module = load_module()
    manifest = copy.deepcopy(
        json.loads(module.SOURCE_MANIFEST.read_text(encoding="utf-8"))
    )
    manifest["visuals"][chr_path]["actions"]["跑步"][field] = wrong

    # Act / Assert
    with pytest.raises(AssertionError):
        module.assert_source_manifest(manifest)


def test_runtime_url_accepts_separate_static_and_game_server_ports():
    # Arrange
    module = load_module()
    configured_url = (
        "https://game.example.test:9391/preview/?debug-simulation=1&server-port=15023"
    )

    # Act
    game_server_port = module.validate_runtime_url(configured_url)

    # Assert
    assert game_server_port == 15023


def test_running_consumer_accepts_source_geometry_and_all_direction_bounds():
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


@pytest.mark.parametrize(
    ("mutation", "value"),
    [
        ("chr_file", "/char/地图/华东/杭州城/蓝蝴蝶.chr"),
        ("render_intent.action", "站立"),
        ("render_intent.requested_url", "https://game.example.test:15023/sprite/wrong"),
        ("source_hp", 0),
    ],
)
def test_running_consumer_rejects_wrong_identity_or_action(mutation, value):
    # Arrange
    module = load_module()
    selection = module.load_selection_module()
    consumer = running_consumer(module, selection)
    if mutation.startswith("render_intent."):
        consumer["render_intent"][mutation.removeprefix("render_intent.")] = value
    else:
        consumer[mutation] = value

    # Act / Assert
    with pytest.raises(AssertionError):
        module.assert_running_consumer(consumer, selection, server_port=15023)


@pytest.mark.parametrize(
    "query",
    [
        "asset-revision=1&fw=320&fh=240&cols=10&rows=8&d=0&f=0",
        "asset-revision=3&fw=240&fh=240&cols=10&rows=8&d=0&f=0",
        "asset-revision=3&fw=320&fh=240&cols=10&rows=8&d=8&f=0",
        "asset-revision=3&fw=320&fh=240&cols=10&rows=8&d=0&f=10",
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
    stale = {**observation, "sha256": "0" * 64}
    with pytest.raises(AssertionError):
        module.assert_atlas_response(stale, dynamic=True)
    with pytest.raises(AssertionError):
        module.assert_atlas_response(stale, dynamic=False)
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
    monkeypatch.setattr(
        sys,
        "argv",
        [
            "animal041-run-pwright.py",
            "--url",
            "https://game.example.test:9391/preview/?debug-simulation=1&server-port=15023",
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
        (
            dist,
            "https://game.example.test:9391/preview/?debug-simulation=1&server-port=15023",
        )
    ]
    assert not work_dir.exists()
    assert not report.exists()
