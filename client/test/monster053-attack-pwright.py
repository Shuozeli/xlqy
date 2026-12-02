"""Real-Chrome gate for natural Monster053 attacks by all nine source CHR users.

The debug fixture selects a real source NPC template and its ordinary pet
target. It never injects an action, direction, frame, or sprite URL.
"""

from __future__ import annotations

import argparse
import hashlib
import importlib.util
import json
import subprocess
from pathlib import Path
from urllib.parse import urlsplit
from urllib.request import urlopen

from gameplay_browser import GameBrowser
from gameplay_browser.driver import DEFAULT_CDP_ENDPOINT, E2E_CHROME

SOURCE_TEMPLATES = Path(__file__).resolve().parents[2] / "data/monsters/templates.json"
SOURCE_CHR_CONSUMERS = (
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
DEFAULT_CONSUMER = "邪战将"


def load_harness():
    """Reuse the proven loaded-attack and viewport checks for Animal042."""
    path = Path(__file__).with_name("animal042-attack-pwright.py")
    spec = importlib.util.spec_from_file_location("source_attack_pwright", path)
    if spec is None or spec.loader is None:
        raise RuntimeError(f"cannot load {path}")
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    module.ATLAS_RELATIVE = "enemies/sheets/ae40f4a5622b8cb49870.png"
    module.ATLAS_SHA256 = "8ccc7be4318d8955df4967369dd39132d5acecd8d14e83ad00beaa6c25d89c14"
    # Original reviewed V2 package bytes; the shipped atlas was palette-recompressed on 2026-11-15.
    module.PACKAGE_ATLAS_SHA256 = "01f0284ea4a5a1dc2edd71017a37d078e69e07d15f7738249d02f665f8b3f61f"
    module.SOURCE_IMAGE = "\\Npc\\怪物\\053攻击.Img"
    module.SOURCE_IMAGE_SHA256 = "06ae8cdc8ab7a3d80c7ad0254d9a2ae0e353ca21dfeca93a19dc66b0c79bd275"
    module.SOURCE_CHR_CONSUMERS = SOURCE_CHR_CONSUMERS
    module.CANONICAL_NAME = DEFAULT_CONSUMER
    module.CANONICAL_TEMPLATE = "npc-template/npc-list/邪战将"
    module.CANONICAL_CHR = "/Char/怪物/053.chr"
    module.FRAME_WIDTH = 640
    module.FRAME_HEIGHT = 480
    module.FRAME_CENTER_X = 318
    module.FRAME_CENTER_Y = 285
    return module


def select_runtime_consumer(templates: list[dict], name: str) -> tuple[str, str, str]:
    """Reject aliases or debug-only actors without a proven NPC-list CHR."""
    matches = [template for template in templates if template.get("name") == name]
    if len(matches) != 1:
        raise ValueError(f"expected one source NPC-list template named {name!r}")
    template = matches[0]
    chr_file = template.get("chr_file")
    if (
        template.get("entity_kind") != "Enemy"
        or template.get("npc_list_backed") is not True
        or template.get("source_action") != 2
        or template.get("interaction") != "ActiveAttack"
        or not isinstance(chr_file, str)
        or chr_file.casefold()
        not in {consumer.casefold() for consumer in SOURCE_CHR_CONSUMERS}
    ):
        raise ValueError(f"consumer lacks source-proven active enemy identity: {name!r}")
    return name, template["template_id"], chr_file


def assert_local_selected_atlas(harness, manifest_path: Path) -> None:
    atlas = manifest_path.parents[1] / harness.ATLAS_RELATIVE
    with atlas.open("rb") as source:
        digest = hashlib.file_digest(source, "sha256").hexdigest()
    assert digest in {harness.ATLAS_SHA256, harness.PACKAGE_ATLAS_SHA256}, (atlas, digest)


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--url", required=True)
    parser.add_argument("--asset-base", required=True)
    parser.add_argument("--client-dist", type=Path, required=True)
    parser.add_argument("--asset-manifest", type=Path)
    parser.add_argument("--consumer-name", default=DEFAULT_CONSUMER)
    parser.add_argument("--cdp", default=DEFAULT_CDP_ENDPOINT)
    parser.add_argument("--work-dir", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    args = parser.parse_args()

    assert not args.work_dir.exists(), "task-specific Pwright directory already exists"
    assert not args.out.exists(), "preserve previous evidence"
    assert not args.out.with_suffix(".png").exists(), "preserve previous screenshot"
    assert not args.out.with_suffix(".failed.png").exists(), "preserve failure screenshot"
    harness = load_harness()
    selection = harness.load_selection_module()
    templates = json.loads(SOURCE_TEMPLATES.read_text(encoding="utf-8"))
    (
        harness.CANONICAL_NAME,
        harness.CANONICAL_TEMPLATE,
        harness.CANONICAL_CHR,
    ) = select_runtime_consumer(templates, args.consumer_name)
    manifest_path = args.asset_manifest or harness.SOURCE_MANIFEST
    harness.assert_source_manifest(
        json.loads(manifest_path.read_text(encoding="utf-8"))
    )
    assert_local_selected_atlas(harness, manifest_path)
    configured_url = selection.runtime_url(args.url, args.asset_base)
    server_port = harness.validate_runtime_url(configured_url)
    if urlsplit(args.asset_base).port != server_port:
        raise ValueError("server-port must match the authoritative asset-base port")
    errors = selection.audit_served_dist(args.client_dist, configured_url)
    if errors:
        raise RuntimeError("client-dist preflight failed: " + "; ".join(errors))

    args.work_dir.mkdir(parents=True)
    args.out.parent.mkdir(parents=True, exist_ok=True)
    if args.cdp.rstrip("/") == DEFAULT_CDP_ENDPOINT:
        subprocess.run([E2E_CHROME, "start"], check=True, capture_output=True, text=True)
        subprocess.run([E2E_CHROME, "status"], check=True, capture_output=True, text=True)
    else:
        with urlopen(args.cdp.rstrip("/") + "/json/version", timeout=5) as response:
            if response.status != 200:
                raise RuntimeError(f"remote CDP health check failed: {response.status}")

    browser = GameBrowser(args.work_dir, args.cdp)
    report = {
        "status": "running",
        "url": configured_url,
        "consumer_name": harness.CANONICAL_NAME,
        "consumer_chr": harness.CANONICAL_CHR,
        "assets": {},
    }
    try:
        browser.pw("open", configured_url)
        browser.wait("document.visibilityState==='visible'&&window.xlqy_ready===true")
        report["websocket"] = browser.websocket_preflight()
        account = selection.new_account_id()
        report["account"] = account
        selection.register_warrior(browser, account)
        browser.ev("window.xlqy_debug?.(true);true")

        # Arm observation in the same evaluation that starts the real template
        # fixture. Ordinary server AI alone chooses the short-lived attack.
        consumer = selection.wait_for_entity_snapshot(
            browser, harness.attack_condition(), initial_command=harness.preview_command()
        )
        report["consumer"] = consumer
        requested_url = harness.assert_attack_consumer(
            consumer, selection, server_port=server_port
        )
        report["visible_attack"] = harness.assert_visible_attack_consumer(consumer)
        dynamic_atlas = selection.fetch_hash(
            browser, selection.actor_sheet_url(requested_url)
        )
        harness.assert_atlas_response(dynamic_atlas, dynamic=True)
        report["dynamic_atlas"] = dynamic_atlas
        static_atlas = selection.fetch_hash(
            browser, args.asset_base.rstrip("/") + "/assets/" + harness.ATLAS_RELATIVE
        )
        harness.assert_atlas_response(static_atlas, dynamic=False)
        report["assets"]["monster053-attack-v2"] = static_atlas

        browser.ready()
        render = browser.ev(
            "(()=>{const r=JSON.parse(window.xlqy_render());return {"
            "player:r.player,map:r.map,actor_count:r.actor_count,"
            "actors:r.actor_sprites};})()"
        )
        harness.assert_render_ready(render)
        report["render"] = render
        browser.pw(
            "screenshot", "--filename", str(args.out.with_suffix(".png").resolve())
        )
        report["status"] = "passed"
    except Exception as error:
        report.update(status="failed", error=str(error))
        try:
            report["failure_render"] = browser.ev(
                "(()=>{const r=JSON.parse(window.xlqy_render());return {"
                "player:r.player,map:r.map,actors:r.actor_sprites,"
                "target:r.entities.find(e=>e.id==="
                + json.dumps(selection.NPC001_TARGET_ID)
                + ")??null};})()"
            )
            browser.pw(
                "screenshot",
                "--filename",
                str(args.out.with_suffix(".failed.png").resolve()),
            )
        except Exception as diagnostic_error:  # noqa: BLE001 - keep primary failure
            report["diagnostic_error"] = repr(diagnostic_error)
        raise
    finally:
        args.out.write_text(
            json.dumps(report, ensure_ascii=False, indent=2) + "\n",
            encoding="utf-8",
        )
        try:
            browser.pw("close")
        except (RuntimeError, subprocess.CalledProcessError):
            pass
        print(json.dumps({"status": report["status"], "consumer": report["consumer_name"]}))


if __name__ == "__main__":
    main()
