from __future__ import annotations

import hashlib
import importlib.util
import sys
import unittest
from pathlib import Path


TOOLS_ROOT = Path(__file__).resolve().parents[1]
SPEC = importlib.util.spec_from_file_location(
    "check_item_icon_http", TOOLS_ROOT / "check_item_icon_http.py"
)
assert SPEC is not None and SPEC.loader is not None
CHECKER = importlib.util.module_from_spec(SPEC)
sys.modules[SPEC.name] = CHECKER
SPEC.loader.exec_module(CHECKER)


class ItemIconHttpTests(unittest.TestCase):
    def test_derives_asset_endpoint_from_encoded_runtime_url(self) -> None:
        # Arrange
        sample = (
            "https://game.example/xlqy/asset/item-visual%2F0a42d55536c4df40?cache=one"
        )

        # Act
        endpoint = CHECKER.asset_endpoint_from_sample(sample)

        # Assert
        self.assertEqual(endpoint, "https://game.example/xlqy/asset")

    def test_derives_static_assets_mount_from_runtime_icon_url(self) -> None:
        # Arrange
        sample = "https://cdn.example/game/assets/items/0a42d55536c4df40.png?v=1"

        # Act
        mount = CHECKER.static_assets_base_from_sample(sample)

        # Assert
        self.assertEqual(mount, "https://cdn.example/game/assets")

    def test_static_sample_without_assets_mount_is_rejected(self) -> None:
        # Arrange
        sample = "https://cdn.example/game/items/0a42d55536c4df40.png"

        # Act / Assert
        with self.assertRaises(ValueError):
            CHECKER.static_assets_base_from_sample(sample)

    def test_static_file_audit_fetches_each_manifest_png_path(self) -> None:
        # Arrange
        payloads = {"items/one.png": b"one", "items/two.png": b"two"}
        manifest = {
            "entries": [
                {
                    "id": f"item-visual/{path[6:-4]}",
                    "png": path,
                    "png_sha256": hashlib.sha256(body).hexdigest(),
                }
                for path, body in payloads.items()
            ]
        }
        requested: list[str] = []

        def fetcher(url: str, _timeout: float) -> tuple[str, bytes]:
            requested.append(url)
            return "image/png", payloads[url.split("/assets/", 1)[1]]

        # Act
        report = CHECKER.audit_http(
            manifest, "https://cdn.example/assets", fetcher=fetcher, static_files=True
        )

        # Assert
        self.assertTrue(report["passed"])
        self.assertEqual(
            sorted(requested),
            [
                "https://cdn.example/assets/items/one.png",
                "https://cdn.example/assets/items/two.png",
            ],
        )

    def test_static_file_audit_rejects_a_path_outside_items(self) -> None:
        # Arrange
        manifest = {
            "entries": [
                {
                    "id": "item-visual/one",
                    "png": "../secret.png",
                    "png_sha256": hashlib.sha256(b"one").hexdigest(),
                }
            ]
        }

        # Act / Assert
        with self.assertRaises(ValueError):
            CHECKER.audit_http(
                manifest,
                "https://cdn.example/assets",
                fetcher=lambda _url, _timeout: ("image/png", b"one"),
                static_files=True,
            )

    def test_full_http_audit_checks_content_type_and_body_digest(self) -> None:
        # Arrange
        payloads = {
            "item-visual/one": b"one",
            "item-visual/two": b"two",
        }
        manifest = {
            "entries": [
                {"id": asset_id, "png_sha256": hashlib.sha256(body).hexdigest()}
                for asset_id, body in payloads.items()
            ]
        }

        def fetcher(url: str, _timeout: float) -> tuple[str, bytes]:
            asset_id = url.rsplit("/", 1)[1].replace("%2F", "/")
            return "image/png", payloads[asset_id]

        # Act
        report = CHECKER.audit_http(
            manifest, "https://game.example/asset", fetcher=fetcher
        )

        # Assert
        self.assertTrue(report["passed"])
        self.assertEqual(report["checked_count"], 2)
        self.assertEqual(report["passed_count"], 2)

    def test_coordinated_wrong_http_body_is_reported(self) -> None:
        # Arrange
        expected = b"right"
        manifest = {
            "entries": [
                {
                    "id": "item-visual/one",
                    "png_sha256": hashlib.sha256(expected).hexdigest(),
                }
            ]
        }

        # Act
        report = CHECKER.audit_http(
            manifest,
            "https://game.example/asset",
            fetcher=lambda _url, _timeout: ("image/png", b"wrong"),
        )

        # Assert
        self.assertFalse(report["passed"])
        self.assertEqual(report["failure_counts"], {"http_png_sha256": 1})

    def test_transient_transport_failure_is_retried(self) -> None:
        # Arrange
        payload = b"eventually available"
        manifest = {
            "entries": [
                {
                    "id": "item-visual/one",
                    "png_sha256": hashlib.sha256(payload).hexdigest(),
                }
            ]
        }
        calls = 0

        def fetcher(_url: str, _timeout: float) -> tuple[str, bytes]:
            nonlocal calls
            calls += 1
            if calls == 1:
                raise OSError("temporary DNS failure")
            return "image/png", payload

        # Act
        report = CHECKER.audit_http(
            manifest,
            "https://game.example/asset",
            attempts=2,
            fetcher=fetcher,
        )

        # Assert
        self.assertTrue(report["passed"])
        self.assertEqual(calls, 2)

    def test_persistent_transport_failure_is_reported_after_attempt_limit(self) -> None:
        # Arrange
        manifest = {
            "entries": [
                {
                    "id": "item-visual/one",
                    "png_sha256": hashlib.sha256(b"missing").hexdigest(),
                }
            ]
        }
        calls = 0

        def fetcher(_url: str, _timeout: float) -> tuple[str, bytes]:
            nonlocal calls
            calls += 1
            raise OSError("still unavailable")

        # Act
        report = CHECKER.audit_http(
            manifest,
            "https://game.example/asset",
            attempts=2,
            fetcher=fetcher,
        )

        # Assert
        self.assertFalse(report["passed"])
        self.assertEqual(report["failure_counts"], {"http_fetch": 1})
        self.assertEqual(calls, 2)


if __name__ == "__main__":
    unittest.main()
