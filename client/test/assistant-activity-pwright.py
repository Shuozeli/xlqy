"""Pwright/CDP proof for the five independent original Assistant activities."""

from __future__ import annotations

import os
import argparse
import hashlib
import json
import subprocess
from pathlib import Path
from urllib.parse import urlencode

from gameplay_browser import GameBrowser
from gameplay_browser.driver import E2E_CHROME  # noqa: E402

ACCOUNT = "browser-hud-account"
CHARACTER = "助手甲"
PASSWORD = "dev"
R = "JSON.parse(window.xlqy_render())"
KIND_IDS = {"pickup": 0, "skin": 1, "gather": 2, "mine": 3, "combat": 4}
SOURCE_DEFAULT = {kind: True for kind in KIND_IDS}
SAVED_TARGET = {**SOURCE_DEFAULT, "mine": False}
SKILL_GROUPS = (("attack", 6), ("buff", 4))
EXPECTED_ATTACK_SKILLS = [
    {
        "quick_slot": (index + 1) % 10,
        "skill_id": "",
        "min_interval_ms": (index + 1) * 1_000,
        "disabled": False,
    }
    for index in range(6)
]
EXPECTED_SUPPORT_SKILLS = [
    {
        "quick_slot": (index + 7) % 10,
        "skill_id": "",
        # Assistant.dfm ComboBox81..84: 100..600 s for every support row.
        "min_interval_ms": (index + 1) * 100_000,
        "disabled": False,
    }
    for index in range(4)
]
EXPECTED_POINTER_ACTIONS = 74



def static_asset_base(backend_url: str) -> str:
    """Static origin of assets/ (XLQY_STATIC_ASSET_BASE, set by the Rust
    harness); the game server serves no art since db643371b."""
    return os.environ.get("XLQY_STATIC_ASSET_BASE", backend_url).rstrip("/")

def build_url(base_url: str, backend_url: str, ws_url: str) -> str:
    return (
        base_url.rstrip("/")
        + "/?"
        + urlencode(
            {
                "asset-base": static_asset_base(backend_url),
                "account": ACCOUNT,
                "password": PASSWORD,
                "char": CHARACTER,
                "debug-simulation": "1",
                "ws-url": ws_url,
                "server-http-base": backend_url.rstrip("/"),
            }
        )
    )


def activity_states(view: dict) -> dict[str, bool]:
    activities = view["assistant_config_ui"]["draft_activities"]
    states = {entry["kind"]: entry["enabled"] for entry in activities}
    assert set(states) == set(KIND_IDS), states
    return states


def assert_only_activity_changed(
    before: dict[str, bool], after: dict[str, bool], changed: str
) -> None:
    expected = dict(before)
    expected[changed] = not expected[changed]
    assert after == expected, {"changed": changed, "before": before, "after": after}


def skill_states(view: dict, group: str) -> list[dict]:
    key = "draft_attack_skills" if group == "attack" else "draft_support_skills"
    return [
        {
            "quick_slot": slot["quick_slot"],
            "skill_id": slot["skill_id"],
            "min_interval_ms": slot["min_interval_ms"],
            "disabled": slot["disabled"],
        }
        for slot in view["assistant_config_ui"][key]
    ]


def expected_skill_states(group: str) -> list[dict]:
    return EXPECTED_ATTACK_SKILLS if group == "attack" else EXPECTED_SUPPORT_SKILLS


def sprite_gate(view: dict) -> dict:
    gate = {
        "player_sprite_drawn": view["player"]["sprite_drawn"],
        "map_ready": view["map"]["ready"],
        "map_failed_textures": view["map"]["textures"]["failed"],
        "actor_sprites": view["actor_sprites"],
        "unavailable_actors": [
            {"id": actor["id"], "name": actor["name"]}
            for actor in view["entities"]
            if not actor["has_sprite"] or actor["rendered_as"] != "sprite"
        ],
    }
    assert gate["player_sprite_drawn"] is True, gate
    assert gate["map_ready"] is True and gate["map_failed_textures"] == 0, gate
    assert gate["actor_sprites"]["failed"] == 0, gate
    assert not gate["unavailable_actors"], gate
    return gate


def assess(evidence: dict) -> dict[str, bool]:
    checks = {
        "source_defaults_observed": evidence["initial"] == SOURCE_DEFAULT,
        "all_five_toggled_independently": set(evidence["independent_transitions"])
        == set(KIND_IDS),
        "target_saved": evidence["saved"] == SAVED_TARGET,
        "server_acknowledged": evidence["server_revision"] == 1,
        "reconnect_recovered": evidence["reconnected"] == SAVED_TARGET,
        "all_ten_skill_rows_exercised": len(evidence["skill_transitions"]) == 10
        and {(row["group"], row["index"]) for row in evidence["skill_transitions"]}
        == {(group, index) for group, count in SKILL_GROUPS for index in range(count)},
        "source_skill_profile_saved": evidence["saved_skills"]
        == {
            "attack": EXPECTED_ATTACK_SKILLS,
            "buff": EXPECTED_SUPPORT_SKILLS,
        },
        "source_skill_profile_recovered": evidence["reconnected_skills"]
        == evidence["saved_skills"],
        "real_pointer_only": len(evidence["pointer_actions"])
        == EXPECTED_POINTER_ACTIONS
        and all(
            action["driver"] == "real-pointer" for action in evidence["pointer_actions"]
        ),
        "render_gates_healthy": all(
            gate["player_sprite_drawn"]
            and gate["map_ready"]
            and gate["map_failed_textures"] == 0
            and gate["actor_sprites"]["failed"] == 0
            and not gate["unavailable_actors"]
            for gate in evidence["sprite_gates"]
        ),
    }
    if not all(checks.values()):
        raise AssertionError(checks)
    return checks


def sha256(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--base-url", required=True)
    parser.add_argument("--backend-url", required=True)
    parser.add_argument("--ws-url", required=True)
    parser.add_argument("--work-dir", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    options = parser.parse_args()
    options.work_dir = options.work_dir.resolve()
    options.out = options.out.resolve()
    assert not options.work_dir.exists(), "preserve prior Pwright state"
    assert not options.out.exists(), "preserve prior Assistant evidence"
    options.work_dir.mkdir(parents=True)
    options.out.mkdir(parents=True)

    subprocess.run([E2E_CHROME, "start"], check=True, capture_output=True, text=True)
    chrome = subprocess.run(
        [E2E_CHROME, "status"], check=True, capture_output=True, text=True
    ).stdout.strip()
    browser = GameBrowser(options.work_dir)
    url = build_url(options.base_url, options.backend_url, options.ws_url)
    evidence: dict[str, object] = {
        "status": "running",
        "scenario": "source-assistant-five-independent-activities",
        "url": url,
        "chrome": chrome,
        "pointer_actions": [],
        "independent_transitions": [],
        "skill_transitions": [],
        "sprite_gates": [],
        "screenshots": [],
    }
    opened = False
    try:
        # Arrange: the declarative account starts with all five source defaults
        # enabled. The production server owns config and persistence.
        browser.pw("open", url)
        opened = True
        browser.wait("window.xlqy_ready===true&&document.visibilityState==='visible'")
        browser.wait(
            "(()=>{const s=JSON.parse(window.xlqy_session_state()),r="
            + R
            + ";return s.screen==='Game'&&r.player.name==="
            + json.dumps(CHARACTER, ensure_ascii=False)
            + "&&r.assistant_config_ui?.initialized===true;})()"
        )
        browser.ready()
        evidence["websocket"] = browser.websocket_preflight()
        evidence["sprite_gates"].append(sprite_gate(browser.ev(R)))
        browser.click("hud.assistant-toggle")
        evidence["pointer_actions"].append(
            {"driver": "real-pointer", "target": "hud.assistant-toggle"}
        )
        browser.wait("JSON.parse(window.xlqy_ui_state()).open.includes('Assistant')")
        initial = activity_states(browser.ev(R))
        assert initial == SOURCE_DEFAULT, initial
        evidence["initial"] = initial

        # Act/Assert: toggle each activity away and back. Every intermediate
        # state must differ in exactly one named activity.
        for kind, kind_id in KIND_IDS.items():
            before = activity_states(browser.ev(R))
            browser.click(f"assistant.activity.{kind_id}.toggle")
            evidence["pointer_actions"].append(
                {
                    "driver": "real-pointer",
                    "target": f"assistant.activity.{kind_id}.toggle",
                }
            )
            browser.wait(
                "(()=>{const a="
                + R
                + ".assistant_config_ui.draft_activities.find(a=>a.kind==="
                + json.dumps(kind)
                + ");return a?.enabled==="
                + json.dumps(not before[kind])
                + ";})()"
            )
            changed = activity_states(browser.ev(R))
            assert_only_activity_changed(before, changed, kind)
            browser.click(f"assistant.activity.{kind_id}.toggle")
            evidence["pointer_actions"].append(
                {
                    "driver": "real-pointer",
                    "target": f"assistant.activity.{kind_id}.toggle",
                }
            )
            browser.wait(
                "(()=>{const a="
                + R
                + ".assistant_config_ui.draft_activities.find(a=>a.kind==="
                + json.dumps(kind)
                + ");return a?.enabled==="
                + json.dumps(before[kind])
                + ";})()"
            )
            assert activity_states(browser.ev(R)) == before
            evidence["independent_transitions"].append(kind)

        # Leave mining disabled, matching the comprehensive Assistant profile.
        browser.click("assistant.activity.3.toggle")
        evidence["pointer_actions"].append(
            {"driver": "real-pointer", "target": "assistant.activity.3.toggle"}
        )
        browser.wait(
            "!("
            + R
            + ".assistant_config_ui.draft_activities.find(a=>a.kind==='mine').enabled)"
        )
        assert activity_states(browser.ev(R)) == SAVED_TARGET

        # Act/Assert: the source page owns six attack rows and four support
        # rows. Drive each row's real popup, checkbox and interval combobox;
        # legacy skill ids must remain empty because rows bind F1-F10 keys.
        browser.click("assistant.tab.技能助手")
        evidence["pointer_actions"].append(
            {"driver": "real-pointer", "target": "assistant.tab.技能助手"}
        )
        browser.wait(
            "JSON.parse(window.xlqy_ui_state()).assistant.selected_tab==='技能助手'"
        )
        for group, count in SKILL_GROUPS:
            for index in range(count):
                target_slot = (
                    (index + 1) % 10 if group == "attack" else (index + 7) % 10
                )
                prefix = f"assistant.skill.{group}.{index}"
                browser.click(prefix + ".select")
                evidence["pointer_actions"].append(
                    {"driver": "real-pointer", "target": prefix + ".select"}
                )
                choice = prefix + f".choice.{target_slot}"
                browser.wait(
                    R
                    + ".ui_trace.nodes.some(n=>n.id==="
                    + json.dumps(choice)
                    + "&&n.visible&&n.rect)"
                )
                browser.click(choice)
                evidence["pointer_actions"].append(
                    {"driver": "real-pointer", "target": choice}
                )
                key = (
                    "draft_attack_skills"
                    if group == "attack"
                    else "draft_support_skills"
                )
                browser.wait(
                    R
                    + f".assistant_config_ui.{key}[{index}].quick_slot==={target_slot}"
                )

                for disabled in (True, False):
                    browser.click(prefix + ".toggle")
                    evidence["pointer_actions"].append(
                        {"driver": "real-pointer", "target": prefix + ".toggle"}
                    )
                    browser.wait(
                        R
                        + f".assistant_config_ui.{key}[{index}].disabled==="
                        + str(disabled).lower()
                    )

                interval_choice = index
                browser.click(prefix + ".interval.choices")
                evidence["pointer_actions"].append(
                    {
                        "driver": "real-pointer",
                        "target": prefix + ".interval.choices",
                    }
                )
                interval_target = prefix + f".interval.choice.{interval_choice}"
                browser.wait(
                    R
                    + ".ui_trace.nodes.some(n=>n.id==="
                    + json.dumps(interval_target)
                    + "&&n.visible&&n.rect)"
                )
                browser.click(interval_target)
                evidence["pointer_actions"].append(
                    {"driver": "real-pointer", "target": interval_target}
                )
                # Assistant.dfm ComboBox61..66 list 1..10 s and every support
                # row, the fourth included (ComboBox84, Assistant.dfm:865-882),
                # 100..600 s; the old 40 s fourth row was retired in b76947121.
                expected_interval = (
                    (index + 1) * 1_000 if group == "attack" else (index + 1) * 100_000
                )
                browser.wait(
                    R
                    + f".assistant_config_ui.{key}[{index}].min_interval_ms==="
                    + str(expected_interval)
                )
                actual = skill_states(browser.ev(R), group)[index]
                assert actual == expected_skill_states(group)[index], actual
                evidence["skill_transitions"].append(
                    {"group": group, "index": index, "state": actual}
                )

        browser.click("assistant.save")
        evidence["pointer_actions"].append(
            {"driver": "real-pointer", "target": "assistant.save"}
        )
        browser.wait(
            "(()=>{const c="
            + R
            + ".assistant_config_ui;return c.server_revision===1&&!c.dirty&&!c.saving;})()"
        )
        saved_view = browser.ev(R)
        evidence["saved"] = activity_states(saved_view)
        evidence["server_revision"] = saved_view["assistant_config_ui"][
            "server_revision"
        ]
        evidence["saved_skills"] = {
            group: skill_states(saved_view, group) for group, _ in SKILL_GROUPS
        }
        first = options.out / "01-saved.png"
        browser.pw("screenshot", "--filename", str(first))
        evidence["screenshots"].append({"file": first.name, "sha256": sha256(first)})

        # Act: create a fresh browser renderer against the same server-owned
        # account; the local editor must reconstruct the acknowledged profile.
        browser.pw("reload")
        browser.wait(
            "(()=>{const s=JSON.parse(window.xlqy_session_state()),r="
            + R
            + ";return s.screen==='Game'&&r.player.name==="
            + json.dumps(CHARACTER, ensure_ascii=False)
            + "&&r.player.sprite_drawn&&r.assistant_config_ui?.server_revision===1;})()"
        )
        browser.ready()
        evidence["sprite_gates"].append(sprite_gate(browser.ev(R)))
        reconnected_view = browser.ev(R)
        evidence["reconnected"] = activity_states(reconnected_view)
        evidence["reconnected_skills"] = {
            group: skill_states(reconnected_view, group) for group, _ in SKILL_GROUPS
        }
        second = options.out / "02-reconnected.png"
        browser.pw("screenshot", "--filename", str(second))
        evidence["screenshots"].append({"file": second.name, "sha256": sha256(second)})
        evidence["checks"] = assess(evidence)
        evidence["status"] = "passed"
    except Exception as error:
        evidence["status"] = "failed"
        evidence["error"] = str(error)
        try:
            evidence["failure"] = {
                "session": browser.ev("JSON.parse(window.xlqy_session_state())"),
                "render": browser.ev(R),
                "ui": browser.ev("JSON.parse(window.xlqy_ui_state())"),
            }
        except (
            subprocess.CalledProcessError,
            json.JSONDecodeError,
        ) as diagnostic_error:
            evidence["diagnostic_error"] = str(diagnostic_error)
        raise
    finally:
        if opened:
            try:
                browser.pw("close")
            except subprocess.CalledProcessError as close_error:
                evidence["close_error"] = str(close_error)
        (options.out / "report.json").write_text(
            json.dumps(evidence, ensure_ascii=False, indent=2) + "\n"
        )
        print(json.dumps({"status": evidence["status"]}, ensure_ascii=False))


if __name__ == "__main__":
    main()
