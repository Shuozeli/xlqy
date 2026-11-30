"""Focused real-Chrome gate for source-backed Animal057 standing atlas."""

from __future__ import annotations

import importlib.util
from pathlib import Path


def load_harness():
    path = Path(__file__).with_name("animal056-stand-pwright.py")
    spec = importlib.util.spec_from_file_location("animal_stand_pwright", path)
    if spec is None or spec.loader is None:
        raise RuntimeError(f"cannot load {path}")
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    module.ANIMAL_ID = "057"
    module.ATLAS_RELATIVE = "enemies/sheets/cf52f7620f94026f002b.png"
    module.ATLAS_SHA256 = "8c99b3105586116a23243018363453fc0a4f1729bb30841998ea5000808dd48d"
    # Original reviewed V2 package bytes; the shipped atlas was palette-recompressed on 2026-11-15.
    module.PACKAGE_ATLAS_SHA256 = "cf7f10f58ab14aa7f27f4b57c280d65b94eeee9df8e409ba87c102c750106beb"
    module.SOURCE_IMAGE = "\\Npc\\动物\\057站立.Img"
    module.SOURCE_IMAGE_SHA256 = "da67cf39dcffa83cf50e2e2b1930c0fe6e0286bdca0bd84df2f814815b21bae9"
    module.SOURCE_CHR_CONSUMERS = (
        "/char/地图/华东/太湖/火蟾精.chr",
        "/char/地图/华东/太湖/诅咒火蟾精.chr",
        "/Char/地图/华中/洞庭湖/巨蛙水妖.chr",
        "/Char/地图/华中/洞庭湖/火蟾妖.chr",
    )
    module.CANONICAL_CHR = module.SOURCE_CHR_CONSUMERS[0]
    module.CANONICAL_NAME = "火蟾精"
    module.CANONICAL_TEMPLATE = "npc-template/npc-list/火蟾精"
    return module


if __name__ == "__main__":
    load_harness().main()
