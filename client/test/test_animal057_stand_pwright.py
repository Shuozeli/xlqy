"""AAA offline identity gates for the source-backed Animal057 browser check."""

from __future__ import annotations

import hashlib
import importlib.util
import json
from pathlib import Path

import pytest


PACKAGE = Path(
    "/tmp/xlqy-test-artifacts/"
    "enemy-animal057-stand-v2-progress-complete-package-20261010f"
)
# The v2 regeneration packages under /tmp are transient build artifacts; the
# repository ships the original atlas since 8714c2c69. Their provenance gates
# run only when the package is still present locally.
requires_package = pytest.mark.skipif(
    not PACKAGE.is_dir(), reason=f"regeneration package {PACKAGE} is not present"
)


def load_module():
    script = Path(__file__).with_name("animal057-stand-pwright.py")
    spec = importlib.util.spec_from_file_location("animal057_stand_pwright", script)
    assert spec is not None and spec.loader is not None
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module.load_harness()


@requires_package
def test_standing_source_identity_matches_the_packaged_original():
    # Arrange
    module = load_module()
    package = json.loads((PACKAGE / "package.json").read_text(encoding="utf-8"))

    # Act
    target = package["targets"][0]

    # Assert
    assert module.ANIMAL_ID == "057"
    assert package["logical_source"] == "/npc/动物/057站立.img"
    assert package["source_sha256"] == module.SOURCE_IMAGE_SHA256
    assert target["runtime_path"] == module.ATLAS_RELATIVE
    assert target["sha256"] == module.PACKAGE_ATLAS_SHA256
    assert {row["visual"] for row in target["consumers"]} == set(
        module.SOURCE_CHR_CONSUMERS
    )
    assert all(row["canonical_identity_proven"] for row in target["consumers"])


@requires_package
def test_packaged_atlas_bytes_match_the_browser_gate():
    # Arrange
    module = load_module()
    atlas = PACKAGE / "atlas-0.png"

    # Act
    with atlas.open("rb") as source:
        digest = hashlib.file_digest(source, "sha256").hexdigest()

    # Assert
    assert digest == module.PACKAGE_ATLAS_SHA256


def test_current_manifest_and_template_prove_the_real_monster_identity():
    # Arrange
    module = load_module()
    manifest = json.loads(module.SOURCE_MANIFEST.read_text(encoding="utf-8"))
    templates = json.loads(module.SOURCE_TEMPLATES.read_text(encoding="utf-8"))

    # Act
    command = module.preview_command()

    # Assert
    module.assert_source_manifest(manifest)
    module.assert_source_template(templates)
    assert command == "previewactor npc-template/npc-list/火蟾精"
    assert "站立" in module.standing_condition()
    assert Path(module.ATLAS_RELATIVE).stem in module.standing_condition()


def test_runtime_url_requires_a_dedicated_debug_server():
    # Arrange
    module = load_module()
    url = "http://game.example.test:9391/?debug-simulation=1&server-port=14823"

    # Act
    port = module.validate_runtime_url(url)

    # Assert
    assert port == 14823


@pytest.mark.parametrize(
    "name",
    ["火蟾精", "诅咒火蟾精", "巨蛙水妖", "火蟾妖"],
)
def test_each_source_consumer_has_a_real_previewable_enemy(name: str):
    # Arrange
    module = load_module()
    templates = json.loads(module.SOURCE_TEMPLATES.read_text(encoding="utf-8"))

    # Act
    selected = module.select_runtime_consumer(templates, name)

    # Assert
    assert selected[0] == name
    assert selected[1] == f"npc-template/npc-list/{name}"
    assert selected[2] in module.SOURCE_CHR_CONSUMERS


def test_preview_rejects_an_unproven_template():
    # Arrange
    module = load_module()
    templates = json.loads(module.SOURCE_TEMPLATES.read_text(encoding="utf-8"))

    # Act / Assert
    with pytest.raises(ValueError, match="source-proven enemy identity"):
        module.select_runtime_consumer(templates, "蓝毒蛙")
