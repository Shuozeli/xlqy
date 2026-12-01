"""Tests for the mobile icon tool (build_icons.py).

    uv run --with pytest python -m pytest tools/mobile_atlas/test_build_icons.py
"""
from __future__ import annotations

import json
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import build_icons  # noqa: E402

HEX_A = "00112233445566aa"
SOURCE = "source-" + "ab" * 32


def write_package(root: Path) -> None:
    (root / "items").mkdir(parents=True)
    (root / "skills").mkdir(parents=True)
    (root / "items" / f"{HEX_A}.png").write_bytes(b"item-png")
    (root / "items" / "not-an-icon.png").write_bytes(b"skip")
    (root / "skills" / f"{HEX_A}_icon.png").write_bytes(b"skill-png")
    (root / "skills" / f"{SOURCE}_icon.png").write_bytes(b"source-png")
    manifest = {
        "skills": [
            {"id": "儒家/冰系/001", "icon": {"url": f"/static/skills/{HEX_A}_icon.png"}},
            {"id": "释家/密宗/003", "icon": {"url": f"/static/skills/{SOURCE}_icon.png"}},
            {"id": "道家/雷系/009", "icon": {"frames": [{"url": "/static/skills/ffffffffffffffff_icon.png"}]}},
            {"id": "生活/挖矿", "icon": {"url": "/elsewhere/x.png"}},
        ]
    }
    (root / "skills" / "manifest.json").write_text(json.dumps(manifest, ensure_ascii=False), encoding="utf-8")


def test_skill_icon_name_accepts_both_package_forms_and_frames():
    # Arrange
    skills = [
        {"icon": {"url": f"/static/skills/{HEX_A}_icon.png"}},
        {"icon": {"url": f"/static/skills/{SOURCE}_icon.png"}},
        {"icon": {"frames": [{"url": f"/static/skills/{HEX_A}_icon.png"}]}},
        {"icon": {"url": "/static/skills/x_icon.png"}},
        {},
    ]

    # Act
    names = [build_icons.skill_icon_hex(s) for s in skills]

    # Assert
    assert names == [HEX_A, SOURCE, HEX_A, None, None]


def test_build_copies_icons_and_writes_only_present_skills(tmp_path):
    # Arrange
    assets = tmp_path / "assets"
    write_package(assets)
    out = tmp_path / "icons"
    ts = tmp_path / "skill_icons.ts"
    sys.argv = ["build_icons", "--assets", str(assets), "--out", str(out), "--ts", str(ts)]

    # Act
    code = build_icons.main()

    # Assert
    assert code == 0
    assert sorted(p.name for p in (out / "items").iterdir()) == [f"{HEX_A}.png"]
    assert sorted(p.name for p in (out / "skills").iterdir()) == sorted([f"{HEX_A}.png", f"{SOURCE}.png"])
    module = ts.read_text(encoding="utf-8")
    assert '["儒家/冰系/001", \'00112233445566aa\']' in module
    assert f'["释家/密宗/003", \'{SOURCE}\']' in module
    assert "道家/雷系/009" not in module, "an icon missing from the package is left out"
    assert "生活/挖矿" not in module


def test_build_fails_without_a_package(tmp_path):
    # Arrange
    sys.argv = ["build_icons", "--assets", str(tmp_path / "none"), "--out", str(tmp_path / "o"), "--ts", str(tmp_path / "t.ts")]

    # Act
    code = build_icons.main()

    # Assert
    assert code == 1
