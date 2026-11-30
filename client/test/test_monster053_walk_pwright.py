"""AAA offline gates for source-backed Monster053 natural-walk Chrome E2E."""

from __future__ import annotations

import copy
import hashlib
import importlib.util
import json
import shutil
import subprocess
from pathlib import Path
from urllib.parse import parse_qs, urlsplit

import pytest


PACKAGE = Path(
    "/tmp/xlqy-test-artifacts/"
    "enemy-monster053-walk-v2-progress-complete-package-20261010i"
)
# The v2 regeneration packages under /tmp are transient build artifacts; the
# repository ships the original atlas since 8714c2c69. Their provenance gates
# run only when the package is still present locally.
requires_package = pytest.mark.skipif(
    not PACKAGE.is_dir(), reason=f"regeneration package {PACKAGE} is not present"
)
CONSUMER_NAMES = (
    "罗刹鬼",
    "凶尸",
    "凶鬼",
    "巨熊怪",
    "巨爪熊怪",
    "大力狼魔",
    "凶鬼屠魔",
    "邪战将",
    "冥金熊",
)


def load_module():
    script = Path(__file__).with_name("monster053-walk-pwright.py")
    spec = importlib.util.spec_from_file_location("monster053_walk_pwright", script)
    assert spec is not None and spec.loader is not None
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def walking_consumer(harness, selection) -> dict:
    sheet_id = Path(harness.ATLAS_RELATIVE).stem
    return {
        "id": selection.NPC001_TARGET_ID,
        "name": harness.CANONICAL_NAME,
        "chr_file": harness.CANONICAL_CHR,
        "source_hp": 1200000,
        "has_sprite": True,
        "rendered_as": "sprite",
        "world_x": 17004,
        "world_y": 11728,
        "screen_x": -200,
        "screen_y": 0,
        "texture_url": f"game.example.test:15023/sheet/{sheet_id}?asset-revision=3",
        "render_intent": {
            "action": "跑步",
            "world_position": [17004, 11728],
            "requested_url": (
                f"https://game.example.test:15023/sprite/{sheet_id}"
                "?asset-revision=3&fw=320&fh=240&cols=10&rows=8&d=7&f=9"
            ),
        },
    }


def evaluate_condition(harness, consumer: dict) -> bool:
    if shutil.which("node") is None:
        pytest.skip("Node.js unavailable for JavaScript predicate smoke test")
    script = (
        "const t=JSON.parse(process.argv[2]);"
        "const match=new Function('t','return ('+process.argv[1]+')');"
        "process.stdout.write(String(match(t)));"
    )
    result = subprocess.run(
        ["node", "-e", script, harness.running_condition(), json.dumps(consumer)],
        check=True,
        capture_output=True,
        text=True,
    )
    return result.stdout == "true"


def ready_scene(*, loaded: int, loading: int = 0, not_loaded: int = 0, failed: int = 0) -> dict:
    return {
        "player": {"sprite_drawn": True},
        "map": {"ready": True},
        "actor_count": 22,
        "actors": {
            "loaded": loaded,
            "loading": loading,
            "not_loaded": not_loaded,
            "failed": failed,
        },
    }


class SceneBrowser:
    def __init__(self, scenes: list[dict]):
        self.scenes = scenes
        self.calls = 0

    def ev(self, expression: str) -> dict:
        assert "window.xlqy_render()" in expression
        scene = self.scenes[min(self.calls, len(self.scenes) - 1)]
        self.calls += 1
        return scene


class FakeClock:
    def __init__(self):
        self.now = 0.0

    def clock(self) -> float:
        return self.now

    def sleep(self, seconds: float) -> None:
        self.now += seconds


@requires_package
def test_package_proves_all_nine_source_chr_identities_and_exact_atlas_bytes():
    # Arrange
    module = load_module()
    harness = module.load_harness()
    package = json.loads((PACKAGE / "package.json").read_text(encoding="utf-8"))
    target = package["targets"][0]

    # Act
    with (PACKAGE / "atlas-0.png").open("rb") as source:
        packaged_digest = hashlib.file_digest(source, "sha256").hexdigest()

    # Assert
    assert package["logical_source"] == "/npc/怪物/053行走.img"
    assert package["source_sha256"] == harness.SOURCE_IMAGE_SHA256
    assert package["version"] == "v2"
    assert package["frame_count"] == 80
    assert package["selected_directions"] == list(range(8))
    assert package["original_directions"] == []
    assert target["runtime_path"] == harness.ATLAS_RELATIVE
    assert target["sha256"] == harness.PACKAGE_ATLAS_SHA256 == packaged_digest
    assert len(target["consumers"]) == 9
    assert {row["visual"] for row in target["consumers"]} == set(
        module.SOURCE_CHR_CONSUMERS
    )
    assert all(row["canonical_identity_proven"] for row in target["consumers"])
    assert all(row["action"] == "跑步" for row in target["consumers"])


def test_manifest_preserves_original_source_geometry_and_all_consumers():
    # Arrange
    module = load_module()
    harness = module.load_harness()
    manifest = json.loads(harness.SOURCE_MANIFEST.read_text(encoding="utf-8"))

    # Act
    harness.assert_source_manifest(manifest)

    # Assert
    assert len(module.SOURCE_CHR_CONSUMERS) == 9
    assert (harness.FRAME_WIDTH, harness.FRAME_HEIGHT) == (320, 240)
    assert (harness.FRAME_CENTER_X, harness.FRAME_CENTER_Y) == (159, 165)
    assert harness.SOURCE_IMAGE == "\\Npc\\怪物\\053行走.Img"


def test_local_atlas_preflight_requires_exact_selected_bytes(tmp_path):
    # Arrange
    module = load_module()
    harness = module.load_harness()
    manifest_path = tmp_path / "assets/enemies/manifest.json"
    atlas_path = manifest_path.parents[1] / harness.ATLAS_RELATIVE
    atlas_path.parent.mkdir(parents=True)
    shipped = Path(__file__).resolve().parents[2] / "assets" / harness.ATLAS_RELATIVE
    selected_bytes = shipped.read_bytes()
    atlas_path.write_bytes(selected_bytes)

    # Act
    module.assert_local_selected_atlas(harness, manifest_path)

    # Assert
    atlas_path.write_bytes(selected_bytes[:-1] + bytes([selected_bytes[-1] ^ 1]))
    with pytest.raises(AssertionError):
        module.assert_local_selected_atlas(harness, manifest_path)


@pytest.mark.parametrize("game_port", [9391, 14883])
def test_runtime_keeps_static_mount_separate_from_authoritative_game_port(game_port):
    # Arrange
    module = load_module()
    harness = module.load_harness()
    selection = harness.load_selection_module()
    static_base = (
        "http://dev.example.com:9391/"
        "xlqy-web-strict-monster053-20261010j/"
    )
    requested = static_base + f"?debug-simulation=1&server-port={game_port}"

    # Act
    configured, selected_port = module.configure_runtime(
        selection, harness, requested, static_base
    )
    atlas = module.static_atlas_url(static_base, harness)

    # Assert
    assert selected_port == game_port
    assert urlsplit(configured).path == "/xlqy-web-strict-monster053-20261010j/"
    assert parse_qs(urlsplit(configured).query) == {
        "debug-simulation": ["1"],
        "server-port": [str(game_port)],
        "asset-base": [static_base.rstrip("/")],
    }
    assert atlas == static_base + "assets/" + harness.ATLAS_RELATIVE


@pytest.mark.parametrize(
    ("requested_suffix", "asset_base_suffix", "message"),
    [
        ("?server-port=14883", "", "debug-simulation"),
        ("?debug-simulation=1", "", "server-port"),
        (
            "?debug-simulation=1&server-port=14883&asset-base=http://wrong.test",
            "",
            "conflicts",
        ),
        ("?debug-simulation=1&server-port=14883", "?stale=1", "query or fragment"),
        ("?debug-simulation=1&server-port=14883", "#stale", "query or fragment"),
    ],
)
def test_runtime_rejects_invalid_endpoint_configuration(
    requested_suffix, asset_base_suffix, message
):
    # Arrange
    module = load_module()
    harness = module.load_harness()
    selection = harness.load_selection_module()
    static_base = "http://dev.example.com:9391/game/"

    # Act / Assert
    with pytest.raises(ValueError, match=message):
        module.configure_runtime(
            selection, harness, static_base + requested_suffix, static_base + asset_base_suffix
        )


def test_split_runtime_checks_dynamic_sprite_on_game_port_and_atlas_on_static_mount():
    # Arrange
    module = load_module()
    harness = module.load_harness()
    selection = harness.load_selection_module()
    static_base = "http://dev.example.com:9391/strict/"
    consumer = walking_consumer(harness, selection)
    consumer["texture_url"] = consumer["texture_url"].replace(":15023", ":14883")
    consumer["render_intent"]["requested_url"] = consumer["render_intent"][
        "requested_url"
    ].replace(":15023", ":14883")

    # Act
    requested_sprite = harness.assert_running_consumer(
        consumer, selection, server_port=14883
    )
    static_atlas = module.static_atlas_url(static_base, harness)

    # Assert
    assert urlsplit(requested_sprite).port == 14883
    assert urlsplit(selection.actor_sheet_url(requested_sprite)).port == 14883
    assert urlsplit(static_atlas).port == 9391
    assert urlsplit(static_atlas).path.startswith("/strict/assets/enemies/sheets/")
    with pytest.raises(AssertionError):
        harness.assert_running_consumer(consumer, selection, server_port=9391)


def test_failure_diagnostic_prefers_observed_actor_and_shared_preview_fallback():
    # Arrange
    module = load_module()
    harness = module.load_harness()
    selection = harness.load_selection_module()
    observed_id = "entity/observed/source-backed-monster"

    # Act
    selected = module.diagnostic_target_id({"id": observed_id}, selection)
    missing = module.diagnostic_target_id(None, selection)

    # Assert
    assert selected == observed_id
    assert missing == "entity/npc-spawn/debug-preview/actor"
    assert missing == selection.NPC001_TARGET_ID


@pytest.mark.parametrize("name", CONSUMER_NAMES)
def test_each_consumer_is_original_active_enemy_without_forced_animation(name):
    # Arrange
    module = load_module()
    harness = module.load_harness()
    templates = json.loads(module.SOURCE_TEMPLATES.read_text(encoding="utf-8"))

    # Act
    selected = module.select_runtime_consumer(templates, name)
    harness.CANONICAL_NAME, harness.CANONICAL_TEMPLATE, harness.CANONICAL_CHR = selected
    command = harness.preview_command()

    # Assert
    assert selected[1] == f"npc-template/npc-list/{name}"
    assert selected[2] in module.SOURCE_CHR_CONSUMERS
    assert command == f"previewpetcombat npc-template/npc-list/{name}"
    assert all(token not in command for token in ("action=", "direction=", "frame=", "/sprite/"))


@pytest.mark.parametrize(
    "mutation", ("unknown", "unbacked", "passive", "friendly", "duplicate")
)
def test_selection_rejects_non_source_active_identity(mutation):
    # Arrange
    module = load_module()
    templates = json.loads(module.SOURCE_TEMPLATES.read_text(encoding="utf-8"))
    candidate = next(template for template in templates if template["name"] == "邪战将")
    selected = [copy.deepcopy(candidate)]
    name = "邪战将"
    if mutation == "unknown":
        name = "不存在的怪"
    elif mutation == "unbacked":
        selected[0]["chr_file"] = "/char/怪物/999.chr"
    elif mutation == "passive":
        selected[0]["source_action"] = 1
    elif mutation == "friendly":
        selected[0]["entity_kind"] = "FriendlyNpc"
    elif mutation == "duplicate":
        selected.append(copy.deepcopy(candidate))

    # Act / Assert
    with pytest.raises(ValueError):
        module.select_runtime_consumer(selected, name)


@pytest.mark.parametrize(
    ("mutation", "expected"),
    [
        ("none", True),
        ("standing_action", False),
        ("standing_texture", False),
        ("unloaded", False),
        ("dead", False),
        ("offscreen", False),
        ("interpolated_offscreen", False),
    ],
)
def test_js_observer_requires_living_loaded_visible_natural_walk(mutation, expected):
    # Arrange
    module = load_module()
    harness = module.load_harness()
    selection = harness.load_selection_module()
    consumer = walking_consumer(harness, selection)
    if mutation == "standing_action":
        consumer["render_intent"]["action"] = "站立"
    elif mutation == "standing_texture":
        consumer["texture_url"] = "game.example.test:15023/sheet/36e16b0e43ac129f8a0d?asset-revision=3"
    elif mutation == "unloaded":
        consumer["rendered_as"] = "loading"
    elif mutation == "dead":
        consumer["source_hp"] = 0
    elif mutation == "offscreen":
        consumer["screen_x"] = 500
    elif mutation == "interpolated_offscreen":
        consumer["render_intent"]["world_position"] = [18004, 11728]

    # Act
    matched = evaluate_condition(harness, consumer)

    # Assert
    assert matched is expected


def test_walk_assertions_reject_wrong_geometry_texture_and_identity():
    # Arrange
    module = load_module()
    harness = module.load_harness()
    selection = harness.load_selection_module()
    consumer = walking_consumer(harness, selection)

    # Act
    requested = harness.assert_running_consumer(consumer, selection, server_port=15023)
    visible = harness.assert_visible_running_consumer(consumer)

    # Assert
    assert requested.endswith("&d=7&f=9")
    assert visible["visible_frame_fraction"] == 1.0
    for mutation in ("wrong_geometry", "wrong_texture", "wrong_identity"):
        wrong = copy.deepcopy(consumer)
        if mutation == "wrong_geometry":
            wrong["render_intent"]["requested_url"] = requested.replace("fw=320", "fw=640")
        elif mutation == "wrong_texture":
            wrong["texture_url"] = wrong["texture_url"].replace("/sheet/", "/sprite/")
        else:
            wrong["chr_file"] = "/char/怪物/999.chr"
        with pytest.raises(AssertionError):
            harness.assert_running_consumer(wrong, selection, server_port=15023)


def test_atlas_and_scene_gates_fail_closed():
    # Arrange
    module = load_module()
    harness = module.load_harness()
    atlas = {
        "status": 200,
        "content_type": "image/png",
        "sha256": harness.ATLAS_SHA256,
        "cache_control": "no-cache",
    }
    scene = {
        "player": {"sprite_drawn": True},
        "map": {"ready": True},
        "actor_count": 1,
        "actors": {"loaded": 1, "loading": 0, "not_loaded": 0, "failed": 0},
    }

    # Act
    harness.assert_atlas_response(atlas, dynamic=True)
    harness.assert_render_ready(scene)

    # Assert
    for wrong_field, value in (("sha256", "0" * 64), ("content_type", "text/html")):
        wrong = {**atlas, wrong_field: value}
        with pytest.raises(AssertionError):
            harness.assert_atlas_response(wrong, dynamic=False)
    with pytest.raises(AssertionError):
        harness.assert_atlas_response({**atlas, "cache_control": "max-age=3600"}, dynamic=True)
    with pytest.raises(AssertionError):
        harness.assert_render_ready({**scene, "actors": {**scene["actors"], "loading": 1}})


def test_scene_gate_waits_for_transient_actor_introduction_then_two_loaded_samples():
    # Arrange
    module = load_module()
    harness = module.load_harness()
    browser = SceneBrowser(
        [ready_scene(loaded=21, loading=1), ready_scene(loaded=22), ready_scene(loaded=22)]
    )
    timer = FakeClock()

    # Act
    final, attempts = module.wait_for_render_ready(
        browser,
        harness,
        timeout_seconds=0.5,
        poll_seconds=0.1,
        clock=timer.clock,
        sleep=timer.sleep,
    )

    # Assert
    assert attempts == browser.calls == 3
    assert timer.now == pytest.approx(0.2)
    assert final["actors"] == ready_scene(loaded=22)["actors"]


@pytest.mark.parametrize(
    "unfinished",
    [ready_scene(loaded=21, loading=1), ready_scene(loaded=21, not_loaded=1)],
)
def test_scene_gate_times_out_on_persistent_loading_or_missing_asset(unfinished):
    # Arrange
    module = load_module()
    harness = module.load_harness()
    browser = SceneBrowser([unfinished])
    timer = FakeClock()

    # Act / Assert
    with pytest.raises(AssertionError, match="scene did not settle"):
        module.wait_for_render_ready(
            browser,
            harness,
            timeout_seconds=0.25,
            poll_seconds=0.1,
            clock=timer.clock,
            sleep=timer.sleep,
        )
    assert browser.calls >= 3
    assert timer.now == pytest.approx(0.25)


def test_scene_gate_rejects_failed_asset_without_waiting():
    # Arrange
    module = load_module()
    harness = module.load_harness()
    browser = SceneBrowser([ready_scene(loaded=21, failed=1)])
    timer = FakeClock()

    # Act / Assert
    with pytest.raises(AssertionError, match="actor asset failed"):
        module.wait_for_render_ready(
            browser,
            harness,
            timeout_seconds=0.5,
            clock=timer.clock,
            sleep=timer.sleep,
        )
    assert browser.calls == 1
    assert timer.now == 0.0
