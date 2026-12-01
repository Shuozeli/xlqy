"""Complete original Assistant lifecycle through visible Pwright/CDP input."""

from __future__ import annotations

import argparse
import hashlib
import json
import subprocess
import time
from pathlib import Path
from urllib.parse import urlencode
from urllib.request import Request, urlopen

from assistant_source_form import validate_footer_geometry
from gameplay_browser import GameBrowser, static_asset_base
from gameplay_browser.driver import E2E_CHROME  # noqa: E402

ACCOUNT = "browser-hud-account"
CHARACTER = "助手甲"
PASSWORD = "dev"
R = "JSON.parse(window.xlqy_render())"
C = R + ".assistant_config_ui"
S = R + ".assistant_status_ui"
ACTIVITIES = (("pickup", 0), ("skin", 1), ("gather", 2), ("mine", 3), ("combat", 4))
FILTERS = (
    ("pickup", 0, ["铜钱", "红升散"]),
    ("combat", 4, ["花蝴蝶"]),
    ("gather", 2, ["药草"]),
    ("mine", 3, ["铁矿"]),
)
TABS = ("基本设置", "技能助手", "物品助手", "保护助手", "聊天助手", "任务助手", "过滤助手", "助手统计")
SKILL_GROUPS = (("attack", 6), ("buff", 4))
SOURCE_FIXTURE_QUICK_SKILLS = ("道家/符术/001", "道家/符术/003")


def sha256(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def build_url(base_url: str, backend_url: str, ws_url: str) -> str:
    return base_url.rstrip("/") + "/?" + urlencode(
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


def post(url: str) -> int:
    last_error: Exception | None = None
    for _ in range(4):
        try:
            with urlopen(Request(url, method="POST"), timeout=15) as response:
                response.read()
                return response.status
        except TimeoutError as error:
            last_error = error
            time.sleep(0.05)
    assert last_error is not None
    raise last_error


def settle(browser: GameBrowser) -> None:
    # Another task may legitimately share the dedicated Chrome process while
    # keeping its own Pwright state directory. Re-select this task's tab before
    # waiting for animation frames so a concurrent tab cannot freeze this
    # long-running controlled-clock proof in the background.
    browser.activate()


def click(browser: GameBrowser, identifier: str, actions: list[dict]) -> None:
    browser.activate()
    browser.click(identifier)
    settle(browser)
    actions.append({"driver": "real-pointer", "target": identifier})


def client_clock(browser: GameBrowser, command: str, milliseconds: int = 0) -> None:
    browser.activate()
    browser.ev(
        "(()=>{window.xlqy_time("
        + json.dumps(command)
        + ","
        + str(milliseconds)
        + ");return true;})()"
    )


def clock(browser: GameBrowser, backend_url: str, command: str, milliseconds: int = 0) -> None:
    before = None
    browser.ev("window.xlqy_time('advance',0);true")
    if command == "advance":
        before = browser.ev(R + ".timeline.seconds")
        suffix = f"/advance/{milliseconds}"
    else:
        suffix = f"/{command}"
    status = post(backend_url.rstrip("/") + "/debug/simulation" + suffix)
    assert status == 204, {"clock": command, "status": status}
    client_clock(browser, command, milliseconds)
    if command in {"pause", "resume"}:
        browser.wait(R + ".timeline.paused===" + str(command == "pause").lower())
    elif before is not None:
        expected = before + milliseconds / 1000
        browser.wait(f"Math.abs({R}.timeline.seconds-{expected})<0.0005")
    settle(browser)


def ensure_window(browser: GameBrowser, actions: list[dict], open_: bool) -> None:
    is_open = browser.ev("JSON.parse(window.xlqy_ui_state()).open.includes('Assistant')")
    if is_open != open_:
        click(browser, "hud.assistant-toggle", actions)
        browser.wait(
            "JSON.parse(window.xlqy_ui_state()).open.includes('Assistant')==="
            + str(open_).lower()
        )


def replace_memo(
    browser: GameBrowser,
    identifier: str,
    lines: list[str],
    actions: list[dict],
) -> None:
    click(browser, identifier, actions)
    # The memo takes keyboard focus a frame after the click (egui focus, then
    # the IME agent). Keys sent earlier miss it, so the select-all/delete was
    # lost and the new name was appended to the old one ("药草初级药草").
    browser.settle_paint()
    browser.wait("document.activeElement?.id==='xlqy-ime-agent'")
    browser.pw("press", "Meta+a")
    browser.pw("press", "Backspace")
    actions.extend(
        [
            {"driver": "real-keyboard", "target": identifier, "key": "Meta+a"},
            {"driver": "real-keyboard", "target": identifier, "key": "Backspace"},
        ]
    )
    # Evidence only: what the clear left in the draft filter, before typing.
    if identifier.startswith("assistant.filters.") and identifier.endswith(".lines"):
        row = int(identifier.split(".")[2])
        actions.append({
            "diagnostic": "after-select-all-backspace",
            "target": identifier,
            "draft_names": browser.ev(C + f".draft_activities[{row}].include_exact_names"),
            "focused": browser.ev("document.activeElement?.id||''"),
        })
    for index, line in enumerate(lines):
        if index:
            browser.pw("press", "Enter")
            actions.append({"driver": "real-keyboard", "target": identifier, "key": "Enter"})
        if line:
            browser.pw("type", line)
            actions.append({"driver": "real-keyboard", "target": identifier, "text": line})
    settle(browser)


def activity_states(view: dict, side: str = "draft") -> dict[str, bool]:
    return {
        row["kind"]: row["enabled"]
        for row in view["assistant_config_ui"][f"{side}_activities"]
    }


def filter_states(view: dict, side: str = "draft") -> dict[str, dict]:
    return {
        row["kind"]: {
            "enabled": row["name_filter_enabled"],
            "names": row["include_exact_names"],
        }
        for row in view["assistant_config_ui"][f"{side}_activities"]
        if row["kind"] in {kind for kind, _, _ in FILTERS}
    }


def skill_states(view: dict, group: str) -> list[dict]:
    key = "draft_attack_skills" if group == "attack" else "draft_support_skills"
    return [
        {
            "quick_slot": row["quick_slot"],
            "skill_id": row["skill_id"],
            "min_interval_ms": row["min_interval_ms"],
            "disabled": row["disabled"],
        }
        for row in view["assistant_config_ui"][key]
    ]


def sprite_gate(view: dict) -> dict:
    gate = {
        "player": view["player"]["sprite_drawn"],
        "map": view["map"]["ready"],
        "map_failed": view["map"]["textures"]["failed"],
        "actors": view["actor_sprites"],
        "unavailable": [
            {"id": entity["id"], "name": entity["name"]}
            for entity in view["entities"]
            if not entity["has_sprite"] or entity["rendered_as"] != "sprite"
        ],
    }
    assert gate["player"] and gate["map"] and gate["map_failed"] == 0, gate
    assert gate["actors"]["failed"] == 0 and not gate["unavailable"], gate
    return gate


def validate_source_fixture(view: dict) -> dict:
    """Fail before Assistant actions when the source-owned world was not loaded."""

    actual = {
        "player_name": view["player"]["name"],
        "quick_skill_ids": tuple(view["hud"]["quick_skill_ids"][:2]),
    }
    expected = {
        "player_name": CHARACTER,
        "quick_skill_ids": SOURCE_FIXTURE_QUICK_SKILLS,
    }
    if actual != expected:
        raise AssertionError({"source_fixture": {"expected": expected, "actual": actual}})
    return actual


def no_overflow(view: dict) -> bool:
    for node in view.get("ui_trace", {}).get("nodes", []):
        size = node.get("components", {}).get("text_layout_size")
        rect = node.get("rect")
        if (
            node.get("visible")
            and node.get("components", {}).get("text_present")
            and size
            and rect
            and (size[0] > rect["width"] or size[1] > rect["height"])
        ):
            return False
    return True


def checkpoint(browser: GameBrowser, out: Path, identifier: str, evidence: dict) -> dict:
    settle(browser)
    view = browser.ev(R)
    path = out / f"{identifier}.png"
    browser.pw("screenshot", "--filename", str(path))
    row = {
        "id": identifier,
        "screenshot": {"file": path.name, "sha256": sha256(path)},
        "status": view["assistant_status_ui"],
        "config": view["assistant_config_ui"],
        "player": view["player"],
        "inventory": view["inventory_state"],
        "skill_events": view["skill_presentation_events"],
        "overflow_free": no_overflow(view),
    }
    evidence["checkpoints"].append(row)
    return view


def expected_skills(group: str) -> list[dict]:
    count = 6 if group == "attack" else 4
    return [
        {
            "quick_slot": index if group == "attack" else index + 6,
            "skill_id": "",
            # Assistant.dfm ComboBox81..84 all list 100..600 s, including the
            # fourth support row (b76947121, Assistant.dfm:865-882).
            "min_interval_ms": (
                (index + 1) * 1_000 if group == "attack" else (index + 1) * 100_000
            ),
            "disabled": False,
        }
        for index in range(count)
    ]


def assess(evidence: dict) -> dict[str, bool]:
    checkpoints = {row["id"]: row for row in evidence["checkpoints"]}
    target_profile = {
        "pickup": True,
        "skin": True,
        "gather": True,
        "mine": False,
        "combat": True,
    }
    expected_filters = {
        kind: {"enabled": True, "names": names} for kind, _, names in FILTERS
    }
    combat_binding = evidence["combat_binding"]
    combat_authority = evidence["combat_authority"]
    selected_combat_slot = evidence["saved_skills"]["attack"][0]["quick_slot"]
    checks = {
        "all_eight_tabs_real_pointer": evidence["tabs"] == list(TABS),
        "all_five_activities_independent": evidence["activity_transitions"]
        == [kind for kind, _ in ACTIVITIES],
        "four_original_filters_saved": evidence["saved_filters"] == expected_filters,
        "ten_original_skill_rows_saved": evidence["saved_skills"]
        == {group: expected_skills(group) for group, _ in SKILL_GROUPS},
        "selected_quick_slot_binding_released": combat_binding["quick_slot"]
        == selected_combat_slot
        and bool(combat_binding["skill_id"])
        and combat_binding["skill_id"] in evidence["combat_released_skill_ids"],
        "selected_quick_slot_binding_authoritative_hit": combat_authority[
            "player_id"
        ]
        == f"entity/player/{CHARACTER}"
        and bool(combat_authority["target_id"])
        and combat_authority["skill_id"] == combat_binding["skill_id"]
        and combat_authority["accepted"]
        and combat_authority["resolved"]
        and 1 in combat_authority["result_codes"]
        and bool({3, 5}.intersection(combat_authority["result_codes"])),
        "revision_one_acknowledged": evidence["revisions"][0] == 1,
        "stale_config_rejected_and_reloaded": evidence["conflict"]["visible"]
        and evidence["conflict"]["recovered"],
        "combat_target_motion_skill_and_kill": all(evidence["combat"].values()),
        "duplicate_start_rejected": evidence["duplicate_start_reason"]
        == "already-running",
        "user_stop_accepted": evidence["user_stop_reason"] == "user_requested",
        "gather_target_and_reward": evidence["gather"]["target"]
        and evidence["gather"]["reward"],
        "revision_three_profile_restored": evidence["revisions"][-1] == 3
        and evidence["restored_profile"] == target_profile,
        "manual_ground_run_preserved": evidence["manual_run"]["before"]["running"]
        and evidence["manual_run"]["after"]["running"]
        and evidence["manual_run"]["after"]["run_id"]
        == evidence["manual_run"]["before"]["run_id"]
        and evidence["manual_run"]["after"]["runtime_revision"]
        == evidence["manual_run"]["before"]["runtime_revision"]
        and evidence["manual_run"]["after"]["stop_reason"] != "manual_override"
        and evidence["manual_stop_reason"] == "user_requested",
        "close_button_closed": evidence["closed"] is True,
        "reload_recovered_complete_config": evidence["reloaded"]["revision"] == 3
        and evidence["reloaded"]["activities"] == target_profile
        and evidence["reloaded"]["filters"] == expected_filters
        and evidence["reloaded"]["skills"] == evidence["saved_skills"],
        "real_inputs_only_for_visible_controls": evidence["actions"]
        and all(
            row["driver"] in {"real-pointer", "real-keyboard"}
            for row in evidence["actions"]
            # 48ee33b68 interleaves `diagnostic` evidence rows; they drive nothing.
            if "diagnostic" not in row
        ),
        "render_and_layout_gates": all(
            gate["player"]
            and gate["map"]
            and gate["map_failed"] == 0
            and gate["actors"]["failed"] == 0
            and not gate["unavailable"]
            for gate in evidence["sprite_gates"]
        )
        and all(row["overflow_free"] for row in checkpoints.values()),
        "assistant_footer_matches_original_declaration": evidence[
            "source_footer_geometry"
        ]["source_exact"]
        and evidence["source_footer_geometry"]["source_relative_positions"],
    }
    if not all(checks.values()):
        raise AssertionError(checks)
    return checks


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
    assert not options.out.exists(), "preserve prior complete Assistant evidence"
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
        "scenario": "complete-original-assistant-pwright-flatbuffers",
        "url": url,
        "chrome": chrome,
        "actions": [],
        "tabs": [],
        "activity_transitions": [],
        "skill_transitions": [],
        "checkpoints": [],
        "sprite_gates": [],
        "revisions": [],
        "fixture_commands": [],
    }
    opened = False
    clock_paused = False
    try:
        # Arrange: enter the source-owned deterministic account and fail before
        # any Assistant action when the map, player or another actor is broken.
        browser.pw("open", url)
        opened = True
        browser.wait("window.xlqy_ready===true&&document.visibilityState==='visible'")
        browser.wait(
            "(()=>{const s=JSON.parse(window.xlqy_session_state()),r="
            + R
            + ";return s.screen==='Game'&&r.player.name==="
            + json.dumps(CHARACTER, ensure_ascii=False)
            + "&&r.assistant_config_ui?.initialized&&r.assistant_status_ui?.synchronized;})()"
        )
        browser.ready()
        evidence["source_fixture"] = validate_source_fixture(browser.ev(R))
        evidence["websocket"] = browser.websocket_preflight()
        browser.ev("window.xlqy_debug?.(true);true")
        clock(browser, options.backend_url, "pause")
        clock_paused = True
        evidence["sprite_gates"].append(sprite_gate(browser.ev(R)))
        ensure_window(browser, evidence["actions"], True)
        evidence["source_footer_geometry"] = validate_footer_geometry(
            browser.ev(R + ".ui_trace.nodes")
        )
        checkpoint(browser, options.out, "00-initial", evidence)

        # Act/Assert: visit every original page through its actual tab.
        for title in TABS:
            click(browser, f"assistant.tab.{title}", evidence["actions"])
            browser.wait(
                "JSON.parse(window.xlqy_ui_state()).assistant.selected_tab==="
                + json.dumps(title, ensure_ascii=False)
            )
            evidence["tabs"].append(title)
        click(browser, "assistant.tab.基本设置", evidence["actions"])

        # Each source activity must toggle without changing any neighbour.
        initial = activity_states(browser.ev(R))
        assert all(initial.values()), initial
        for kind, code in ACTIVITIES:
            before = activity_states(browser.ev(R))
            click(browser, f"assistant.activity.{code}.toggle", evidence["actions"])
            browser.wait(
                C
                + f".draft_activities.find(a=>a.kind==='{kind}').enabled==="
                + str(not before[kind]).lower()
            )
            changed = activity_states(browser.ev(R))
            expected = dict(before)
            expected[kind] = not before[kind]
            assert changed == expected, {"kind": kind, "before": before, "after": changed}
            click(browser, f"assistant.activity.{code}.toggle", evidence["actions"])
            browser.wait(
                C
                + f".draft_activities.find(a=>a.kind==='{kind}').enabled==="
                + str(before[kind]).lower()
            )
            assert activity_states(browser.ev(R)) == before
            evidence["activity_transitions"].append(kind)
        click(browser, "assistant.activity.3.toggle", evidence["actions"])

        # Four original GroupBox/Memo filters retain exact line identity.
        click(browser, "assistant.tab.过滤助手", evidence["actions"])
        for kind, code, names in FILTERS:
            config = browser.ev(C)
            current = next(row for row in config["draft_activities"] if row["kind"] == kind)
            if not current["name_filter_enabled"]:
                click(browser, f"assistant.filters.{code}.enabled", evidence["actions"])
            replace_memo(
                browser,
                f"assistant.filters.{code}.lines",
                names,
                evidence["actions"],
            )
            browser.wait(
                "JSON.stringify("
                + C
                + f".draft_activities.find(a=>a.kind==='{kind}').include_exact_names)"
                + "===JSON.stringify("
                + json.dumps(names, ensure_ascii=False)
                + ")"
            )
        checkpoint(browser, options.out, "01-filters", evidence)

        # All source F1-F10 rows exercise selection, enable and interval menus.
        click(browser, "assistant.tab.技能助手", evidence["actions"])
        for group, count in SKILL_GROUPS:
            for index in range(count):
                prefix = f"assistant.skill.{group}.{index}"
                target_slot = index if group == "attack" else index + 6
                click(browser, prefix + ".select", evidence["actions"])
                browser.wait(
                    R
                    + ".ui_trace.nodes.some(n=>n.id==="
                    + json.dumps(prefix + f".choice.{target_slot}")
                    + "&&n.visible&&n.rect)"
                )
                click(browser, prefix + f".choice.{target_slot}", evidence["actions"])
                key = "draft_attack_skills" if group == "attack" else "draft_support_skills"
                browser.wait(C + f".{key}[{index}].quick_slot==={target_slot}")
                for disabled in (True, False):
                    click(browser, prefix + ".toggle", evidence["actions"])
                    browser.wait(
                        C
                        + f".{key}[{index}].disabled==="
                        + str(disabled).lower()
                    )
                click(browser, prefix + ".interval.choices", evidence["actions"])
                browser.wait(
                    R
                    + ".ui_trace.nodes.some(n=>n.id==="
                    + json.dumps(prefix + f".interval.choice.{index}")
                    + "&&n.visible&&n.rect)"
                )
                click(browser, prefix + f".interval.choice.{index}", evidence["actions"])
                expected = expected_skills(group)[index]
                browser.wait(
                    C
                    + f".{key}[{index}].min_interval_ms==={expected['min_interval_ms']}"
                )
                actual = skill_states(browser.ev(R), group)[index]
                assert actual == expected, actual
                evidence["skill_transitions"].append({"group": group, "index": index})
        checkpoint(browser, options.out, "02-skills", evidence)

        # Save revision 1 through the source Apply button.
        click(browser, "assistant.save", evidence["actions"])
        browser.wait(C + ".server_revision===1&&!" + C + ".dirty&&!" + C + ".saving")
        saved = browser.ev(R)
        evidence["revisions"].append(saved["assistant_config_ui"]["server_revision"])
        evidence["saved_filters"] = filter_states(saved, "saved")
        evidence["saved_skills"] = {
            group: skill_states(saved, group) for group, _ in SKILL_GROUPS
        }
        selected_combat_slot = evidence["saved_skills"]["attack"][0]["quick_slot"]
        assert isinstance(selected_combat_slot, int)
        evidence["combat_binding"] = {
            "quick_slot": selected_combat_slot,
            "skill_id": saved["hud"]["quick_skill_ids"][selected_combat_slot],
        }
        checkpoint(browser, options.out, "03-saved", evidence)

        # A debug-only stale revision is the negative Arrange. Recovery itself
        # must happen through the visible source Reload button.
        ensure_window(browser, evidence["actions"], True)
        browser.ev("window.xlqy_cmd('assistantconfigstale');true")
        evidence["fixture_commands"].append("assistantconfigstale")
        browser.wait(C + ".conflict===true&&!" + C + ".saving")
        conflict = browser.ev(C)
        reload_visible = browser.ev(
            R + ".ui_trace.nodes.some(n=>n.id==='assistant.reload'&&n.visible&&n.rect)"
        )
        click(browser, "assistant.reload", evidence["actions"])
        browser.wait("!" + C + ".conflict&&!" + C + ".dirty&&" + C + ".base_revision===1")
        evidence["conflict"] = {
            "visible": conflict["conflict"] and reload_visible,
            "recovered": not browser.ev(C + ".conflict"),
        }
        checkpoint(browser, options.out, "04-conflict-reloaded", evidence)

        # Start through the visible button and require the complete production
        # target -> motion -> skill presentation -> corpse pipeline.
        combat_history_baseline = browser.ev(
            "JSON.parse(window.xlqy_action_history(0)).latest"
        )
        click(browser, "assistant.start", evidence["actions"])
        browser.wait(S + ".running===true")
        combat = {"target": False, "motion": False, "skill": False, "corpse": False, "statistics": False}
        released_skill_ids: set[str] = set()
        for _ in range(200):
            clock(browser, options.backend_url, "advance", 100)
            view = browser.ev(R)
            combat["target"] |= view["assistant_status_ui"].get("target_name") == "花蝴蝶"
            combat["motion"] |= (view["player"].get("server_motion") or {}).get("source") == "assistant"
            combat["skill"] |= any(
                row["skill_id"] == "道家/符术/001" and row["kind"] in {"preparing", "released"}
                for row in view["skill_presentation_events"]
            )
            released_skill_ids.update(
                row["skill_id"]
                for row in view["skill_presentation_events"]
                if row["kind"] == "released" and row["skill_id"]
            )
            combat["corpse"] |= any(
                row["name"] == "花蝴蝶" and row["kind"] == "corpse" and row["hp"] == 0
                for row in view["entities"]
            )
            if all(value for key, value in combat.items() if key != "statistics"):
                break
        assert all(value for key, value in combat.items() if key != "statistics"), combat
        corpse = next(
            (
                row
                for row in view["entities"]
                if row["name"] == "花蝴蝶"
                and row["kind"] == "corpse"
                and row["hp"] == 0
            ),
            None,
        )
        corpse_id = corpse["id"] if corpse else ""
        action_history = browser.ev(
            "JSON.parse(window.xlqy_action_history("
            + str(combat_history_baseline)
            + "))"
        )
        player_id = f"entity/player/{CHARACTER}"
        binding_skill_id = evidence["combat_binding"]["skill_id"]
        authoritative_events = [
            row
            for row in action_history["events"]
            if row["actor_id"] == player_id
            and row["target_id"] == corpse_id
            and row["skill_id"] == binding_skill_id
            and row["kind_code"] == 2
        ]
        authority_result_codes = sorted(
            {row["result_code"] for row in authoritative_events}
        )
        evidence["combat_authority"] = {
            "history_baseline": combat_history_baseline,
            "player_id": player_id,
            "target_id": corpse_id,
            "skill_id": binding_skill_id,
            "accepted": 1 in authority_result_codes,
            "resolved": bool({3, 5}.intersection(authority_result_codes)),
            "result_codes": authority_result_codes,
            "event_seqs": [row["seq"] for row in authoritative_events],
        }
        ensure_window(browser, evidence["actions"], True)
        click(browser, "assistant.tab.助手统计", evidence["actions"])
        click(browser, "assistant.statistics.refresh", evidence["actions"])
        browser.wait(S + ".statistics.kills>=1")
        view = browser.ev(R)
        combat["statistics"] = any(
            row["name"] == "花蝴蝶" and row["amount"] >= 1
            for row in view["assistant_status_ui"]["statistics"]["named_kills"]
        )
        evidence["combat"] = combat
        evidence["combat_released_skill_ids"] = sorted(released_skill_ids)
        checkpoint(browser, options.out, "05-combat", evidence)

        browser.ev("window.xlqy_cmd('assistantstartserver');true")
        evidence["fixture_commands"].append("assistantstartserver")
        browser.wait(S + ".last_control_reason==='already-running'")
        evidence["duplicate_start_reason"] = browser.ev(S + ".last_control_reason")
        click(browser, "assistant.stop", evidence["actions"])
        browser.wait(S + ".phase==='idle'&&" + S + ".stop_reason==='user_requested'")
        evidence["user_stop_reason"] = browser.ev(S + ".stop_reason")

        # Save gather-only revision 2 and prove the source five-second action
        # changes the authoritative bag, not only the Assistant status label.
        ensure_window(browser, evidence["actions"], True)
        click(browser, "assistant.tab.基本设置", evidence["actions"])
        for code in (0, 1, 4):
            click(browser, f"assistant.activity.{code}.toggle", evidence["actions"])
        click(browser, "assistant.tab.过滤助手", evidence["actions"])
        replace_memo(browser, "assistant.filters.2.lines", ["初级药草"], evidence["actions"])
        click(browser, "assistant.save", evidence["actions"])
        browser.wait(C + ".server_revision===2&&!" + C + ".dirty")
        evidence["revisions"].append(2)
        ensure_window(browser, evidence["actions"], True)
        bag_before = json.dumps(browser.ev(R + ".inventory_state.bag"), sort_keys=True)
        click(browser, "assistant.start", evidence["actions"])
        browser.wait(S + ".running===true")
        gather = {"target": False, "reward": False}
        for _ in range(400):
            clock(browser, options.backend_url, "advance", 100)
            view = browser.ev(R)
            gather["target"] |= view["assistant_status_ui"].get("target_name") == "初级药草"
            gather["reward"] |= json.dumps(view["inventory_state"]["bag"], sort_keys=True) != bag_before
            if all(gather.values()):
                break
        assert all(gather.values()), gather
        evidence["gather"] = gather
        checkpoint(browser, options.out, "06-gather", evidence)
        ensure_window(browser, evidence["actions"], True)
        click(browser, "assistant.stop", evidence["actions"])
        browser.wait(S + ".phase==='idle'&&" + S + ".stop_reason==='user_requested'")

        # Restore the complete profile as revision 3, then prove ordinary
        # world movement keeps the source RunCheck active. Explicit Stop is
        # still the authoritative way to end this Assistant run.
        ensure_window(browser, evidence["actions"], True)
        click(browser, "assistant.tab.基本设置", evidence["actions"])
        for code in (0, 1, 4):
            click(browser, f"assistant.activity.{code}.toggle", evidence["actions"])
        click(browser, "assistant.tab.过滤助手", evidence["actions"])
        replace_memo(browser, "assistant.filters.2.lines", ["药草"], evidence["actions"])
        click(browser, "assistant.save", evidence["actions"])
        browser.wait(C + ".server_revision===3&&!" + C + ".dirty")
        evidence["revisions"].append(3)
        evidence["restored_profile"] = activity_states(browser.ev(R), "saved")
        ensure_window(browser, evidence["actions"], True)
        click(browser, "assistant.start", evidence["actions"])
        browser.wait(S + ".running===true")
        before_walk = browser.ev(S)
        clock(browser, options.backend_url, "advance", 200)
        browser.ev("window.xlqy_cmd('walk 7300 5488');true")
        evidence["fixture_commands"].append("walk 7300 5488")
        browser.wait(S + ".running===true")
        evidence["manual_run"] = {"before": before_walk, "after": browser.ev(S)}
        checkpoint(browser, options.out, "07-manual-run-preserved", evidence)
        ensure_window(browser, evidence["actions"], True)
        click(browser, "assistant.stop", evidence["actions"])
        browser.wait(S + ".phase==='idle'&&" + S + ".stop_reason==='user_requested'")
        evidence["manual_stop_reason"] = browser.ev(S + ".stop_reason")

        ensure_window(browser, evidence["actions"], True)
        click(browser, "assistant.close", evidence["actions"])
        browser.wait("!JSON.parse(window.xlqy_ui_state()).open.includes('Assistant')")
        evidence["closed"] = True

        # Assert: a fresh renderer recovers revision 3 and the entire profile.
        clock(browser, options.backend_url, "resume")
        clock_paused = False
        browser.pw("reload")
        browser.wait(
            "(()=>{const s=JSON.parse(window.xlqy_session_state()),r="
            + R
            + ";return s.screen==='Game'&&r.player.name==="
            + json.dumps(CHARACTER, ensure_ascii=False)
            + "&&r.player.sprite_drawn&&r.assistant_config_ui?.server_revision===3;})()"
        )
        browser.ready()
        evidence["sprite_gates"].append(sprite_gate(browser.ev(R)))
        reloaded = browser.ev(R)
        evidence["reloaded"] = {
            "revision": reloaded["assistant_config_ui"]["server_revision"],
            "activities": activity_states(reloaded, "saved"),
            "filters": filter_states(reloaded, "saved"),
            "skills": {group: skill_states(reloaded, group) for group, _ in SKILL_GROUPS},
        }
        ensure_window(browser, evidence["actions"], True)
        checkpoint(browser, options.out, "08-reloaded", evidence)
        evidence["checks"] = assess(evidence)
        evidence["status"] = "passed"
    except Exception as error:
        evidence["status"] = "failed"
        evidence["error"] = repr(error)
        try:
            evidence["failure"] = {
                "session": browser.ev("JSON.parse(window.xlqy_session_state())"),
                "render": browser.ev(R),
                "ui": browser.ev("JSON.parse(window.xlqy_ui_state())"),
                "visibility": browser.ev("document.visibilityState"),
            }
            checkpoint(browser, options.out, "failure", evidence)
        except Exception as diagnostic_error:  # noqa: BLE001
            evidence["diagnostic_error"] = repr(diagnostic_error)
        raise
    finally:
        if clock_paused:
            try:
                clock(browser, options.backend_url, "resume")
            except Exception as resume_error:  # noqa: BLE001
                evidence["resume_error"] = repr(resume_error)
        (options.out / "report.json").write_text(
            json.dumps(evidence, ensure_ascii=False, indent=2) + "\n"
        )
        if opened:
            try:
                browser.pw("close")
            except Exception as close_error:  # noqa: BLE001
                evidence["close_error"] = repr(close_error)
        print(json.dumps({"status": evidence["status"]}, ensure_ascii=False))


if __name__ == "__main__":
    main()
