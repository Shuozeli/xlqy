"""Focused real-Chrome gate for the promoted Animal019 attack atlas."""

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
        raise ValueError("Animal019 attack E2E requires debug-simulation=1")
    if asset_port is None or query.get("server-port") != [str(asset_port)]:
        raise ValueError("Animal019 attack E2E server-port must match --asset-base")

    report = {"status": "running", "url": configured_url, "assets": {}}
    try:
        browser.pw("open", configured_url)
        browser.wait("document.visibilityState==='visible'&&window.xlqy_ready===true")
        report["websocket"] = browser.websocket_preflight()

        account = selection.new_account_id()
        report["account"] = account
        selection.register_warrior(browser, account)
        browser.ev("window.xlqy_debug?.(true);true")

        # Arrange: start the ordinary server-owned combat preview for the
        # canonical source-backed wild-goat consumer. No sprite state is
        # injected from the client.
        browser.ev(
            "window.xlqy_cmd("
            + json.dumps("previewpetcombat " + selection.ANIMAL019_TEMPLATE)
            + ");true"
        )
        browser.wait(
            "(()=>{const t=JSON.parse(window.xlqy_render()).entities.find(e=>e.id==="
            + json.dumps(selection.NPC001_TARGET_ID)
            + ");return t?.name==="
            + json.dumps(selection.ANIMAL019_NAME)
            + "&&t.chr_file==='/char/任务/野山羊.chr'"
            + "&&t.source_hp>0&&t.has_sprite===true&&t.rendered_as==='sprite';})()"
        )
        approach_x, approach_y = browser.ev(
            "(()=>{const c=document.querySelector('#game').getBoundingClientRect();"
            "const s=Math.min(c.width/800,c.height/600);"
            "return [Math.round(c.left+(c.width-800*s)/2+120*s),"
            "Math.round(c.top+(c.height-600*s)/2+400*s)];})()"
        )

        # Act: a real ground click lets the authoritative monster AI enter
        # attack range and select its natural direction and frame.
        browser.pw("click-at", str(approach_x), str(approach_y))
        expected_key = "animal019-attack-v2-with-original-directions"
        browser.wait(
            "(()=>{const t=JSON.parse(window.xlqy_render()).entities.find(e=>e.id==="
            + json.dumps(selection.NPC001_TARGET_ID)
            + ");return t?.name==="
            + json.dumps(selection.ANIMAL019_NAME)
            + "&&t.render_intent?.action==='攻击'&&t.source_hp>0"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps("/sprite/" + selection.expected_sheet_id(expected_key) + "?")
            + ");})()"
        )

        # Assert: both the mutable actor route and immutable static route serve
        # the exact installed six-V2/two-original atlas.
        consumer = browser.ev(
            "JSON.parse(window.xlqy_render()).entities.find(e=>e.id==="
            + json.dumps(selection.NPC001_TARGET_ID)
            + ")"
        )
        report["consumer"] = consumer
        requested_url = consumer["render_intent"]["requested_url"]
        assert "asset-revision=3" in requested_url, consumer
        assert "fw=320&fh=240&cols=10&rows=8" in requested_url, consumer

        attack_sheet = selection.fetch_hash(
            browser, selection.actor_sheet_url(requested_url)
        )
        expected_relative, expected_hash = selection.EXPECTED_ASSETS[expected_key]
        assert attack_sheet["status"] == 200, attack_sheet
        assert attack_sheet["content_type"] == "image/png", attack_sheet
        assert attack_sheet["cache_control"] == "no-cache", attack_sheet
        assert attack_sheet["sha256"] == expected_hash, attack_sheet
        report["attack_sheet"] = attack_sheet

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
