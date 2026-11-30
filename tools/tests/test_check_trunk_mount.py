import io
import sys
import tempfile
import unittest
from email.message import Message
from pathlib import Path
from urllib.error import HTTPError

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

from check_trunk_mount import (
    STREAM_CHUNK_SIZE,
    audit_index,
    audit_served_dist,
)

ENTRY_URL = "https://game.example.test/preview/?asset-base=https%3A%2F%2Fassets.test"
SCRIPT_URL = "https://game.example.test/preview/game.js"
WASM_URL = "https://game.example.test/preview/game_bg.wasm"


class FakeResponse:
    def __init__(self, mime: str, content: bytes):
        self.status = 200
        self.headers = Message()
        self.headers["Content-Type"] = mime
        self.stream = io.BytesIO(content)
        self.read_sizes: list[int] = []

    def read(self, size: int) -> bytes:
        self.read_sizes.append(size)
        return self.stream.read(size)

    def __enter__(self):
        return self

    def __exit__(self, *_):
        return False


class FakeOpener:
    def __init__(self, responses: dict[str, FakeResponse]):
        self.responses = responses
        self.requests = []

    def __call__(self, request, *, timeout: int):
        self.requests.append((request, timeout))
        if request.full_url not in self.responses:
            raise HTTPError(request.full_url, 404, "Not Found", {}, None)
        return self.responses[request.full_url]


def write_live_fixture(directory: str) -> tuple[Path, dict[str, FakeResponse]]:
    dist = Path(directory)
    index = (
        b"<script type='module'>import init from '/preview/game.js';"
        b"await init({module_or_path:'/preview/game_bg.wasm'});</script>"
    )
    script = b"export default function init() {}"
    wasm = b"\0asm" + b"w" * (STREAM_CHUNK_SIZE + 11)
    (dist / "index.html").write_bytes(index)
    (dist / "game.js").write_bytes(script)
    (dist / "game_bg.wasm").write_bytes(wasm)
    return dist, {
        ENTRY_URL: FakeResponse("text/html; charset=utf-8", index),
        SCRIPT_URL: FakeResponse("text/javascript", script),
        WASM_URL: FakeResponse("application/wasm", wasm),
    }


class TrunkMountTests(unittest.TestCase):
    def test_served_dist_preflight_accepts_exact_index_js_and_streamed_wasm(self):
        with tempfile.TemporaryDirectory() as directory:
            # Arrange
            dist, responses = write_live_fixture(directory)
            opener = FakeOpener(responses)

            # Act
            errors = audit_served_dist(dist, ENTRY_URL, opener=opener)

            # Assert
            self.assertEqual(errors, [])
            self.assertEqual(len(opener.requests), 3)
            self.assertEqual(
                opener.requests[0][0].get_header("Accept-encoding"), "identity"
            )
            self.assertTrue(
                all(
                    0 < size <= STREAM_CHUNK_SIZE
                    for size in responses[WASM_URL].read_sizes
                )
            )

    def test_served_dist_preflight_rejects_wrong_dist_at_same_route(self):
        with tempfile.TemporaryDirectory() as directory:
            # Arrange
            dist, responses = write_live_fixture(directory)
            responses[ENTRY_URL] = FakeResponse("text/html", b"different index")
            opener = FakeOpener(responses)

            # Act
            errors = audit_served_dist(dist, ENTRY_URL, opener=opener)

            # Assert
            self.assertEqual(len(errors), 1)
            self.assertIn("served index bytes differ", errors[0])
            self.assertEqual(len(opener.requests), 1)

    def test_served_dist_preflight_rejects_spa_html_for_javascript(self):
        with tempfile.TemporaryDirectory() as directory:
            # Arrange
            dist, responses = write_live_fixture(directory)
            responses[SCRIPT_URL] = FakeResponse(
                "text/html", responses[ENTRY_URL].stream.getvalue()
            )

            # Act
            errors = audit_served_dist(dist, ENTRY_URL, opener=FakeOpener(responses))

            # Assert
            self.assertEqual(errors, [f"asset has wrong MIME text/html: {SCRIPT_URL}"])

    def test_served_dist_preflight_rejects_same_size_stale_wasm(self):
        with tempfile.TemporaryDirectory() as directory:
            # Arrange
            dist, responses = write_live_fixture(directory)
            wasm = responses[WASM_URL].stream.getvalue()
            responses[WASM_URL] = FakeResponse("application/wasm", wasm[:-1] + b"x")

            # Act
            errors = audit_served_dist(dist, ENTRY_URL, opener=FakeOpener(responses))

            # Assert
            self.assertEqual(len(errors), 1)
            self.assertIn("served asset bytes differ", errors[0])
            self.assertIn("game_bg.wasm", errors[0])

    def test_served_dist_preflight_rejects_missing_wasm_request(self):
        with tempfile.TemporaryDirectory() as directory:
            # Arrange
            dist, responses = write_live_fixture(directory)
            del responses[WASM_URL]

            # Act
            errors = audit_served_dist(dist, ENTRY_URL, opener=FakeOpener(responses))

            # Assert
            self.assertEqual(len(errors), 1)
            self.assertIn("asset request failed", errors[0])
            self.assertIn("HTTP Error 404", errors[0])

    def test_served_dist_preflight_allows_separately_mounted_runtime_images(self):
        with tempfile.TemporaryDirectory() as directory:
            # Arrange: serve-lib may register /preview/assets from another root.
            dist, responses = write_live_fixture(directory)
            index = (
                (dist / "index.html")
                .read_bytes()
                .replace(
                    b"</script>",
                    b"new URL('.', window.location.href);</script>",
                )
            )
            (dist / "index.html").write_bytes(index)
            responses[ENTRY_URL] = FakeResponse("text/html", index)

            # Act
            errors = audit_served_dist(dist, ENTRY_URL, opener=FakeOpener(responses))

            # Assert
            self.assertEqual(errors, [])

    def test_matching_mount_and_files_pass(self):
        with tempfile.TemporaryDirectory() as directory:
            # Arrange
            dist = Path(directory)
            (dist / "game.js").write_text("js")
            (dist / "game_bg.wasm").write_bytes(b"wasm")
            (dist / "index.html").write_text(
                "<script type='module'>import init from '/preview/game.js';"
                "await init({module_or_path:'/preview/game_bg.wasm'});</script>"
            )

            # Act
            errors = audit_index(dist, "/preview/")

            # Assert
            self.assertEqual(errors, [])

    def test_stale_mount_fails_before_browser_loading(self):
        with tempfile.TemporaryDirectory() as directory:
            # Arrange
            dist = Path(directory)
            (dist / "game.js").write_text("js")
            (dist / "index.html").write_text(
                "<script type='module'>import init from '/old/game.js';</script>"
            )

            # Act
            errors = audit_index(dist, "/new/")

            # Assert
            self.assertEqual(
                errors,
                ["asset URL escapes mount /new/: /old/game.js"],
            )

    def test_missing_referenced_file_fails(self):
        with tempfile.TemporaryDirectory() as directory:
            # Arrange
            dist = Path(directory)
            (dist / "index.html").write_text(
                "<link rel='preload' href='/preview/missing_bg.wasm'>"
            )

            # Act
            errors = audit_index(dist, "/preview/")

            # Assert
            self.assertEqual(
                errors,
                ["asset URL has no dist file: /preview/missing_bg.wasm"],
            )

    def test_self_scoped_asset_base_without_runtime_assets_fails(self):
        with tempfile.TemporaryDirectory() as directory:
            # Arrange
            dist = Path(directory)
            (dist / "game.js").write_text("js")
            (dist / "index.html").write_text(
                "<script type='module'>import init from '/preview/game.js';"
                "document.querySelector('meta[name=\"xlqy-asset-base\"]').content = "
                "new URL('.', window.location.href).href;</script>"
            )

            # Act
            errors = audit_index(dist, "/preview/")

            # Assert
            self.assertEqual(
                errors,
                [
                    (
                        "self-scoped asset base has no runtime asset: "
                        "assets/ui/cursors/move_f000.png"
                    ),
                    (
                        "self-scoped asset base has no runtime asset: "
                        "assets/ui/game-hud/main-panel_f000.png"
                    ),
                ],
            )

    def test_self_scoped_asset_base_with_runtime_assets_passes(self):
        with tempfile.TemporaryDirectory() as directory:
            # Arrange
            dist = Path(directory)
            (dist / "game.js").write_text("js")
            (dist / "index.html").write_text(
                "<script type='module'>import init from '/preview/game.js';"
                "document.querySelector('meta[name=\"xlqy-asset-base\"]').content = "
                "new URL('.', window.location.href).href;</script>"
            )
            cursor = dist / "assets/ui/cursors/move_f000.png"
            hud = dist / "assets/ui/game-hud/main-panel_f000.png"
            cursor.parent.mkdir(parents=True)
            hud.parent.mkdir(parents=True)
            cursor.write_bytes(b"png")
            hud.write_bytes(b"png")

            # Act
            errors = audit_index(dist, "/preview/")

            # Assert
            self.assertEqual(errors, [])

    def test_remote_asset_base_does_not_require_local_runtime_assets(self):
        with tempfile.TemporaryDirectory() as directory:
            # Arrange
            dist = Path(directory)
            (dist / "game.js").write_text("js")
            (dist / "index.html").write_text(
                "<meta name='xlqy-asset-base' content='https://assets.example.test'>"
                "<script type='module'>import init from '/preview/game.js';</script>"
            )

            # Act
            errors = audit_index(dist, "/preview/")

            # Assert
            self.assertEqual(errors, [])


if __name__ == "__main__":
    unittest.main()
