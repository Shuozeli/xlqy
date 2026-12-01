"""Focused real-Chrome gate for the promoted Animal021 standing atlas."""

from __future__ import annotations

import argparse
import importlib.util
import json
import subprocess
from pathlib import Path
from urllib.parse import parse_qs, urlsplit

from gameplay_browser import GameBrowser
from gameplay_browser.driver import DEFAULT_CDP_ENDPOINT, E2E_CHROME


def load_selection_module():
    path = Path(__file__).with_name("asset-selection-pwright.py")
    spec = importlib.util.spec_from_file_location("asset_selection_pwright", path)
    if spec is None or spec.loader is None:
        raise RuntimeError(f"cannot load {path}")
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--url", required=True)
    parser.add_argument("--asset-base", required=True)
    parser.add_argument("--cdp", default=DEFAULT_CDP_ENDPOINT)
    parser.add_argument("--work-dir", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    args = parser.parse_args()

    assert not args.work_dir.exists(), "task-specific Pwright directory already exists"
    assert not args.out.exists(), "preserve previous evidence"
    args.work_dir.mkdir(parents=True)
    args.out.parent.mkdir(parents=True, exist_ok=True)
    if args.cdp.rstrip("/") == DEFAULT_CDP_ENDPOINT:
        subprocess.run(
            [E2E_CHROME, "start"], check=True, capture_output=True, text=True
        )
        subprocess.run(
            [E2E_CHROME, "status"], check=True, capture_output=True, text=True
        )

    selection = load_selection_module()
    browser = GameBrowser(args.work_dir, args.cdp)
    configured_url = selection.runtime_url(args.url, args.asset_base)
    query = parse_qs(urlsplit(configured_url).query)
    asset_port = urlsplit(args.asset_base).port
    if query.get("debug-simulation") != ["1"]:
        raise ValueError("Animal021 stand E2E requires debug-simulation=1")
    if asset_port is None or query.get("server-port") != [str(asset_port)]:
        raise ValueError("Animal021 stand E2E server-port must match --asset-base")

    report = {"status": "running", "url": configured_url, "assets": {}}
    owner = None
    pet_transfer = None
    pet_restored = False
    try:
        browser.pw("open", configured_url)
        browser.wait("document.visibilityState==='visible'&&window.xlqy_ready===true")
        report["websocket"] = browser.websocket_preflight()

        account = selection.new_account_id()
        report["account"] = account
        selection.register_warrior(browser, account)
        owner = browser.ev(selection.RENDER_STATE + ".player.name")
        browser.ev("window.xlqy_debug?.(true);true")

        # Arrange: detach the starter pet so it cannot kill the one-HP fixture,
        # then spawn the canonical 七星洞 flying-bat consumer through the
        # ordinary source-backed reward preview.
        pet_transfer = selection.unequip_starter_pet(browser, owner)
        report["pet_detached"] = {
            "name": pet_transfer["item"]["name"],
            "definition_id": pet_transfer["item"]["definition_id"],
            "bag_slot": pet_transfer["bag_slot"],
        }
        browser.ev(
            "window.xlqy_cmd("
            + json.dumps("previewreward " + selection.ANIMAL021_TEMPLATE)
            + ");true"
        )

        # Act: observe the authoritative initial standing projection; the test
        # never forces an action, direction, frame, or sprite URL.
        expected_key = "animal021-stand-v2-with-original-directions"
        consumer = selection.wait_for_entity_snapshot(
            browser,
            "t?.name==="
            + json.dumps(selection.ANIMAL021_NAME)
            + "&&t.chr_file==='/char/地图/华东/七星洞/飞天蝙蝠.chr'"
            + "&&t.source_hp===1&&t.has_sprite===true&&t.rendered_as==='sprite'"
            + "&&t.render_intent?.action==='站立'"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps("/sprite/" + selection.expected_sheet_id(expected_key) + "?")
            + ")",
        )

        # Assert: mutable actor and immutable static routes serve the exact
        # installed six-V2/two-original 8x12 atlas.
        report["consumer"] = consumer
        requested_url = consumer["render_intent"]["requested_url"]
        assert "asset-revision=3" in requested_url, consumer
        assert "fw=320&fh=240&cols=12&rows=8" in requested_url, consumer

        stand_sheet = selection.fetch_hash(
            browser, selection.actor_sheet_url(requested_url)
        )
        expected_relative, expected_hash = selection.EXPECTED_ASSETS[expected_key]
        assert stand_sheet["status"] == 200, stand_sheet
        assert stand_sheet["content_type"] == "image/png", stand_sheet
        assert stand_sheet["cache_control"] == "no-cache", stand_sheet
        assert stand_sheet["sha256"] == expected_hash, stand_sheet
        report["stand_sheet"] = stand_sheet

        static_asset = selection.fetch_hash(
            browser, args.asset_base.rstrip("/") + "/assets/" + expected_relative
        )
        assert static_asset["status"] == 200, static_asset
        assert static_asset["content_type"] == "image/png", static_asset
        assert static_asset["sha256"] == expected_hash, static_asset
        report["assets"][expected_key] = static_asset

        render = browser.ev(
            "(()=>{const r=JSON.parse(window.xlqy_render());return {"
            "player:r.player,map:r.map,actors:r.actor_sprites};})()"
        )
        assert render["player"]["sprite_drawn"], render
        assert render["map"]["ready"], render
        assert render["actors"]["failed"] == 0, render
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
        except Exception as diagnostic_error:  # noqa: BLE001
            report["diagnostic_error"] = repr(diagnostic_error)
        raise
    finally:
        if owner is not None and pet_transfer is not None and not pet_restored:
            try:
                selection.restore_starter_pet(browser, owner, pet_transfer)
                pet_restored = True
                report["pet_restored"] = True
            except Exception as cleanup_error:  # noqa: BLE001
                report["pet_restore_error"] = repr(cleanup_error)
        args.out.write_text(
            json.dumps(report, ensure_ascii=False, indent=2) + "\n",
            encoding="utf-8",
        )
        try:
            browser.pw("close")
        except (RuntimeError, subprocess.CalledProcessError):
            pass
        print(
            json.dumps(
                {"status": report["status"], "asset_count": len(report["assets"])}
            )
        )


if __name__ == "__main__":
    main()
