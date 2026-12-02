from __future__ import annotations

import copy
import hashlib
import importlib.util
import json
import os
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock


GAME_ROOT = Path(__file__).resolve().parents[2]
REPOSITORY_ROOT = GAME_ROOT.parent
TOOLS_ROOT = GAME_ROOT / "tools"
CATALOGUE_PATH = REPOSITORY_ROOT / "xlqy3/data/items/catalogue.json"
SOURCE_LOCK_PATH = TOOLS_ROOT / "item-icon-source-lock.json"
MANIFEST_PATH = TOOLS_ROOT / "item-icon-mapping.json"
REGISTRY_PATH = GAME_ROOT / "assets/asset-registry.json"
ASSET_DIR = GAME_ROOT / "assets/items"


def load_module(name: str, path: Path):
    spec = importlib.util.spec_from_file_location(name, path)
    assert spec is not None and spec.loader is not None
    module = importlib.util.module_from_spec(spec)
    sys.modules[name] = module
    spec.loader.exec_module(module)
    return module


sys.path.insert(0, str(TOOLS_ROOT))
CHECKER = load_module(
    "check_item_icon_mapping", TOOLS_ROOT / "check_item_icon_mapping.py"
)
GENERATOR = load_module(
    "rebuild_item_icon_mapping", TOOLS_ROOT / "rebuild_item_icon_mapping.py"
)


class ItemIconMappingTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls) -> None:
        if not CATALOGUE_PATH.is_file():
            message = "xlqy3/data/items/catalogue.json must be checked out for item-icon tests"
            # The public checkout has no sibling xlqy3/; the release gate
            # (XLQY_REQUIRE_PRIVATE_INPUTS=1) runs with it and fails without it.
            if os.environ.get("XLQY_REQUIRE_PRIVATE_INPUTS") == "1":
                raise RuntimeError(message)
            raise unittest.SkipTest(message)
        cls.catalogue_bytes = CATALOGUE_PATH.read_bytes()
        cls.source_lock_bytes = SOURCE_LOCK_PATH.read_bytes()
        cls.catalogue = CHECKER.strict_json_loads(
            cls.catalogue_bytes.decode("utf-8"), "catalogue"
        )
        cls.source_lock = CHECKER.strict_json_loads(
            cls.source_lock_bytes.decode("utf-8"), "source lock"
        )
        cls.manifest = CHECKER.strict_json_loads(
            MANIFEST_PATH.read_text(encoding="utf-8"), "manifest"
        )
        cls.registry = CHECKER.load_registry_declaration(REGISTRY_PATH)

    def audit(
        self,
        asset_dir: Path = ASSET_DIR,
        *,
        catalogue: dict | None = None,
        source_lock: dict | None = None,
        manifest: dict | None = None,
        registry: dict | None = None,
    ) -> dict:
        selected_catalogue = catalogue or self.catalogue
        selected_lock = source_lock or self.source_lock
        catalogue_sha256 = (
            hashlib.sha256(self.catalogue_bytes).hexdigest()
            if selected_catalogue is self.catalogue
            else hashlib.sha256(
                json.dumps(selected_catalogue, ensure_ascii=False).encode("utf-8")
            ).hexdigest()
        )
        source_lock_sha256 = (
            hashlib.sha256(self.source_lock_bytes).hexdigest()
            if selected_lock is self.source_lock
            else hashlib.sha256(
                json.dumps(selected_lock, ensure_ascii=False).encode("utf-8")
            ).hexdigest()
        )
        return CHECKER.audit_mapping(
            selected_catalogue,
            catalogue_sha256,
            selected_lock,
            source_lock_sha256,
            manifest or self.manifest,
            registry or self.registry,
            asset_dir,
        )

    def test_every_catalogue_visual_is_resolved_or_explicitly_missing(self) -> None:
        # Arrange
        expected_counts = {
            "catalogue_visual_count": 1154,
            "resolved_count": 1145,
            "missing_count": 9,
            "archive_entry_count": 2460,
            "output_png_count": 1145,
            "registry_item_count": 1145,
        }

        # Act
        report = self.audit()

        # Assert
        self.assertTrue(report["passed"], report["failures"][:10])
        self.assertEqual(
            {field: report[field] for field in expected_counts},
            expected_counts,
        )
        self.assertEqual(report["failure_counts"], {})

    def test_missing_visuals_do_not_hide_extension_normalization_aliases(self) -> None:
        # Arrange
        resolved_bases = {
            visual["normalized_image_base"]
            for visual in self.catalogue["visual_assets"]
            if visual["states"][1]["status"] == "resolved"
        }

        # Act
        disguised_aliases = [
            visual["normalized_image_base"]
            for visual in self.catalogue["visual_assets"]
            if visual["states"][1]["status"] == "missing"
            and visual["normalized_image_base"].casefold().endswith(".img")
            and visual["normalized_image_base"][:-4].casefold() in resolved_bases
        ]

        # Assert
        self.assertEqual(disguised_aliases, [])

    def test_audit_rejects_missing_extension_alias_of_resolved_visual(self) -> None:
        # Arrange
        resolved_base = "/item/材料/珍珠/荧光珍珠"
        missing_base = f"{resolved_base}.img"
        catalogue = {
            "visual_assets": [
                {
                    "id": CHECKER.stable_visual_id(resolved_base),
                    "normalized_image_base": resolved_base,
                    "states": [
                        {},
                        {
                            "status": "resolved",
                            "virtual_path": f"{resolved_base}_2.img",
                        },
                    ],
                },
                {
                    "id": CHECKER.stable_visual_id(missing_base),
                    "normalized_image_base": missing_base,
                    "states": [
                        {},
                        {
                            "status": "missing",
                            "virtual_path": f"{missing_base}_2.img",
                        },
                    ],
                },
            ]
        }
        failures: list[dict[str, str]] = []

        # Act
        CHECKER.catalogue_contract(catalogue, failures)

        # Assert
        self.assertEqual(
            [failure["code"] for failure in failures],
            ["catalogue_extension_alias"],
        )

    def test_archive_file_id_reconstructs_original_backslash_path(self) -> None:
        # Arrange
        virtual_path = "/item/任务/古卷_2.img"

        # Act
        file_id = CHECKER.archive_file_id(virtual_path)

        # Assert
        self.assertEqual(file_id, 0x130643D7)

    def test_visual_id_is_stable_from_normalized_image_base(self) -> None:
        # Arrange
        normalized_image_base = "/item/任务/古卷"

        # Act
        visual_id = CHECKER.stable_visual_id(normalized_image_base)

        # Assert
        self.assertEqual(visual_id, "item-visual/0a42d55536c4df40")

    def test_a_single_tampered_png_fails_the_full_set_audit(self) -> None:
        # Arrange
        with tempfile.TemporaryDirectory() as temporary:
            asset_dir = Path(temporary)
            for source in ASSET_DIR.glob("*.png"):
                (asset_dir / source.name).hardlink_to(source)
            target = asset_dir / "0a42d55536c4df40.png"
            target.unlink()
            target.write_bytes((ASSET_DIR / target.name).read_bytes() + b"tampered")

            # Act
            report = self.audit(asset_dir)

        # Assert
        self.assertFalse(report["passed"])
        self.assertEqual(report["failure_counts"], {"png_sha256": 1})

    def test_coordinated_png_and_manifest_swap_still_fails_source_lock(self) -> None:
        # Arrange
        manifest = copy.deepcopy(self.manifest)
        first = manifest["entries"][0]
        second = next(
            entry
            for entry in manifest["entries"][1:]
            if (entry["width"], entry["height"]) == (first["width"], first["height"])
            and entry["source_pixel_sha256"] != first["source_pixel_sha256"]
        )
        with tempfile.TemporaryDirectory() as temporary:
            asset_dir = Path(temporary)
            for source in ASSET_DIR.glob("*.png"):
                (asset_dir / source.name).hardlink_to(source)
            first_path = asset_dir / Path(first["png"]).name
            second_path = asset_dir / Path(second["png"]).name
            first_bytes = first_path.read_bytes()
            second_bytes = second_path.read_bytes()
            first_path.unlink()
            second_path.unlink()
            first_path.write_bytes(second_bytes)
            second_path.write_bytes(first_bytes)
            first["png_sha256"] = hashlib.sha256(second_bytes).hexdigest()
            second["png_sha256"] = hashlib.sha256(first_bytes).hexdigest()

            # Act
            report = self.audit(asset_dir, manifest=manifest)

        # Assert
        self.assertFalse(report["passed"])
        self.assertEqual(report["failure_counts"], {"png_source_pixels": 2})

    def test_registry_drift_fails_the_full_set_audit(self) -> None:
        # Arrange
        registry = dict(self.registry)
        visual_id = self.manifest["entries"][0]["id"]
        registry[visual_id] = "items/not-the-icon.png"

        # Act
        report = self.audit(registry=registry)

        # Assert
        self.assertFalse(report["passed"])
        self.assertEqual(report["failure_counts"], {"registry_item_mapping": 1})

    def test_duplicate_catalogue_visual_id_is_rejected(self) -> None:
        # Arrange
        catalogue = copy.deepcopy(self.catalogue)
        catalogue["visual_assets"].append(copy.deepcopy(catalogue["visual_assets"][0]))

        # Act
        report = self.audit(catalogue=catalogue)

        # Assert
        self.assertFalse(report["passed"])
        self.assertIn("duplicate_catalogue_id", report["failure_counts"])

    def test_duplicate_json_object_key_is_rejected(self) -> None:
        # Arrange
        raw = '{"item-visual/example":"a.png","item-visual/example":"b.png"}'

        # Act / Assert
        with self.assertRaisesRegex(ValueError, "duplicate JSON key"):
            CHECKER.strict_json_loads(raw, "registry")

    def test_atomic_publish_restores_previous_bundle_on_manifest_failure(self) -> None:
        # Arrange
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            output = root / "items"
            output.mkdir()
            (output / "old.png").write_bytes(b"old asset")
            manifest = root / "manifest.json"
            manifest.write_bytes(b"old manifest")
            staged_assets = root / "staged-items"
            staged_assets.mkdir()
            (staged_assets / "new.png").write_bytes(b"new asset")
            staged_manifest = root / "staged-manifest.json"
            staged_manifest.write_bytes(b"new manifest")
            real_replace = GENERATOR.os.replace
            injected = False

            def fail_manifest_once(source, destination):
                nonlocal injected
                if (
                    not injected
                    and Path(source) == staged_manifest
                    and Path(destination) == manifest
                ):
                    injected = True
                    raise OSError("injected manifest publish failure")
                return real_replace(source, destination)

            # Act
            with mock.patch.object(GENERATOR.os, "replace", fail_manifest_once):
                with self.assertRaisesRegex(OSError, "injected manifest"):
                    GENERATOR.publish_bundle(
                        staged_assets, staged_manifest, output, manifest
                    )

            # Assert
            self.assertEqual((output / "old.png").read_bytes(), b"old asset")
            self.assertFalse((output / "new.png").exists())
            self.assertEqual(manifest.read_bytes(), b"old manifest")
            self.assertEqual(list(root.glob(".*.backup-*")), [])

    def test_atomic_publish_restores_all_three_artifacts_on_lock_failure(self) -> None:
        # Arrange
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            output = root / "items"
            output.mkdir()
            (output / "old.png").write_bytes(b"old asset")
            manifest = root / "manifest.json"
            manifest.write_bytes(b"old manifest")
            source_lock = root / "source-lock.json"
            source_lock.write_bytes(b"old lock")
            staged_assets = root / "staged-items"
            staged_assets.mkdir()
            (staged_assets / "new.png").write_bytes(b"new asset")
            staged_manifest = root / "staged-manifest.json"
            staged_manifest.write_bytes(b"new manifest")
            staged_source_lock = root / "staged-source-lock.json"
            staged_source_lock.write_bytes(b"new lock")
            real_replace = GENERATOR.os.replace
            injected = False

            def fail_lock_once(source, destination):
                nonlocal injected
                if (
                    not injected
                    and Path(source) == staged_source_lock
                    and Path(destination) == source_lock
                ):
                    injected = True
                    raise OSError("injected source-lock publish failure")
                return real_replace(source, destination)

            # Act
            with mock.patch.object(GENERATOR.os, "replace", fail_lock_once):
                with self.assertRaisesRegex(OSError, "injected source-lock"):
                    GENERATOR.publish_bundle(
                        staged_assets,
                        staged_manifest,
                        output,
                        manifest,
                        staged_source_lock,
                        source_lock,
                    )

            # Assert
            self.assertEqual((output / "old.png").read_bytes(), b"old asset")
            self.assertFalse((output / "new.png").exists())
            self.assertEqual(manifest.read_bytes(), b"old manifest")
            self.assertEqual(source_lock.read_bytes(), b"old lock")
            self.assertEqual(list(root.glob(".*.backup-*")), [])


if __name__ == "__main__":
    unittest.main()
