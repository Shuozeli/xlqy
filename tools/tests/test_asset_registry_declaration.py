import json
import sys
import subprocess
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from asset_registry_declaration import decode, migrate


class RegistryDeclarationTests(unittest.TestCase):
    def test_cli_install_preserves_source_backup_and_mapping(self):
        with tempfile.TemporaryDirectory() as directory:
            # Arrange
            root = Path(directory)
            source, output = root / "registry", root / "converted"
            original = b'{"id":"items/one.png"}'
            source.write_bytes(original)
            # Act
            result = subprocess.run([sys.executable, str(Path(__file__).resolve().parents[1] / "asset_registry_declaration.py"),
                                     str(source), "--output", str(output), "--install"], capture_output=True, text=True)
            # Assert
            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertEqual(decode(source.read_text()), {"id": "items/one.png"})
            self.assertEqual(source.read_bytes(), output.read_bytes())
            self.assertEqual(root.joinpath("converted.source").read_bytes(), original)
            self.assertTrue(json.loads(result.stdout)["mapping_unchanged"])

    def test_cli_existing_output_cannot_overwrite_the_source(self):
        with tempfile.TemporaryDirectory() as directory:
            # Arrange
            root = Path(directory)
            source, output = root / "registry", root / "converted"
            original = b'{"id":"items/one.png"}'
            source.write_bytes(original)
            output.write_text("keep this receipt")
            # Act
            result = subprocess.run([sys.executable, str(Path(__file__).resolve().parents[1] / "asset_registry_declaration.py"),
                                     str(source), "--output", str(output), "--install"], capture_output=True)
            # Assert
            self.assertNotEqual(result.returncode, 0)
            self.assertEqual(source.read_bytes(), original)
            self.assertEqual(output.read_text(), "keep this receipt")

    def test_cli_symlink_input_cannot_replace_another_registry(self):
        with tempfile.TemporaryDirectory() as directory:
            # Arrange
            root = Path(directory)
            target, source, output = root / "target", root / "link", root / "converted"
            original = b'{"id":"items/one.png"}'
            target.write_bytes(original)
            source.symlink_to(target)
            # Act
            result = subprocess.run([sys.executable, str(Path(__file__).resolve().parents[1] / "asset_registry_declaration.py"),
                                     str(source), "--output", str(output), "--install"], capture_output=True)
            # Assert
            self.assertNotEqual(result.returncode, 0)
            self.assertTrue(source.is_symlink())
            self.assertEqual(target.read_bytes(), original)

    def test_migration_preserves_every_id_and_path(self):
        # Arrange
        entries = {"id-a": "items/甲.png", "id-b": "enemies/乙.png"}
        # Act
        migrated = migrate(json.dumps(entries))
        # Assert
        self.assertEqual(decode(migrated), entries)

    def test_unversioned_runtime_input_is_rejected(self):
        # Arrange / Act / Assert
        with self.assertRaisesRegex(ValueError, "envelope"):
            decode('{"id":"items/one.png"}')

    def test_invalid_envelope_fields_are_rejected(self):
        base = {"format": "xlqy-asset-registry", "schema_version": 1, "entries": {"id": "one.png"}}
        for key, value in [("format", "other"), ("schema_version", 0), ("schema_version", 2),
                           ("schema_version", True), ("schema_version", 1.0), ("entries", {}),
                           ("extra", 1), ("entries", {"id": 1})]:
            with self.subTest(key=key, value=value):
                # Arrange
                invalid = {**base, key: value}
                # Act / Assert
                with self.assertRaises(ValueError):
                    decode(json.dumps(invalid))

    def test_missing_fields_are_rejected(self):
        base = {"format": "xlqy-asset-registry", "schema_version": 1, "entries": {"id": "one.png"}}
        for key in base:
            # Arrange
            invalid = {k: v for k, v in base.items() if k != key}
            # Act / Assert
            with self.assertRaises(ValueError):
                decode(json.dumps(invalid))

    def test_duplicate_ids_and_fields_are_rejected(self):
        for raw in ['{"id":"one.png","id":"two.png"}',
                    '{"format":"xlqy-asset-registry","format":"xlqy-asset-registry","schema_version":1,"entries":{"id":"one.png"}}',
                    '{"format":"xlqy-asset-registry","schema_version":1,"entries":{"id":"one.png","id":"two.png"}}']:
            # Arrange / Act / Assert
            with self.assertRaisesRegex(ValueError, "duplicate"):
                (decode if "schema_version" in raw else migrate)(raw)

    def test_migration_rejects_unsafe_paths_and_invalid_values(self):
        for value in [None, 1, "", "../escape.png", "/absolute.png", "a\\b.png", "a/./b.png"]:
            # Arrange
            invalid = json.dumps({"id": value})
            # Act / Assert
            with self.assertRaises(ValueError):
                migrate(invalid)

    def test_already_versioned_input_cannot_be_migrated_again(self):
        # Arrange
        already = migrate('{"id":"one.png"}')
        # Act / Assert
        with self.assertRaises(ValueError):
            migrate(already)


if __name__ == "__main__":
    unittest.main()
