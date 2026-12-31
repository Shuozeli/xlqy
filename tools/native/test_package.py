"""Run: uv run --with pytest python -m pytest tools/native"""

import pathlib
import plistlib
import sys

import pytest

sys.path.insert(0, str(pathlib.Path(__file__).parent))
import package  # noqa: E402


def options(tmp_path: pathlib.Path, platform: str):
    for name in ("client", "server"):
        (tmp_path / name).write_bytes(name.encode())
    for part in ("data", "assets"):
        (tmp_path / "content" / part).mkdir(parents=True)
        (tmp_path / "content" / part / "file").write_text(part)
    return package.arguments(
        [
            f"--platform={platform}",
            f"--client={tmp_path / 'client'}",
            f"--server={tmp_path / 'server'}",
            f"--content={tmp_path / 'content'}",
            f"--out={tmp_path / 'out'}",
            "--version=1.2.3",
        ]
    )


@pytest.mark.parametrize(
    ("platform", "program", "resources", "server"),
    [
        ("macos", "Contents/MacOS/XLQY", "Contents/Resources", "server"),
        ("windows", "XLQY-native.exe", "resources", "server.exe"),
    ],
)
def test_the_layout_is_where_the_game_looks_for_it(
    tmp_path, platform, program, resources, server
):
    # Arrange
    chosen = options(tmp_path, platform)

    # Act
    top = package.assemble(chosen)

    # Assert
    assert (top / program).read_bytes() == b"client"
    assert (top / resources / "bin" / server).read_bytes() == b"server"
    assert (top / resources / "assets/file").read_text() == "assets"
    assert (top / resources / "data/file").read_text() == "data"


def test_a_macos_bundle_names_its_program_and_version(tmp_path):
    # Arrange
    chosen = options(tmp_path, "macos")

    # Act
    top = package.assemble(chosen)

    # Assert
    plist = plistlib.loads((top / "Contents/Info.plist").read_bytes())
    assert plist["CFBundleExecutable"] == "XLQY"
    assert plist["CFBundleVersion"] == "1.2.3"


def test_an_existing_package_is_never_overwritten(tmp_path):
    # Arrange
    chosen = options(tmp_path, "windows")
    package.assemble(chosen)

    # Act / Assert
    with pytest.raises(SystemExit):
        package.assemble(chosen)
