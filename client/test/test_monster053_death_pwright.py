"""AAA offline contracts for the source-bound Monster053 death Chrome gate."""

from __future__ import annotations

import copy
import hashlib
import importlib.util
import json
from io import BytesIO
from pathlib import Path
from types import SimpleNamespace
from urllib.parse import parse_qs, urlsplit

import pytest
from PIL import Image


def load_module():
    path = Path(__file__).with_name("monster053-death-pwright.py")
    spec = importlib.util.spec_from_file_location("monster053_death_pwright", path)
    assert spec is not None and spec.loader is not None
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def complete_package(module, root: Path) -> tuple[dict, str]:
    root.mkdir()
    atlas = b"test-only-generated-atlas"
    digest = hashlib.sha256(atlas).hexdigest()
    (root / "atlas-0.png").write_bytes(atlas)
    package = {
        "version": "v2",
        "logical_source": module.LOGICAL_SOURCE,
        "source_sha256": module.SOURCE_SHA256,
        "frame_count": 80,
        "selected_directions": list(range(8)),
        "original_directions": [],
        "selected_direction_evidence": [
            {
                "direction": direction,
                **{key: {"sha256": "a" * 64} for key in ("generation_receipt", "raw", "normalized", "validation")},
                "unused_grid_observation": {"passed": True},
            }
            for direction in range(8)
        ],
        "frames": [
            {"index": index, "direction": index // 10, "version": "v2", "fallback_reason": None}
            for index in range(80)
        ],
        "targets": [
            {
                "runtime_path": module.ATLAS_RELATIVE,
                "file": "atlas-0.png",
                "sha256": digest,
                "layer": {
                    "sheet": "/static/" + module.ATLAS_RELATIVE,
                    "image_ref": module.SOURCE_IMAGE,
                    "image_digest": module.SOURCE_SHA256,
                    "frame_width": 320,
                    "frame_height": 240,
                    "frames_per_direction": 10,
                    "directions": 8,
                    "frame_ms": 80,
                },
                "runtime_import": {
                    "version": "v2",
                    "selected_directions": list(range(8)),
                    "original_directions": [],
                    "output_sha256": digest,
                },
                "consumers": [
                    {
                        "visual": chr_path,
                        "action": "死亡",
                        "runtime_path": module.ATLAS_RELATIVE,
                        "manifest_image_ref": module.SOURCE_IMAGE,
                        "manifest_source_sha256": module.SOURCE_SHA256,
                        "canonical_identity_proven": True,
                        "canonical_archive": "npc6.big",
                        "canonical_image_ref": module.LOGICAL_SOURCE,
                        "canonical_source_sha256": module.SOURCE_SHA256,
                        "source_matches": True,
                        "reference_matches": True,
                    }
                    for _name, chr_path in module.CASES
                ],
            }
        ],
    }
    (root / "package.json").write_text(json.dumps(package), encoding="utf-8")
    return package, digest


def valid_samples(module) -> list[dict]:
    name, chr_path = module.CASES[0]
    sheet = Path(module.ATLAS_RELATIVE).stem
    authority = "dev.example.com:14827"
    samples = []
    for frame in range(module.FRAME_COUNT):
        url = (
            f"http://{authority}/sprite/{sheet}?asset-revision=3&fw=320&fh=240"
            f"&cols=10&rows=8&d=3&f={frame}"
        )
        samples.append(
            {
                "visibility": "visible",
                "controlled_expected_frame": frame,
                "render": {
                    "player": {"sprite_drawn": True, "life": 100},
                    "map": {"ready": True, "background": {"ready": True}},
                    "actor_count": 2,
                    "actor_sprites": {"loaded": 2, "loading": 0, "failed": 0, "not_loaded": 0},
                    "target": {
                        "name": name,
                        "chr_file": chr_path,
                        "hp": 0,
                        "source_hp": 0,
                        "state": 8,
                        "rendered_as": "sprite",
                        "has_sprite": True,
                        "world_x": 100,
                        "world_y": 100,
                        "screen_x": 0,
                        "screen_y": 0,
                        "texture_url": f"{authority}/sheet/{sheet}?asset-revision=3",
                        "frame_url": url.removeprefix("http://"),
                        "render_intent": {
                            "action": "死亡",
                            "state": 8,
                            "direction": 3,
                            "requested_url": url,
                            "world_position": [100, 100],
                        },
                    },
                },
            }
        )
    return samples


def test_live_manifest_binds_all_nine_chr_deaths_to_one_source():
    # Arrange
    module = load_module()
    manifest = json.loads(module.SOURCE_MANIFEST.read_text(encoding="utf-8"))

    # Act
    module.assert_source_manifest(manifest)

    # Assert
    assert len(module.CASES) == 9
    assert len({visual.casefold() for _, visual in module.CASES}) == 9
    assert module.SOURCE_IMAGE == "\\Npc\\怪物\\053死亡.Img"
    assert module.LOGICAL_SOURCE != "/npc/动物/053死亡.img"


@pytest.mark.parametrize("name,chr_path", load_module().CASES)
def test_each_original_npc_list_consumer_is_unique_active_enemy(name, chr_path):
    # Arrange
    module = load_module()
    templates = json.loads(module.SOURCE_TEMPLATES.read_text(encoding="utf-8"))

    # Act
    template_id, actual_chr = module.select_runtime_consumer(templates, name)

    # Assert
    assert template_id == f"npc-template/npc-list/{name}"
    assert actual_chr.casefold() == chr_path.casefold()


@pytest.mark.parametrize("fault", ["duplicate", "wrong-chr", "not-npc", "passive", "friendly", "unknown"])
def test_consumer_selector_fails_closed_on_unproven_identity(fault):
    # Arrange
    module = load_module()
    templates = json.loads(module.SOURCE_TEMPLATES.read_text(encoding="utf-8"))
    row = copy.deepcopy(next(row for row in templates if row.get("name") == "邪战将"))
    name = "邪战将"
    if fault == "duplicate":
        templates.append(row)
    elif fault == "wrong-chr":
        row["chr_file"] = "/char/动物/053.chr"
        templates = [row]
    elif fault == "not-npc":
        row["npc_list_backed"] = False
        templates = [row]
    elif fault == "passive":
        row["source_action"] = 1
        templates = [row]
    elif fault == "friendly":
        row["entity_kind"] = "FriendlyNpc"
        templates = [row]
    elif fault == "unknown":
        name = "不存在的怪"

    # Act / Assert
    with pytest.raises(ValueError):
        module.select_runtime_consumer(templates, name)


def test_complete_package_requires_exact_future_digest_and_all_direction_evidence(tmp_path):
    # Arrange
    module = load_module()
    package, digest = complete_package(module, tmp_path / "package")

    # Act
    selected = module.assert_complete_package(tmp_path / "package", digest)

    # Assert
    assert selected == package
    with pytest.raises(ValueError):
        module.assert_complete_package(tmp_path / "package", "0" * 64)


@pytest.mark.parametrize(
    "fault",
    [
        "source", "direction", "duplicate-evidence", "missing-receipt", "fallback-frame",
        "original", "missing-consumer", "unproven", "wrong-action", "wrong-archive",
        "wrong-canonical-source", "wrong-runtime-import", "bad-bytes",
    ],
)
def test_package_rejects_incomplete_or_unbound_v2(tmp_path, fault):
    # Arrange
    module = load_module()
    package, digest = complete_package(module, tmp_path / "package")
    if fault == "source":
        package["logical_source"] = "/npc/动物/053死亡.img"
    elif fault == "direction":
        package["selected_directions"] = list(range(7))
    elif fault == "duplicate-evidence":
        package["selected_direction_evidence"][7]["direction"] = 6
    elif fault == "missing-receipt":
        package["selected_direction_evidence"][7].pop("generation_receipt")
    elif fault == "fallback-frame":
        package["frames"][79]["version"] = "original"
    elif fault == "original":
        package["original_directions"] = [7]
    elif fault == "missing-consumer":
        package["targets"][0]["consumers"].pop()
    elif fault == "unproven":
        package["targets"][0]["consumers"][0]["canonical_identity_proven"] = False
    elif fault == "wrong-action":
        package["targets"][0]["consumers"][0]["action"] = "攻击"
    elif fault == "wrong-archive":
        package["targets"][0]["consumers"][0]["canonical_archive"] = "animal6.big"
    elif fault == "wrong-canonical-source":
        package["targets"][0]["consumers"][0]["canonical_source_sha256"] = "0" * 64
    elif fault == "wrong-runtime-import":
        package["targets"][0]["runtime_import"]["version"] = "original"
    elif fault == "bad-bytes":
        (tmp_path / "package/atlas-0.png").write_bytes(b"changed")
    (tmp_path / "package/package.json").write_text(json.dumps(package), encoding="utf-8")

    # Act / Assert
    with pytest.raises(ValueError):
        module.assert_complete_package(tmp_path / "package", digest)


def test_installed_atlas_must_match_selected_package_sha(tmp_path):
    # Arrange
    module = load_module()
    manifest = tmp_path / "assets/enemies/manifest.json"
    atlas = manifest.parents[1] / module.ATLAS_RELATIVE
    atlas.parent.mkdir(parents=True)
    atlas.write_bytes(b"installed-v2")
    digest = hashlib.sha256(b"installed-v2").hexdigest()

    # Act
    selected = module.assert_installed_atlas(manifest, digest)

    # Assert
    assert selected == atlas
    with pytest.raises(ValueError):
        module.assert_installed_atlas(manifest, "0" * 64)


def test_complete_ordered_loaded_source_bound_death_clip_passes():
    # Arrange
    module = load_module()
    rows = valid_samples(module)

    # Act
    result = module.assess_death_samples(rows, *module.CASES[0], "dev.example.com:14827")

    # Assert
    assert result["passed"]
    assert result["frames"] == list(range(10))
    assert result["directions"] == [3]
    assert result["full_runtime_approved"] is False


@pytest.mark.parametrize(
    "fault",
    [
        "hidden", "map", "background", "player", "actor-loading", "actor-failed",
        "name", "chr", "alive", "state", "placeholder", "offscreen", "wrong-frame",
        "wrong-direction", "changed-direction", "wrong-sheet", "wrong-texture",
        "wrong-geometry", "wrong-action", "wrong-revision", "clock", "missing",
    ],
)
def test_death_clip_fails_closed_on_missing_frame_or_render_fault(fault):
    # Arrange
    module = load_module()
    rows = valid_samples(module)
    row = rows[4]
    render = row["render"]
    entity = render["target"]
    if fault == "hidden":
        row["visibility"] = "hidden"
    elif fault == "map":
        render["map"]["ready"] = False
    elif fault == "background":
        render["map"]["background"]["ready"] = False
    elif fault == "player":
        render["player"]["sprite_drawn"] = False
    elif fault == "actor-loading":
        render["actor_sprites"]["loading"] = 1
        render["actor_sprites"]["loaded"] = 1
    elif fault == "actor-failed":
        render["actor_sprites"]["failed"] = 1
    elif fault == "name":
        entity["name"] = "邪战将"
    elif fault == "chr":
        entity["chr_file"] = "/char/动物/053.chr"
    elif fault == "alive":
        entity["source_hp"] = 1
    elif fault == "state":
        entity["state"] = 7
    elif fault == "placeholder":
        entity["rendered_as"] = "dot"
    elif fault == "offscreen":
        entity["screen_x"] = 2000
    elif fault == "wrong-frame":
        entity["render_intent"]["requested_url"] = entity["render_intent"]["requested_url"].replace("f=4", "f=9")
    elif fault == "wrong-direction":
        entity["render_intent"]["requested_url"] = entity["render_intent"]["requested_url"].replace("d=3", "d=8")
        entity["render_intent"]["direction"] = 8
    elif fault == "changed-direction":
        entity["render_intent"]["requested_url"] = entity["render_intent"]["requested_url"].replace("d=3", "d=2")
        entity["render_intent"]["direction"] = 2
        entity["frame_url"] = entity["render_intent"]["requested_url"].removeprefix("http://")
    elif fault == "wrong-sheet":
        entity["render_intent"]["requested_url"] = entity["render_intent"]["requested_url"].replace("/sprite/e729615cd25d40a68c42", "/sprite/wrong")
    elif fault == "wrong-texture":
        entity["texture_url"] = entity["texture_url"].replace("/sheet/e729615cd25d40a68c42", "/sheet/wrong")
    elif fault == "wrong-geometry":
        entity["render_intent"]["requested_url"] = entity["render_intent"]["requested_url"].replace("fw=320", "fw=321")
    elif fault == "wrong-action":
        entity["render_intent"]["action"] = "站立"
    elif fault == "wrong-revision":
        entity["render_intent"]["requested_url"] = entity["render_intent"]["requested_url"].replace("asset-revision=3", "asset-revision=1")
    elif fault == "clock":
        row["controlled_expected_frame"] = 9
    elif fault == "missing":
        rows.pop()

    # Act
    result = module.assess_death_samples(rows, *module.CASES[0], "dev.example.com:14827")

    # Assert
    assert not result["passed"]


def test_http_matrix_checks_all_eighty_rgba_crops(tmp_path, monkeypatch):
    # Arrange
    module = load_module()
    monkeypatch.setattr(module, "FRAME_WIDTH", 2)
    monkeypatch.setattr(module, "FRAME_HEIGHT", 1)
    atlas = Image.new("RGBA", (20, 8))
    for direction in range(8):
        for frame in range(10):
            atlas.paste((direction * 20, frame * 20, 100, 255), (frame * 2, direction, frame * 2 + 2, direction + 1))
    atlas_path = tmp_path / "atlas.png"
    atlas.save(atlas_path)

    class Response:
        status = 200
        headers = SimpleNamespace(get_content_type=lambda: "image/png")

        def __init__(self, body):
            self.body = body

        def __enter__(self):
            return self

        def __exit__(self, *_args):
            return False

        def read(self):
            return self.body

    corrupt = {"enabled": False}

    def fake_urlopen(url, timeout):
        assert timeout == 15
        query = parse_qs(urlsplit(url).query)
        direction = int(query["d"][0])
        frame = int(query["f"][0])
        cell = atlas.crop((frame * 2, direction, frame * 2 + 2, direction + 1))
        if corrupt["enabled"] and direction == 7 and frame == 9:
            cell.putpixel((0, 0), (0, 0, 0, 0))
        output = BytesIO()
        cell.save(output, format="PNG")
        return Response(output.getvalue())

    monkeypatch.setattr(module, "urlopen", fake_urlopen)

    # Act
    passing = module.verify_http_matrix("http://dev.example.com:14827", atlas_path)
    corrupt["enabled"] = True
    failing = module.verify_http_matrix("http://dev.example.com:14827", atlas_path)

    # Assert
    assert passing["passed"] and len(passing["rows"]) == 80
    assert not failing["passed"]
    assert failing["rows"][-1] == {"direction": 7, "frame": 9, "passed": False}


def test_capture_requests_only_fixture_normal_click_and_time_advance():
    # Arrange
    module = load_module()
    actor_id = "entity/npc-spawn/debug-preview/actor"
    row = valid_samples(module)[0]
    scene = {
        "last_action_seq": 3,
        "player": {"confirmed": [80, 100]},
        "entities": [{"id": actor_id, "world_x": 100, "world_y": 100, "hp": 1, "state": 1}],
    }

    class Browser:
        def __init__(self):
            self.commands = []
            self.frame = 0

        def ev(self, expression):
            if "window.xlqy_cmd(" in expression:
                self.commands.append(expression)
                return True
            if expression == "JSON.parse(window.xlqy_render())":
                return scene
            if "death-state-timeout" in expression:
                return {"last_action_seq": 4, "last_action": {"kind": "basic_attack", "target_id": actor_id, "result": "killed"}}
            if "timeline.seconds" in expression and "const r=" not in expression:
                return 0.0
            if "controlled_expected_frame" not in expression and "const r=JSON.parse" in expression:
                sample = copy.deepcopy(row)
                sample["render"]["target"]["render_intent"]["requested_url"] = sample["render"]["target"]["render_intent"]["requested_url"].replace("f=0", f"f={self.frame}")
                self.frame += 1
                return sample
            if "window.xlqy_time(" in expression:
                return True
            raise AssertionError(expression)

        def wait(self, expression):
            assert "xlqy_render" in expression

    browser = Browser()
    selection = SimpleNamespace(NPC001_TARGET_ID=actor_id)
    walk = SimpleNamespace(load_harness=lambda: object(), wait_for_render_ready=lambda *_args: None)

    # Act
    observation = module.capture_natural_death(
        browser, selection, "罗刹鬼", module.CASES[0][1], "npc-template/npc-list/罗刹鬼", walk
    )

    # Assert
    assert observation["action"]["result"] == "killed"
    assert len(observation["samples"]) == 10
    assert [row["controlled_expected_frame"] for row in observation["samples"]] == list(range(10))
    assert len(browser.commands) == 2
    assert json.dumps("previewreward npc-template/npc-list/罗刹鬼") in browser.commands[0]
    assert f"clickid {actor_id}" in browser.commands[1]
    assert all(token not in "".join(browser.commands) for token in ("action=", "direction=", "frame=", "/sprite/"))


def test_atlas_response_rejects_wrong_static_or_dynamic_bytes():
    # Arrange
    module = load_module()
    digest = "a" * 64
    response = {"status": 200, "content_type": "image/png", "cache_control": "no-cache", "sha256": digest}

    # Act
    module.assert_atlas_response(response, digest, dynamic=True)

    # Assert
    with pytest.raises(AssertionError):
        module.assert_atlas_response({**response, "sha256": "b" * 64}, digest, dynamic=False)
    with pytest.raises(AssertionError):
        module.assert_atlas_response({**response, "cache_control": "max-age=3600"}, digest, dynamic=True)
