"""AAA offline gates for source-backed Monster053 natural-attack Chrome E2E."""

from __future__ import annotations

import copy
import hashlib
import importlib.util
import json
import shutil
import subprocess
import sys
from pathlib import Path

import pytest


PACKAGE = Path(
    "/tmp/xlqy-test-artifacts/"
    "enemy-monster053-attack-v2-progress-complete-package-20261010h"
)
# The v2 regeneration packages under /tmp are transient build artifacts; the
# repository ships the original atlas since 8714c2c69. Their provenance gates
# run only when the package is still present locally.
requires_package = pytest.mark.skipif(
    not PACKAGE.is_dir(), reason=f"regeneration package {PACKAGE} is not present"
)
CONSUMER_NAMES = (
    "罗刹鬼",
    "凶尸",
    "凶鬼",
    "巨熊怪",
    "巨爪熊怪",
    "大力狼魔",
    "凶鬼屠魔",
    "邪战将",
    "冥金熊",
)


def load_module():
    script = Path(__file__).with_name("monster053-attack-pwright.py")
    spec = importlib.util.spec_from_file_location("monster053_attack_pwright", script)
    assert spec is not None and spec.loader is not None
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def attack_consumer(harness, selection, *, query: str | None = None) -> dict:
    if query is None:
        query = "asset-revision=3&fw=640&fh=480&cols=10&rows=8&d=7&f=9"
    sheet_id = Path(harness.ATLAS_RELATIVE).stem
    return {
        "id": selection.NPC001_TARGET_ID,
        "name": harness.CANONICAL_NAME,
        "chr_file": harness.CANONICAL_CHR,
        "source_hp": 1200000,
        "has_sprite": True,
        "rendered_as": "sprite",
        "world_x": 17004,
        "world_y": 11728,
        "screen_x": -50,
        "screen_y": 0,
        "texture_url": f"game.example.test:15023/sheet/{sheet_id}?asset-revision=3",
        "render_intent": {
            "action": "攻击",
            "world_position": [17004, 11728],
            "requested_url": (
                f"https://game.example.test:15023/sprite/{sheet_id}?{query}"
            ),
        },
    }


def evaluate_condition(harness, consumer: dict) -> bool:
    if shutil.which("node") is None:
        pytest.skip("Node.js unavailable for JavaScript predicate smoke test")
    script = (
        "const t=JSON.parse(process.argv[2]);"
        "const match=new Function('t','return ('+process.argv[1]+')');"
        "process.stdout.write(String(match(t)));"
    )
    result = subprocess.run(
        ["node", "-e", script, harness.attack_condition(), json.dumps(consumer)],
        check=True,
        capture_output=True,
        text=True,
    )
    return result.stdout == "true"


@requires_package
def test_package_proves_all_nine_chr_identities_and_exact_atlas_hash():
    # Arrange
    module = load_module()
    harness = module.load_harness()
    package = json.loads((PACKAGE / "package.json").read_text(encoding="utf-8"))
    target = package["targets"][0]

    # Act
    with (PACKAGE / "atlas-0.png").open("rb") as source:
        packaged_digest = hashlib.file_digest(source, "sha256").hexdigest()

    # Assert
    assert package["logical_source"] == "/npc/怪物/053攻击.img"
    assert package["source_sha256"] == harness.SOURCE_IMAGE_SHA256
    assert package["version"] == "v2"
    assert package["frame_count"] == 80
    assert package["selected_directions"] == list(range(8))
    assert package["original_directions"] == []
    assert target["runtime_path"] == harness.ATLAS_RELATIVE
    assert target["sha256"] == harness.PACKAGE_ATLAS_SHA256 == packaged_digest
    assert len(target["consumers"]) == 9
    assert {row["visual"] for row in target["consumers"]} == set(
        module.SOURCE_CHR_CONSUMERS
    )
    assert all(row["canonical_identity_proven"] for row in target["consumers"])


def test_installed_atlas_and_all_manifest_entries_match_selected_source():
    # Arrange
    module = load_module()
    harness = module.load_harness()
    manifest = json.loads(harness.SOURCE_MANIFEST.read_text(encoding="utf-8"))

    # Act
    harness.assert_source_manifest(manifest)
    module.assert_local_selected_atlas(harness, harness.SOURCE_MANIFEST)

    # Assert
    assert harness.FRAME_WIDTH == 640
    assert harness.FRAME_HEIGHT == 480
    assert (harness.FRAME_CENTER_X, harness.FRAME_CENTER_Y) == (318, 285)
    assert len(module.SOURCE_CHR_CONSUMERS) == 9


@pytest.mark.parametrize("name", CONSUMER_NAMES)
def test_each_consumer_uses_original_active_enemy_ai_without_forced_animation(name):
    # Arrange
    module = load_module()
    harness = module.load_harness()
    templates = json.loads(module.SOURCE_TEMPLATES.read_text(encoding="utf-8"))

    # Act
    selected = module.select_runtime_consumer(templates, name)
    harness.CANONICAL_NAME, harness.CANONICAL_TEMPLATE, harness.CANONICAL_CHR = selected
    command = harness.preview_command()

    # Assert
    assert selected[1] == f"npc-template/npc-list/{name}"
    assert selected[2] in module.SOURCE_CHR_CONSUMERS
    assert command == f"previewpetcombat npc-template/npc-list/{name}"
    assert all(token not in command for token in ("action=", "direction=", "frame=", "/sprite/"))


@pytest.mark.parametrize("mutation", ("unknown", "unbacked", "passive", "friendly", "duplicate"))
def test_selection_rejects_non_source_active_identity(mutation):
    # Arrange
    module = load_module()
    templates = json.loads(module.SOURCE_TEMPLATES.read_text(encoding="utf-8"))
    candidate = next(template for template in templates if template["name"] == "邪战将")
    selected = [copy.deepcopy(candidate)]
    name = "邪战将"
    if mutation == "unknown":
        name = "不存在的怪"
    elif mutation == "unbacked":
        selected[0]["chr_file"] = "/char/怪物/999.chr"
    elif mutation == "passive":
        selected[0]["source_action"] = 1
    elif mutation == "friendly":
        selected[0]["entity_kind"] = "FriendlyNpc"
    elif mutation == "duplicate":
        selected.append(copy.deepcopy(candidate))

    # Act / Assert
    with pytest.raises(ValueError):
        module.select_runtime_consumer(selected, name)


@pytest.mark.parametrize(
    ("mutation", "expected"),
    [
        ("none", True),
        ("standing_action", False),
        ("standing_texture", False),
        ("unloaded", False),
        ("dead", False),
        ("offscreen", False),
        ("interpolated_offscreen", False),
    ],
)
def test_js_observer_requires_living_loaded_visible_attack(mutation, expected):
    # Arrange
    module = load_module()
    harness = module.load_harness()
    selection = harness.load_selection_module()
    consumer = attack_consumer(harness, selection)
    if mutation == "standing_action":
        consumer["render_intent"]["action"] = "站立"
    elif mutation == "standing_texture":
        consumer["texture_url"] = "game.example.test:15023/sheet/36e16b0e43ac129f8a0d?asset-revision=3"
    elif mutation == "unloaded":
        consumer["rendered_as"] = "loading"
    elif mutation == "dead":
        consumer["source_hp"] = 0
    elif mutation == "offscreen":
        consumer["screen_x"] = 500
    elif mutation == "interpolated_offscreen":
        consumer["render_intent"]["world_position"] = [17504, 11728]

    # Act
    matched = evaluate_condition(harness, consumer)

    # Assert
    assert matched is expected


def test_attack_assertions_reject_wrong_geometry_texture_and_identity():
    # Arrange
    module = load_module()
    harness = module.load_harness()
    selection = harness.load_selection_module()
    consumer = attack_consumer(harness, selection)

    # Act
    requested = harness.assert_attack_consumer(consumer, selection, server_port=15023)
    visible = harness.assert_visible_attack_consumer(consumer)

    # Assert
    assert requested.endswith("&d=7&f=9")
    assert visible["visible_frame_fraction"] == 1.0
    for mutation in ("wrong_geometry", "wrong_texture", "wrong_identity"):
        wrong = copy.deepcopy(consumer)
        if mutation == "wrong_geometry":
            wrong["render_intent"]["requested_url"] = requested.replace("fw=640", "fw=320")
        elif mutation == "wrong_texture":
            wrong["texture_url"] = wrong["texture_url"].replace("/sheet/", "/sprite/")
        else:
            wrong["chr_file"] = "/char/怪物/999.chr"
        with pytest.raises(AssertionError):
            harness.assert_attack_consumer(wrong, selection, server_port=15023)


def test_static_dynamic_and_scene_gates_fail_closed():
    # Arrange
    module = load_module()
    harness = module.load_harness()
    atlas = {
        "status": 200,
        "content_type": "image/png",
        "cache_control": "no-cache",
        "sha256": harness.ATLAS_SHA256,
    }
    render = {
        "player": {"sprite_drawn": True},
        "map": {"ready": True},
        "actor_count": 2,
        "actors": {"loaded": 2, "loading": 0, "not_loaded": 0, "failed": 0},
    }

    # Act
    harness.assert_atlas_response(atlas, dynamic=True)
    harness.assert_atlas_response(atlas, dynamic=False)
    harness.assert_render_ready(render)

    # Assert
    with pytest.raises(AssertionError):
        harness.assert_atlas_response({**atlas, "sha256": "0" * 64}, dynamic=False)
    with pytest.raises(AssertionError):
        harness.assert_atlas_response({**atlas, "cache_control": "public"}, dynamic=True)
    with pytest.raises(AssertionError):
        harness.assert_render_ready(
            {**render, "actors": {**render["actors"], "loaded": 1, "not_loaded": 1}}
        )
    with pytest.raises(AssertionError):
        harness.assert_render_ready({**render, "player": {"sprite_drawn": False}})
    with pytest.raises(AssertionError):
        harness.assert_render_ready({**render, "map": {"ready": False}})


def test_mismatched_server_and_asset_ports_fail_before_chrome(monkeypatch, tmp_path):
    # Arrange
    module = load_module()
    work_dir = tmp_path / "unused-browser-state"
    report = tmp_path / "unused-report.json"
    monkeypatch.setattr(
        sys,
        "argv",
        [
            "monster053-attack-pwright.py",
            "--url",
            "https://game.example.test:9391/preview/?debug-simulation=1&server-port=15023",
            "--asset-base",
            "https://assets.example.test:9391",
            "--client-dist",
            str(tmp_path / "dist"),
            "--work-dir",
            str(work_dir),
            "--out",
            str(report),
        ],
    )

    # Act / Assert
    with pytest.raises(ValueError, match="server-port must match"):
        module.main()
    assert not work_dir.exists()
    assert not report.exists()
