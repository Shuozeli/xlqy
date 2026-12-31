"""Assemble a trial package of the native desktop client.

    uv run tools/native/package.py --platform macos|windows \
        --client <xlqy-bevy binary> --server <server binary> --out <dir> \
        [--content <dir with data/ and assets/>] [--version <text>]

Layout, the same as the Electron packages (desktop/electron/package.js):

    <out>/XLQY-native.app                macOS
        Contents/MacOS/XLQY, Contents/Resources/bin/server
    <out>/XLQY-native/XLQY-native.exe    Windows
        resources/bin/server.exe

With --content the game's data/ and assets/ go inside (a double click
plays); without it start the game with `--xlqy-content <dir>`. The package is
unsigned except for macOS' ad-hoc signature. Nothing here is released.
"""

import argparse
import pathlib
import plistlib
import shutil
import subprocess
import sys

REPO = pathlib.Path(__file__).resolve().parents[2]
NAME = "XLQY-native"


def info_plist(version: str) -> dict:
    return {
        "CFBundleName": NAME,
        "CFBundleDisplayName": NAME,
        "CFBundleIdentifier": "com.xlqy.native-trial",
        "CFBundleExecutable": "XLQY",
        "CFBundleIconFile": "icon.icns",
        "CFBundlePackageType": "APPL",
        "CFBundleShortVersionString": version,
        "CFBundleVersion": version,
        "LSMinimumSystemVersion": "11.0",
        "LSApplicationCategoryType": "public.app-category.role-playing-games",
        "NSHighResolutionCapable": True,
    }


def copy_tree(source: pathlib.Path, target: pathlib.Path) -> None:
    """A copy-on-write clone where the file system has one, else a copy."""
    if sys.platform == "darwin":
        subprocess.run(["cp", "-cRL", str(source), str(target)], check=True)
    else:
        shutil.copytree(source, target)


def assemble(options: argparse.Namespace) -> pathlib.Path:
    """Create the package and return its top directory."""
    macos = options.platform == "macos"
    top = options.out / (f"{NAME}.app" if macos else NAME)
    if top.exists():
        raise SystemExit(f"already exists: {top}")
    if macos:
        program = top / "Contents/MacOS/XLQY"
        resources = top / "Contents/Resources"
    else:
        program = top / f"{NAME}.exe"
        resources = top / "resources"
    program.parent.mkdir(parents=True)
    (resources / "bin").mkdir(parents=True)
    shutil.copy2(options.client, program)
    server = resources / "bin" / ("server" if macos else "server.exe")
    shutil.copy2(options.server, server)
    program.chmod(0o755)
    server.chmod(0o755)
    if options.content:
        for part in ("data", "assets"):
            copy_tree((options.content / part).resolve(), resources / part)
    if macos:
        icon = REPO / "app-icon/out/macos/icon.icns"  # tools/app_icon/README.md
        if not icon.is_file():
            icon = REPO / "launcher/crates/xlqy-launcher/icons/icon.icns"
        shutil.copy2(icon, resources / "icon.icns")
        with (top / "Contents/Info.plist").open("wb") as out:
            plistlib.dump(info_plist(options.version), out)
    return top


def sign(bundle: pathlib.Path) -> None:
    for action in (["--force", "--deep", "--sign", "-"], ["--verify", "--deep", "--strict"]):
        subprocess.run(["codesign", *action, str(bundle)], check=True)


def arguments(argv: list[str]) -> argparse.Namespace:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--platform", required=True, choices=["macos", "windows"])
    for name in ("client", "server", "out"):
        parser.add_argument(f"--{name}", required=True, type=pathlib.Path)
    parser.add_argument("--content", type=pathlib.Path)
    parser.add_argument("--version", default="0.0.0")
    return parser.parse_args(argv)


def main() -> None:
    options = arguments(sys.argv[1:])
    top = assemble(options)
    if options.platform == "macos" and sys.platform == "darwin":
        sign(top)
    print(top)


if __name__ == "__main__":
    main()
