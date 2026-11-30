"""Focused real-Chrome gate for source-backed Monster053 standing atlas."""

from __future__ import annotations

import importlib.util
from pathlib import Path


def load_harness():
    path = Path(__file__).with_name("animal056-stand-pwright.py")
    spec = importlib.util.spec_from_file_location("source_stand_pwright", path)
    if spec is None or spec.loader is None:
        raise RuntimeError(f"cannot load {path}")
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    module.ANIMAL_ID = "053"
    module.ASSET_FAMILY = "monster"
    module.ATLAS_RELATIVE = "enemies/sheets/36e16b0e43ac129f8a0d.png"
    module.ATLAS_SHA256 = "9b1e2a0e1edb23025140fc7ce85961681d3623c0fd2802a9562a617267a4640f"
    # Original reviewed V2 package bytes; the shipped atlas was palette-recompressed on 2026-11-15.
    module.PACKAGE_ATLAS_SHA256 = "d5004a736dc40c0e661c62269a959859ee549cb7133f9183d52b97e2c277b9a5"
    module.SOURCE_IMAGE = "\\Npc\\怪物\\053站立.Img"
    module.SOURCE_IMAGE_SHA256 = "91652b353b5817618f4bc8b2ff164cccb64880e85519422e69cf305b73119feb"
    module.SOURCE_CHR_CONSUMERS = (
        "/Char/任务/关卡/罗刹鬼.chr",
        "/char/任务/凶尸.chr",
        "/Char/任务/凶鬼.chr",
        "/Char/任务/巨熊怪.chr",
        "/Char/地图/华中/巫山秘道/巨爪熊怪.chr",
        "/Char/地图/华中/桐柏山秘道/大力狼魔.chr",
        "/Char/地图/华中/衡山山洞/凶鬼屠魔.chr",
        "/Char/怪物/053.chr",
        "/char/活动/金2.chr",
    )
    module.CANONICAL_CHR = "/Char/怪物/053.chr"
    module.CANONICAL_NAME = "邪战将"
    module.CANONICAL_TEMPLATE = "npc-template/npc-list/邪战将"
    module.FRAME_CENTER_Y = 165
    return module


if __name__ == "__main__":
    load_harness().main()
