"""AAA contracts for the live-check rules of deploy_web_pages.py (no network)."""

from __future__ import annotations

import sys
from pathlib import Path

import pytest

GAME = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(GAME / "dist/deploy"))  # xlqy_pages_deploy, as on the deploy host
sys.path.insert(0, str(Path(__file__).parent))

import deploy_web_pages as deploy  # noqa: E402

NAMED = "assets/content-index-0123456789abcdef.bin"
ZONE_TTL = "max-age=14400"
IMMUTABLE = "public, max-age=31536000, immutable"


def tree_with_named_index(root: Path, meta: str = "content-index-0123456789abcdef.bin") -> Path:
    tree = root / "tree"
    (tree / "assets/packs").mkdir(parents=True)
    (tree / "index.html").write_text(
        f'<meta name="xlqy-content-index" content="{meta}">', encoding="utf-8"
    )
    (tree / "assets/content-index.bin").write_bytes(b"i")
    (tree / NAMED).write_bytes(b"i")
    (tree / "assets/packs/00.xpk").write_bytes(b"p")
    (tree / "service-worker.js").write_text("k", encoding="utf-8")
    return tree


@pytest.mark.parametrize(
    "rel",
    ["assets/content-index.bin", "service-worker.js"],
)
def test_the_zone_ttl_on_a_fixed_url_file_is_not_a_failure(rel: str) -> None:
    # Arrange
    cache = ZONE_TTL

    # Act
    problems = deploy.cache_problems(rel, cache)

    # Assert
    assert problems == []


@pytest.mark.parametrize(
    "rel, cache, wanted",
    [
        ("index.html", ZONE_TTL, "want no-cache"),
        (NAMED, ZONE_TTL, "want immutable"),
        ("assets/packs/0123.xpk", "no-cache", "want immutable"),
        ("xlqy-bevy-0123456789abcdef.js", ZONE_TTL, "want immutable"),
        ("service-worker.js", IMMUTABLE, "must not be immutable"),
    ],
)
def test_stale_able_answers_fail(rel: str, cache: str, wanted: str) -> None:
    # Arrange / Act
    problems = deploy.cache_problems(rel, cache)

    # Assert
    assert len(problems) == 1 and wanted in problems[0]


@pytest.mark.parametrize(
    "rel, cache",
    [("index.html", "no-cache"), (NAMED, IMMUTABLE), ("assets/index/ab.xwis", IMMUTABLE)],
)
def test_fresh_answers_pass(rel: str, cache: str) -> None:
    # Arrange / Act
    problems = deploy.cache_problems(rel, cache)

    # Assert
    assert problems == []


def test_new_only_always_checks_the_page_and_the_index_it_names(tmp_path: Path) -> None:
    # Arrange
    tree = tree_with_named_index(tmp_path)
    previous = {
        rel: (deploy.pages.file_sha256(str(tree / rel)),)
        for rel in deploy.pages.tree_files(str(tree))
    }

    # Act
    files = deploy.files_to_check("new", str(tree), previous)

    # Assert
    assert files == sorted(["index.html", "assets/content-index.bin", "service-worker.js", NAMED])


def test_a_page_naming_a_missing_index_is_rejected(tmp_path: Path) -> None:
    # Arrange
    tree = tree_with_named_index(tmp_path, meta="content-index-ffffffffffffffff.bin")

    # Act / Assert
    with pytest.raises(deploy.pages.DeployError, match="bad content index"):
        deploy.page_index(str(tree))


def test_a_companion_page_without_the_meta_names_no_index(tmp_path: Path) -> None:
    # Arrange
    tree = tmp_path / "dist"
    tree.mkdir()
    (tree / "index.html").write_text("<!doctype html>", encoding="utf-8")

    # Act
    named = deploy.page_index(str(tree))

    # Assert
    assert named is None


def test_godot_pck_cache_rules_and_new_only_plan(tmp_path: Path) -> None:
    # Arrange
    named_pck = "godot/main-0123456789abcdef.pck"
    tree = tree_with_named_index(tmp_path)
    (tree / "godot").mkdir(parents=True)
    (tree / "godot/main.pck").write_bytes(b"GDPC")
    (tree / named_pck).write_bytes(b"GDPC")
    (tree / "index.html").write_text(
        '<meta name="xlqy-content-index" content="content-index-0123456789abcdef.bin">\n'
        f'<meta name="xlqy-godot-pck" content="{named_pck} 4 {"0" * 64}">',
        encoding="utf-8",
    )
    previous = {
        rel: (deploy.pages.file_sha256(str(tree / rel)),)
        for rel in deploy.pages.tree_files(str(tree))
    }

    # Act
    files = deploy.files_to_check("new", str(tree), previous)

    # Assert
    assert deploy.cache_problems(named_pck, IMMUTABLE) == []
    assert deploy.cache_problems(named_pck, ZONE_TTL) == [f"Cache-Control {ZONE_TTL!r} (want immutable)"]
    assert deploy.cache_problems("godot/main.pck", ZONE_TTL) == []
    assert named_pck in files and "godot/main.pck" in files
