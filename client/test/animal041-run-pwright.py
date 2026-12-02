"""Focused real-Chrome gate for the source-backed red butterfly running atlas."""

from __future__ import annotations

import argparse
import importlib.util
import json
import subprocess
from pathlib import Path
from urllib.parse import parse_qs, urlsplit
from urllib.request import urlopen

from gameplay_browser import GameBrowser
from gameplay_browser.driver import DEFAULT_CDP_ENDPOINT, E2E_CHROME

ATLAS_RELATIVE = "enemies/sheets/bc8eb3c721ee95cdacb2.png"
ATLAS_SHA256 = "ddb815ad8716c1da8bf216fd5aa4e11ef3ae433a204068d2a9603b9a836c7e38"
CANONICAL_CHR = "/char/地图/华东/杭州城/红蝴蝶.chr"
ANIMAL_CHR = "/Char/动物/041.chr"
SOURCE_IMAGE = "\\Npc\\动物\\041行走.Img"
SOURCE_FRAME_MS = 80
SOURCE_MANIFEST = Path(__file__).resolve().parents[2] / "assets/enemies/manifest.json"


def load_selection_module():
    path = Path(__file__).with_name("asset-selection-pwright.py")
    spec = importlib.util.spec_from_file_location("asset_selection_pwright", path)
    if spec is None or spec.loader is None:
        raise RuntimeError(f"cannot load {path}")
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def validate_runtime_url(configured_url: str) -> int:
    query = parse_qs(urlsplit(configured_url).query)
    if query.get("debug-simulation") != ["1"]:
        raise ValueError("Animal041 running E2E requires debug-simulation=1")
    ports = query.get("server-port", [])
    if len(ports) != 1 or not ports[0].isdigit() or not 1 <= int(ports[0]) <= 65535:
        raise ValueError("Animal041 running E2E requires a valid server-port")
    return int(ports[0])


def assert_source_manifest(manifest: dict) -> None:
    consumers = manifest["visuals"]
    for chr_path in (ANIMAL_CHR, CANONICAL_CHR):
        action = consumers[chr_path]["actions"]["跑步"]
        assert action["sheet"] == "/static/" + ATLAS_RELATIVE, (chr_path, action)
        assert action["image_ref"] == SOURCE_IMAGE, (chr_path, action)
        for key, expected in (
            ("frame_width", 320),
            ("frame_height", 240),
            ("frame_count", 80),
            ("source_frame_count", 80),
            ("trailing_frames", 0),
            ("directions", 8),
            ("frames_per_direction", 10),
            ("frame_ms", SOURCE_FRAME_MS),
        ):
            assert action[key] == expected, (chr_path, key, action[key])


def preview_command(selection) -> str:
    return "previewpetcombat " + selection.ANIMAL041_TEMPLATE


def assert_running_consumer(consumer: dict, selection, *, server_port: int) -> str:
    assert consumer["id"] == selection.NPC001_TARGET_ID, consumer
    assert consumer["name"] == selection.ANIMAL041_NAME, consumer
    assert consumer["chr_file"].casefold() == CANONICAL_CHR.casefold(), consumer
    assert consumer["source_hp"] > 0, consumer
    assert consumer["has_sprite"] is True, consumer
    assert consumer["rendered_as"] == "sprite", consumer
    intent = consumer["render_intent"]
    assert intent["action"] == "跑步", consumer
    requested_url = intent["requested_url"]
    assert urlsplit(requested_url).port == server_port, consumer
    assert urlsplit(requested_url).path == ("/sprite/" + Path(ATLAS_RELATIVE).stem), (
        consumer
    )
    query = parse_qs(urlsplit(requested_url).query)
    for key, value in (
        ("asset-revision", "3"),
        ("fw", "320"),
        ("fh", "240"),
        ("cols", "10"),
        ("rows", "8"),
    ):
        assert query.get(key) == [value], consumer
    assert len(query.get("d", [])) == 1 and 0 <= int(query["d"][0]) < 8, consumer
    assert len(query.get("f", [])) == 1 and 0 <= int(query["f"][0]) < 10, consumer
    return requested_url


def assert_atlas_response(observation: dict, *, dynamic: bool) -> None:
    assert observation["status"] == 200, observation
    assert observation["content_type"] == "image/png", observation
    assert observation["sha256"] == ATLAS_SHA256, observation
    if dynamic:
        assert observation["cache_control"] == "no-cache", observation


def assert_render_ready(render: dict) -> None:
    assert render["player"]["sprite_drawn"], render
    assert render["map"]["ready"], render
    actors = render["actors"]
    assert render["actor_count"] > 0, render
    assert actors["loaded"] == render["actor_count"], render
    assert actors["loading"] == 0, render
    assert actors["not_loaded"] == 0, render
    assert actors["failed"] == 0, render


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--url", required=True)
    parser.add_argument("--asset-base", required=True)
    parser.add_argument("--client-dist", type=Path, required=True)
    parser.add_argument("--asset-manifest", type=Path, default=SOURCE_MANIFEST)
    parser.add_argument("--cdp", default=DEFAULT_CDP_ENDPOINT)
    parser.add_argument("--work-dir", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    args = parser.parse_args()

    assert not args.work_dir.exists(), "task-specific Pwright directory already exists"
    assert not args.out.exists(), "preserve previous evidence"
    selection = load_selection_module()
    assert_source_manifest(json.loads(args.asset_manifest.read_text(encoding="utf-8")))
    configured_url = selection.runtime_url(args.url, args.asset_base)
    server_port = validate_runtime_url(configured_url)
    errors = selection.audit_served_dist(args.client_dist, configured_url)
    if errors:
        raise RuntimeError("client-dist preflight failed: " + "; ".join(errors))

    args.work_dir.mkdir(parents=True)
    args.out.parent.mkdir(parents=True, exist_ok=True)
    if args.cdp.rstrip("/") == DEFAULT_CDP_ENDPOINT:
        subprocess.run(
            [E2E_CHROME, "start"], check=True, capture_output=True, text=True
        )
        subprocess.run(
            [E2E_CHROME, "status"], check=True, capture_output=True, text=True
        )
    else:
        with urlopen(args.cdp.rstrip("/") + "/json/version", timeout=5) as response:
            if response.status != 200:
                raise RuntimeError(f"remote CDP health check failed: {response.status}")

    browser = GameBrowser(args.work_dir, args.cdp)
    report = {"status": "running", "url": configured_url, "assets": {}}
    try:
        browser.pw("open", configured_url)
        browser.wait("document.visibilityState==='visible'&&window.xlqy_ready===true")
        report["websocket"] = browser.websocket_preflight()
        account = selection.new_account_id()
        report["account"] = account
        selection.register_warrior(browser, account)
        browser.ev("window.xlqy_debug?.(true);true")

        # Arrange: the debug fixture selects the canonical source template,
        # targets the ordinary equipped starter pet, and lets server AI own the chase.
        # It does not assign an action, direction, frame, or sprite URL.
        browser.ev(
            "window.xlqy_cmd(" + json.dumps(preview_command(selection)) + ");true"
        )

        # Act: capture the first naturally running authoritative projection.
        consumer = selection.wait_for_entity_snapshot(
            browser,
            "t?.name==="
            + json.dumps(selection.ANIMAL041_NAME)
            + "&&t.chr_file?.toLowerCase()==="
            + json.dumps(CANONICAL_CHR.casefold())
            + "&&t.source_hp>0&&t.has_sprite===true&&t.rendered_as==='sprite'"
            + "&&t.render_intent?.action==='跑步'"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps("/sprite/" + Path(ATLAS_RELATIVE).stem + "?")
            + ")",
        )
        report["consumer"] = consumer

        # Assert: exact source geometry, mutable atlas, static atlas, and the
        # full player/map/actor render gate all agree with the installed V2.
        requested_url = assert_running_consumer(
            consumer, selection, server_port=server_port
        )
        dynamic_atlas = selection.fetch_hash(
            browser, selection.actor_sheet_url(requested_url)
        )
        assert_atlas_response(dynamic_atlas, dynamic=True)
        report["dynamic_atlas"] = dynamic_atlas

        static_atlas = selection.fetch_hash(
            browser, args.asset_base.rstrip("/") + "/assets/" + ATLAS_RELATIVE
        )
        assert_atlas_response(static_atlas, dynamic=False)
        report["assets"]["animal041-run-v2"] = static_atlas

        browser.ready()
        render = browser.ev(
            "(()=>{const r=JSON.parse(window.xlqy_render());return {"
            "player:r.player,map:r.map,actor_count:r.actor_count,"
            "actors:r.actor_sprites};})()"
        )
        assert_render_ready(render)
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
        except Exception as diagnostic_error:  # noqa: BLE001 - retain first failure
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
