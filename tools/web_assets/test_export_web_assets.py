"""AAA contracts for the web asset export and its content index.

The tiny tree below also produces the cross-language fixture that the Rust
decoder test reads (``content_index/fixture-v1.xwix``): regenerate it with
``python3 test_export_web_assets.py --write-fixture`` only when the format
version changes.
"""

from __future__ import annotations

import struct
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))

import pytest  # noqa: E402

import export_web_assets  # noqa: E402
from export_web_assets import (  # noqa: E402
    INDEX_NAME,
    MAGIC,
    SINGLE,
    AssetFile,
    blake128,
    check_limits,
    directories,
    encode_index,
    export,
    export_packed,
    fnv1a64,
    pack_digest,
    pack_plan,
    pack_unit,
    plan_packs,
    scan,
)

FIXTURE_DIR = Path(__file__).resolve().parents[2] / "client/src/platform/package_assets/content_index"
FIXTURE = FIXTURE_DIR / "fixture-v1.xwix"
# The packed (v2) fixture: root index, both shards and the one pack under
# fixed names, decoded by the Rust (content_index/tests.rs) and Node
# (desktop/electron/remote_assets.test.js) readers.
FIXTURE_V2 = FIXTURE_DIR / "fixture-v2"


def fixture_tree(root: Path) -> Path:
    assets = root / "assets"
    for relative, content in {
        "tiles/杭州城/0001_f000.png": b"tile-1",
        "tiles/杭州城/0002_f000.png": b"tile-22",
        "maps/67aa247b.fbs": b"map",
        "ui/manifest.json": b"{}",
        "asset-registry.bin": b"root",
        "ui/.DS_Store": b"x",
    }.items():
        path = assets / relative
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(content)
    return assets


def test_json_hidden_and_root_files_are_not_exported(tmp_path: Path) -> None:
    # Arrange
    assets = fixture_tree(tmp_path)

    # Act
    export(assets, tmp_path / "out", copy=True)

    # Assert
    exported = sorted(
        path.relative_to(tmp_path / "out/assets").as_posix()
        for path in (tmp_path / "out/assets").rglob("*")
        if path.is_file()
    )
    assert exported == [
        INDEX_NAME,
        "maps/67aa247b.fbs",
        "tiles/杭州城/0001_f000.png",
        "tiles/杭州城/0002_f000.png",
    ]


def test_index_header_totals_and_checksum(tmp_path: Path) -> None:
    # Arrange
    entries = directories(scan(fixture_tree(tmp_path)))

    # Act
    index = encode_index(entries)

    # Assert
    version, count, files, size = struct.unpack("<IIIQ", index[8:28])
    assert index[:8] == MAGIC
    assert (version, count, files, size) == (1, 2, 3, 16)
    assert struct.unpack("<Q", index[44:52])[0] == fnv1a64(index[52:])


def test_directories_are_sorted_by_utf8_bytes(tmp_path: Path) -> None:
    # Arrange
    files = scan(fixture_tree(tmp_path))

    # Act
    entries = directories(files)

    # Assert
    assert [entry.path for entry in entries] == ["maps", "tiles/杭州城"]


def test_changing_one_file_changes_only_its_directory_digest(tmp_path: Path) -> None:
    # Arrange
    assets = fixture_tree(tmp_path)
    before = {entry.path: entry.digest for entry in directories(scan(assets))}
    (assets / "tiles/杭州城/0001_f000.png").write_bytes(b"tile-X")

    # Act
    after = {entry.path: entry.digest for entry in directories(scan(assets))}

    # Assert
    assert after["maps"] == before["maps"]
    assert after["tiles/杭州城"] != before["tiles/杭州城"]


def test_index_matches_the_rust_decoder_fixture(tmp_path: Path) -> None:
    # Arrange
    entries = directories(scan(fixture_tree(tmp_path)))

    # Act
    index = encode_index(entries)

    # Assert
    assert index == FIXTURE.read_bytes()


def test_pack_plan_keeps_large_files_standalone(tmp_path: Path) -> None:
    # Arrange
    files = scan(fixture_tree(tmp_path))

    # Act
    plan = pack_plan(files, target=8, standalone=7)

    # Assert: tile-22 (7 B) stands alone; tile-1 and map pack per directory.
    assert (plan["standalone_files"], plan["packed_blobs"]) == (1, 2)


def root_shards(root: bytes) -> dict[str, str]:
    """Directory -> shard hex of a v2 root index (test-side reader)."""
    (count,) = struct.unpack("<I", root[12:16])
    at, result = 52, {}
    for _ in range(count):
        (length,) = struct.unpack("<H", root[at : at + 2])
        path = root[at + 2 : at + 2 + length].decode()
        at += 2 + length + 28
        result[path] = root[at : at + 16].hex()
        at += 20
    assert at == len(root)
    return result


def shard_entries(shard: bytes) -> list[tuple[str, int, int, int, int]]:
    """(name, size, pack, offset, fnv) of every file of a shard."""
    count, packs = struct.unpack("<II", shard[12:20])
    body = shard[44 + 20 * packs :]
    entries = []
    for _ in range(count):
        (length,) = struct.unpack("<H", body[:2])
        name = body[2 : 2 + length].decode()
        size, checksum, pack, offset = struct.unpack("<IQII", body[2 + length : 22 + length])
        entries.append((name, size, pack, offset, checksum))
        body = body[22 + length :]
    assert not body
    return entries


def packed_fixture(root: Path) -> dict[str, bytes]:
    """The v2 export of the fixture tree under fixed fixture names."""
    export_packed(fixture_tree(root), root / "out", copy=True)
    assets = root / "out/assets"
    index = (assets / INDEX_NAME).read_bytes()
    shards = root_shards(index)
    (pack,) = (assets / "packs").iterdir()
    return {
        "root.xwix": index,
        "maps.xwis": (assets / f"index/{shards['maps']}.xwis").read_bytes(),
        "tiles.xwis": (assets / f"index/{shards['tiles/杭州城']}.xwis").read_bytes(),
        "tiles.xpk": pack.read_bytes(),
    }


def asset(relative: str, size: int = 10) -> AssetFile:
    return AssetFile(relative, size, b"\0" * 16)


def test_request_units_follow_the_client() -> None:
    # Arrange
    items = [
        asset("tiles/杭州城/0001_f000.png"),
        asset("tiles/杭州城/0015_f003.png"),
        asset("tiles/杭州城/0016_f000.png"),
        asset("skills/abcd_f000.png"),
        asset("skills/abcd_icon.png"),
        asset("skills/abcd.wav"),
        asset("img/华东/槐树/001_f003.png"),
        asset("img/华东/槐树/002_f000.png"),
        asset("ui/character-creation/heroes/mage-female_action_f001.png"),
        asset("npcs/sheets/a.png"),
        asset("ui/session/big.png", 512 * 1024),
    ]

    # Act
    units = [pack_unit(item) for item in items]

    # Assert
    assert units == [
        "tiles/杭州城#t0",
        "tiles/杭州城#t0",
        "tiles/杭州城#t1",
        "skills#sabcd",
        "skills#sabcd",
        None,  # audio is streamed by URL
        "img/华东/槐树#s001",  # one image's animation frames
        "img/华东/槐树#s002",  # its sibling variant is another unit
        "ui/character-creation/heroes#smage-female_action",
        None,  # actor sheets are single
        None,  # >= 512 KiB stays single
    ]


def test_large_units_split_into_parts() -> None:
    # Arrange
    items = [asset(f"img/a/anim_f{n:03}.png", 400 * 1024) for n in range(12)]

    # Act
    packs, singles = plan_packs(items)

    # Assert: 4.7 MiB > 4 MiB splits into ~2 MiB parts.
    assert [len(pack.members) for pack in packs["img/a"]] == [5, 5, 2]
    assert all(pack.size <= 2 * 1024 * 1024 for pack in packs["img/a"])
    assert not singles


def test_the_directions_of_an_enlarged_motion_share_a_pack() -> None:
    # Arrange
    sheets = [asset(f"hd/mounts/sheets/mount_a_{n}.webp", 100 * 1024) for n in range(8)]
    items = sheets + [
        asset("hd/player/mage-male/attack-1-clothes-002.webp", 100 * 1024),
        asset("mounts/sheets/mount_a_0.png", 100 * 1024),
        asset("bc/npcs/sheets/b_0.xbp", 600 * 1024),
    ]

    # Act
    packs, singles = plan_packs(items)

    # Assert
    assert [len(pack.members) for pack in packs["hd/mounts/sheets"]] == [8]
    assert sorted(item.relative for item in singles) == [
        "bc/npcs/sheets/b_0.xbp",
        "hd/player/mage-male/attack-1-clothes-002.webp",
        "mounts/sheets/mount_a_0.png",
    ]


def test_lone_small_images_share_bounded_packs_and_larger_ones_stay_single() -> None:
    # Arrange
    icons = [asset(f"items/{n:04}.png", 40 * 1024) for n in range(8)]
    items = icons + [asset("ui/x/big.png", 100 * 1024), asset("ui/y/only.png")]

    # Act
    packs, singles = plan_packs(items)

    # Assert: 8 x 40 KiB > 256 KiB -> two packs of at most 256 KiB.
    assert [len(pack.members) for pack in packs["items"]] == [6, 2]
    assert all(pack.size <= 256 * 1024 for pack in packs["items"])
    assert sorted(item.relative for item in singles) == ["ui/x/big.png", "ui/y/only.png"]


def test_packed_export_layout_and_shard_offsets(tmp_path: Path) -> None:
    # Arrange
    assets = fixture_tree(tmp_path)

    # Act
    summary = export_packed(assets, tmp_path / "out", copy=True, report=tmp_path / "report.json")

    # Assert
    out = tmp_path / "out/assets"
    exported = sorted(p.relative_to(out).as_posix() for p in out.rglob("*") if p.is_file())
    (pack,) = [name for name in exported if name.startswith("packs/")]
    assert [name for name in exported if not name.startswith(("packs/", "index/"))] == [
        INDEX_NAME,
        "maps/67aa247b.fbs",
    ]
    data = (out / pack).read_bytes()
    assert data == b"tile-1tile-22"
    members = [AssetFile(f"tiles/杭州城/000{n}_f000.png", 0, b"") for n in (1, 2)]
    digest = pack_digest("tiles/杭州城", members, data)
    assert pack == f"packs/{digest.hex()}.xpk"
    assert (summary["packs"], summary["single_files"], summary["packed_files"]) == (1, 1, 2)
    root = (out / INDEX_NAME).read_bytes()
    assert struct.unpack("<I", root[8:12])[0] == 2
    shards = root_shards(root)
    assert sorted(shards) == ["maps", "tiles/杭州城"]
    for hex_digest in shards.values():
        shard = (out / f"index/{hex_digest}.xwis").read_bytes()
        assert blake128(shard).hex() == hex_digest
        assert struct.unpack("<Q", shard[36:44])[0] == fnv1a64(shard[44:])
    tiles = (out / f"index/{shards['tiles/杭州城']}.xwis").read_bytes()
    maps = (out / f"index/{shards['maps']}.xwis").read_bytes()
    assert tiles[44:60] == digest  # the shard names its pack
    assert shard_entries(tiles) == [
        ("0001_f000.png", 6, 0, 0, fnv1a64(b"tile-1")),
        ("0002_f000.png", 7, 0, 6, fnv1a64(b"tile-22")),
    ]
    assert shard_entries(maps) == [("67aa247b.fbs", 3, SINGLE, 0, fnv1a64(b"map"))]
    assert pack in (tmp_path / "report.json").read_text(encoding="utf-8")


def test_packed_export_matches_the_v2_fixture(tmp_path: Path) -> None:
    # Arrange / Act
    files = packed_fixture(tmp_path)

    # Assert
    for name, data in files.items():
        assert (FIXTURE_V2 / name).read_bytes() == data, name


def test_too_many_files_fail_the_export(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    # Arrange
    for n in range(5):
        (tmp_path / f"{n}.bin").write_bytes(b"x" * 8)
    monkeypatch.setattr(export_web_assets, "PAGES_FILE_LIMIT", 6)

    # Act / Assert
    with pytest.raises(SystemExit, match="exceed one Pages deployment"):
        check_limits(tmp_path, reserve=2)


def test_an_oversized_file_fails_the_export(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    # Arrange
    (tmp_path / "big.bin").write_bytes(b"x" * 8)
    monkeypatch.setattr(export_web_assets, "PAGES_FILE_BYTES", 7)

    # Act / Assert
    with pytest.raises(SystemExit, match="above 25 MiB"):
        check_limits(tmp_path, reserve=0)


def test_limits_accept_a_small_tree(tmp_path: Path) -> None:
    # Arrange
    (tmp_path / "a.bin").write_bytes(b"abc")

    # Act
    result = check_limits(tmp_path)

    # Assert
    assert result == (1, 3, 3)


if __name__ == "__main__" and "--write-fixture" in sys.argv:
    import tempfile

    with tempfile.TemporaryDirectory() as directory:
        data = encode_index(directories(scan(fixture_tree(Path(directory)))))
    FIXTURE.write_bytes(data)
    print(f"wrote {FIXTURE} ({len(data)} bytes)")
    with tempfile.TemporaryDirectory() as directory:
        FIXTURE_V2.mkdir(exist_ok=True)
        for name, data in packed_fixture(Path(directory)).items():
            (FIXTURE_V2 / name).write_bytes(data)
            print(f"wrote {FIXTURE_V2 / name} ({len(data)} bytes)")
