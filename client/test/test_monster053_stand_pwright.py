"""AAA offline identity gates for the source-backed Monster053 browser check."""

from __future__ import annotations

import hashlib
import importlib.util
import json
from pathlib import Path

import pytest


PACKAGE = Path(
    "/tmp/xlqy-test-artifacts/"
    "enemy-monster053-stand-v2-progress-complete-package-20261010g"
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
    script = Path(__file__).with_name("monster053-stand-pwright.py")
    spec = importlib.util.spec_from_file_location("monster053_stand_pwright", script)
    assert spec is not None and spec.loader is not None
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module.load_harness()


@requires_package
def test_source_identity_matches_nine_packaged_consumers():
    # Arrange
    module = load_module()
    package = json.loads((PACKAGE / "package.json").read_text(encoding="utf-8"))

    # Act
    target = package["targets"][0]

    # Assert
    assert module.ASSET_FAMILY == "monster"
    assert module.ANIMAL_ID == "053"
    assert package["logical_source"] == "/npc/怪物/053站立.img"
    assert package["source_sha256"] == module.SOURCE_IMAGE_SHA256
    assert target["runtime_path"] == module.ATLAS_RELATIVE
    assert target["sha256"] == module.PACKAGE_ATLAS_SHA256
    assert {row["visual"] for row in target["consumers"]} == set(
        module.SOURCE_CHR_CONSUMERS
    )
    assert len(target["consumers"]) == 9
    assert all(row["canonical_identity_proven"] for row in target["consumers"])


@requires_package
def test_packaged_atlas_bytes_match_the_runtime_gate():
    # Arrange
    module = load_module()
    atlas = PACKAGE / "atlas-0.png"

    # Act
    with atlas.open("rb") as source:
        digest = hashlib.file_digest(source, "sha256").hexdigest()

    # Assert
    assert digest == module.PACKAGE_ATLAS_SHA256


def test_manifest_preserves_monster_specific_anchor():
    # Arrange
    module = load_module()
    manifest = json.loads(module.SOURCE_MANIFEST.read_text(encoding="utf-8"))
    templates = json.loads(module.SOURCE_TEMPLATES.read_text(encoding="utf-8"))

    # Act
    module.assert_source_manifest(manifest)

    # Assert
    module.assert_source_template(templates)
    assert module.FRAME_CENTER_Y == 165
    assert module.preview_command() == "previewactor npc-template/npc-list/邪战将"


@pytest.mark.parametrize("name", CONSUMER_NAMES)
def test_each_original_consumer_is_a_real_previewable_enemy(name: str):
    # Arrange
    module = load_module()
    templates = json.loads(module.SOURCE_TEMPLATES.read_text(encoding="utf-8"))

    # Act
    selected = module.select_runtime_consumer(templates, name)

    # Assert
    assert selected[0] == name
    assert selected[1] == f"npc-template/npc-list/{name}"
    assert selected[2] in module.SOURCE_CHR_CONSUMERS
