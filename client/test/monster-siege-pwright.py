"""Run the source two-player monster-siege activity through Pwright."""

from __future__ import annotations

import os
import argparse
import json
import re
import subprocess
from pathlib import Path
from urllib.parse import urlencode
from urllib.request import Request, urlopen

from gameplay_browser import GameBrowser
from gameplay_browser.driver import E2E_CHROME  # noqa: E402

R = "JSON.parse(window.xlqy_render())"
LEADER = ("monster-siege-leader-account", "攻城队长", "2")
MEMBER = ("monster-siege-member-account", "攻城队员", "0")
REWARDS = {
    "鬼兵头目": {
        "leader": {"exp": 800_001, "numen": 1_000},
        # 160000 script share + the 独享 teammate kill share: 5% of the
        # 1-exp kill is 0, raised to 1 like every source AddSpcFightExp
        # award (GameMain.cpp:14363-14364, 7b714bc6e).
        "member": {"exp": 160_001, "numen": 0},
    },
    "鬼王分身": {
        "leader": {"exp": 1_000_509, "numen": 1_001},
        "member": {"exp": 200_025, "numen": 0},
    },
    "鬼王刀兵": {
        "leader": {"exp": 500_404, "numen": 1_001},
        "member": {"exp": 100_020, "numen": 0},
    },
}
# What the automatic recycling pays at most for the piece of one kill
# (data/v3/equipment_rules.json, up to 宝器).
RECYCLED_NUMEN = 10
SOURCE_BASIC_ATTACK_APPROACH_X = 64
SOURCE_BASIC_ATTACK_APPROACH_Y = 32
# Since 8233fb767 a click whose route FindPath refuses (EndObst && Length == 1,
# an occupied neighbour cell) swings from where the actor stands, as
# KmNpc::DoRun calls DoWithObject; the server's physical-hit rectangle bounds it.
SOURCE_PHYSICAL_HIT_RANGE_X = 128
SOURCE_PHYSICAL_HIT_RANGE_Y = 64



def static_asset_base(backend_url: str) -> str:
    """Static origin of assets/ (XLQY_STATIC_ASSET_BASE, set by the Rust
    harness); the game server serves no art since db643371b."""
    return os.environ.get("XLQY_STATIC_ASSET_BASE", backend_url).rstrip("/")

def build_url(
    base_url: str,
    backend_url: str,
    ws_url: str,
    identity: tuple[str, str, str],
) -> str:
    account, character, profession = identity
    return base_url.rstrip("/") + "/?" + urlencode(
        {
            "asset-base": static_asset_base(backend_url),
            "account": account,
            "password": "dev",
            "char": character,
            "profession": profession,
            "debug-simulation": "1",
            "ws-url": ws_url,
            "server-http-base": backend_url.rstrip("/"),
        }
    )


def post(endpoint: str, params: dict[str, object] | None = None) -> int:
    suffix = "?" + urlencode(params) if params else ""
    with urlopen(Request(endpoint + suffix, method="POST"), timeout=30) as response:
        response.read()
        return response.status


def foreground(browser: GameBrowser) -> None:
    state = json.loads((browser.work_dir / ".pwright" / "state.json").read_text())
    tab = state.get("active_tab")
    assert tab, "Pwright task state has no active tab"
    browser.pw("tab-select", tab)
    browser.wait("document.visibilityState==='visible'")


def rendered(browser: GameBrowser) -> dict:
    return browser.ev(R)


def open_player(
    browser: GameBrowser,
    base_url: str,
    backend_url: str,
    ws_url: str,
    identity: tuple[str, str, str],
) -> dict:
    url = build_url(base_url, backend_url, ws_url, identity)
    browser.pw("open", url)
    browser.wait(
        "(()=>{const s=JSON.parse(window.xlqy_session_state()),r="
        + R
        + ";return s.screen==='Game'&&r.player.name==="
        + json.dumps(identity[1], ensure_ascii=False)
        + ";})()"
    )
    browser.ready()
    browser.ev("window.xlqy_debug?.(true);true")
    return {"url": url, "websocket": browser.websocket_preflight()}


def currencies(browser: GameBrowser) -> dict[str, int]:
    return browser.ev(
        "(()=>{const c="
        + R
        + ".character_state;return {exp:c.exp,numen:c.numen};})()"
    )


def delta(before: dict[str, int], after: dict[str, int]) -> dict[str, int]:
    return {key: after[key] - before[key] for key in before}


def inside_source_basic_attack_approach(
    position: list[int] | tuple[int, int], enemy: dict
) -> bool:
    """Match the original client's strict pre-AttackObject approach rectangle."""
    return (
        abs(enemy["authoritative_world_x"] - position[0])
        < SOURCE_BASIC_ATTACK_APPROACH_X
        and abs(enemy["authoritative_world_y"] - position[1])
        < SOURCE_BASIC_ATTACK_APPROACH_Y
    )


def inside_source_physical_hit_range(
    position: list[int] | tuple[int, int], enemy: dict
) -> bool:
    """The inclusive 128x64 rectangle a stand-and-swing attack must be inside."""
    return (
        abs(enemy["authoritative_world_x"] - position[0]) <= SOURCE_PHYSICAL_HIT_RANGE_X
        and abs(enemy["authoritative_world_y"] - position[1]) <= SOURCE_PHYSICAL_HIT_RANGE_Y
    )


def gate(browser: GameBrowser, expected_names: tuple[str, ...] = ()) -> dict:
    view = rendered(browser)
    entities = [
        {
            "id": entity["id"],
            "name": entity["name"],
            "kind": entity["kind"],
            "rendered_as": entity["rendered_as"],
        }
        for entity in view["entities"]
        if entity["name"] in expected_names
    ]
    assert view["player"]["sprite_drawn"], view["player"]
    assert view["map"]["ready"] and view["map"]["textures"]["failed"] == 0
    assert view["actor_sprites"]["failed"] == 0, view["actor_sprites"]
    for name in expected_names:
        assert any(
            entity["name"] == name and entity["rendered_as"] == "sprite"
            for entity in entities
        ), (name, entities)
    return {
        "map_ready": view["map"]["ready"],
        "failed_textures": view["map"]["textures"]["failed"],
        "actor_sprites": view["actor_sprites"],
        "entities": entities,
    }


def setup_team(leader: GameBrowser, member: GameBrowser, actions: list[dict]) -> None:
    foreground(leader)
    # Since f99c407b0 (SOC-07, source InviteJoinTeam) an invite needs a team
    # the inviter already leads; no team is created implicitly. The leader
    # presses 新建队伍 in the 组队 window first, as a player does.
    leader.click("hud.action.team")
    leader.wait("JSON.parse(window.xlqy_ui_state()).open.includes('Team')")
    leader.click("team.action.0")
    leader.wait(R + ".team_state.is_leader===true")
    actions.extend(
        [
            {"driver": "real-pointer", "role": "leader", "target": "hud.action.team"},
            {"driver": "real-pointer", "role": "leader", "target": "team.action.0"},
        ]
    )
    leader.click("hud.action.interact")
    leader.wait(
        "(()=>{const p="
        + R
        + ".window.nearby?.players??[];return p.some(x=>x.name==='攻城队员');})()"
    )
    players = leader.ev(R + ".window.nearby.players")
    index = next(index for index, player in enumerate(players) if player["name"] == "攻城队员")
    leader.click(f"nearby.player.{index}")
    leader.wait(
        R
        + f".window.nearby.players[{index}].selected===true"
    )
    leader.click("nearby.action.0")
    leader.wait(
        "(()=>{const r="
        + R
        + ";return r.team_state.is_leader===true"
        + "&&r.team_state.members.some(m=>m.name==='攻城队长'&&m.is_leader===true);})()"
    )
    actions.extend(
        [
            {"driver": "real-pointer", "role": "leader", "target": "hud.action.interact"},
            {"driver": "real-pointer", "role": "leader", "target": f"nearby.player.{index}"},
            {"driver": "real-pointer", "role": "leader", "target": "nearby.action.0"},
        ]
    )
    foreground(member)
    member.wait(
        R
        + ".window.message_tip?.kind==='team-invitation'&&"
        + R
        + ".window.message_tip?.actor==='攻城队长'"
    )
    member.click("message-tip.accept")
    actions.append(
        {"driver": "real-pointer", "role": "member", "target": "message-tip.accept"}
    )
    member.wait(R + ".window.message_tip==null")
    foreground(leader)
    leader.wait(R + ".team_state.members.length===2")
    foreground(member)
    member.wait(R + ".team_state.members.length===2")


def client_clock(browser: GameBrowser, command: str, milliseconds: int = 0) -> None:
    browser.ev(
        "(()=>{window.xlqy_time("
        + json.dumps(command)
        + ","
        + str(milliseconds)
        + ");return true;})()"
    )


def pause(backend_url: str, *browsers: GameBrowser) -> None:
    assert post(backend_url.rstrip("/") + "/debug/simulation/pause") == 204
    for browser in browsers:
        client_clock(browser, "pause")


def advance(
    backend_url: str,
    milliseconds: int,
    *browsers: GameBrowser,
) -> None:
    assert post(
        backend_url.rstrip("/") + f"/debug/simulation/advance/{milliseconds}"
    ) == 204
    for browser in browsers:
        client_clock(browser, "advance", milliseconds)


def wave_observation(browser: GameBrowser) -> dict:
    view = rendered(browser)
    counts = {
        name: sum(
            entity["kind"] == "enemy" and entity["name"] == name
            for entity in view["entities"]
        )
        for name in ("鬼兵头目", "鬼兵精锐")
    }
    chat = [row["text"] for row in view["chat"]]
    return {"counts": counts, "chat": chat, "gate": gate(browser, ("鬼兵头目", "鬼兵精锐"))}


def wait_wave(browser: GameBrowser) -> dict:
    browser.pw(
        "wait-until",
        "(()=>{const e="
        + R
        + ".entities;return e.filter(x=>x.kind==='enemy'&&x.name==='鬼兵头目').length===1"
        + "&&e.filter(x=>x.kind==='enemy'&&x.name==='鬼兵精锐').length===9;})()",
        "--timeout",
        "180000",
    )
    # The wave arrives as typed NPC events before its on-demand actor sheets
    # finish loading (rendered_as 'dot' until then): wait for the art, then
    # gate it, instead of judging the first frame after the spawn.
    browser.pw(
        "wait-until",
        "(()=>{const w="
        + R
        + ".entities.filter(x=>x.kind==='enemy'&&(x.name==='鬼兵头目'||x.name==='鬼兵精锐'));"
        + "return w.length===10&&w.every(x=>x.rendered_as==='sprite');})()",
        "--timeout",
        "60000",
    )
    return wave_observation(browser)


def arrange_head(leader: GameBrowser, backend_url: str) -> None:
    position = rendered(leader)["player"]["confirmed"]
    common = {"map": "杭州城", "name": "鬼兵头目"}
    assert post(
        backend_url.rstrip("/") + "/debug/simulation/combat/showcase",
        {**common, "x": position[0] + 400, "y": position[1], "count": 1, "reset": "true"},
    ) in (200, 204)
    assert post(
        backend_url.rstrip("/") + "/debug/simulation/combat/relocate",
        {**common, "index": 0, "x": position[0] + 64, "y": position[1]},
    ) in (200, 204)
    # The reset removes the wave's own head and spawns another one. Until the
    # page has that update it still lists the old head, or none at all, and a
    # click then goes to an enemy the server no longer has.
    leader.pw(
        "wait-until",
        "(()=>{const heads="
        + R
        + ".entities.filter(x=>x.kind==='enemy'&&x.name==='鬼兵头目');"
        + "return heads.length===1&&heads[0].id.includes('/debug-combat-showcase/')"
        + "&&heads[0].rendered_as==='sprite';})()",
        "--timeout",
        "60000",
    )


def approach_and_start_source_attack(
    browser: GameBrowser,
    partner: GameBrowser,
    backend_url: str,
    name: str,
) -> tuple[dict, int, list[dict], int]:
    attack_start = browser.ev("JSON.parse(window.xlqy_action_history(0)).latest")
    target = next(
        (
            entity
            for entity in rendered(browser)["entities"]
            if entity["kind"] == "enemy" and entity["name"] == name
        ),
        None,
    )
    assert target, f"missing enemy {name}"
    browser.ev(
        "window.xlqy_cmd("
        + json.dumps("clickid " + target["id"], ensure_ascii=False)
        + ");true"
    )
    for approach_elapsed_ms in range(0, 45_001, 500):
        # One evaluation: the page keeps walking between two of them, so a
        # position read before the accepted attack is not where it began.
        sample = browser.ev(
            "({view:" + R + ",history:JSON.parse(window.xlqy_action_history(" + str(attack_start) + ")).events})"
        )
        view, history = sample["view"], sample["history"]
        enemy = next(
            (entity for entity in view["entities"] if entity["kind"] == "enemy" and entity["name"] == name),
            None,
        )
        assert enemy, f"missing enemy {name}"
        if any(
            event["kind"] == "basic_attack"
            and event["target_id"] == enemy["id"]
            and event["result"] == "accepted"
            for event in history
        ):
            position = view["player"]["confirmed"]
            assert inside_source_basic_attack_approach(position, enemy) or (
                not view["player"]["moving"]
                and inside_source_physical_hit_range(position, enemy)
            ), (view["player"], enemy)
            return enemy, approach_elapsed_ms, history, attack_start
        advance(backend_url, 500, browser, partner)
    raise AssertionError(f"production click-to-attack could not approach {name}")


def numen_paid(least: int) -> str:
    """The reward, and what recycling pays for a piece dropped by chance."""
    return f"&&c.numen>={least}&&c.numen<={least + RECYCLED_NUMEN}"


def recycled_numen(chat: list[str], name: str) -> int:
    """What the game said it paid for the piece that this monster dropped."""
    told = re.compile(rf"【自动回收】击杀「{name}」.*?获得 .*?(\d+) 元神")
    return sum(int(paid[1]) for text in chat if (paid := told.search(text)))


def defeat(
    leader: GameBrowser,
    member: GameBrowser,
    backend_url: str,
    name: str,
) -> dict:
    foreground(leader)
    enemy, approach_elapsed_ms, history, attack_start = approach_and_start_source_attack(
        leader, member, backend_url, name
    )
    assert enemy["rendered_as"] == "sprite", enemy
    before = {"leader": currencies(leader), "member": currencies(member)}
    elapsed_ms = 0
    killed = False
    while elapsed_ms <= 120_000:
        advance(backend_url, 2_000, leader)
        elapsed_ms += 2_000
        history = leader.ev(
            "JSON.parse(window.xlqy_action_history(" + str(attack_start) + ")).events"
        )
        killed = any(
            event["kind"] == "basic_attack"
            and event["target_id"] == enemy["id"]
            and event["result"] == "killed"
            for event in history
        )
        if killed:
            break
    assert killed, f"{name} survived the continuous attack cycle for {elapsed_ms}ms"
    client_clock(member, "advance", elapsed_ms)
    accepted_attacks = sum(
        event["kind"] == "basic_attack"
        and event["target_id"] == enemy["id"]
        and event["result"] == "accepted"
        for event in history
    )
    expected = REWARDS[name]
    leader.wait(
        "(()=>{const c="
        + R
        + ".character_state;return c.exp==="
        + str(before["leader"]["exp"] + expected["leader"]["exp"])
        + numen_paid(before["leader"]["numen"] + expected["leader"]["numen"])
        + ";})()"
    )
    foreground(member)
    member.wait(
        "(()=>{const c="
        + R
        + ".character_state;return c.exp==="
        + str(before["member"]["exp"] + expected["member"]["exp"])
        + "&&c.numen==="
        + str(before["member"]["numen"] + expected["member"]["numen"])
        + ";})()"
    )
    after = {"leader": currencies(leader), "member": currencies(member)}
    chat = [row["text"] for row in rendered(leader)["chat"]]
    recycled = recycled_numen(chat, name)
    after["leader"]["numen"] -= recycled
    return {
        "recycled_numen": recycled,
        "enemy": {"id": enemy["id"], "name": name, "rendered_as": enemy["rendered_as"]},
        "approach_elapsed_ms": approach_elapsed_ms,
        "accepted_attacks": accepted_attacks,
        "combat_elapsed_ms": elapsed_ms,
        "before": before,
        "after": after,
        "delta": {
            "leader": delta(before["leader"], after["leader"]),
            "member": delta(before["member"], after["member"]),
        },
        "expected": expected,
        "chat": chat,
    }


def proxy_to_enemy(
    browser: GameBrowser,
    backend_url: str,
    proxy: str,
    enemy: str,
    text: str,
    actions: list[dict],
    dialogue_screenshot: Path,
) -> dict:
    foreground(browser)
    position = rendered(browser)["player"]["confirmed"]
    showcase_id = f"entity/npc-spawn/debug-dialogue-showcase/{proxy}"
    assert post(
        backend_url.rstrip("/") + "/debug/simulation/dialogue/showcase",
        {
            "source_map": "杭州城",
            "map": "杭州城",
            "name": proxy,
            "x": position[0] + 96,
            "y": position[1],
        },
    ) in (200, 204)
    browser.wait(
        "(()=>"
        + R
        + ".entities.some(e=>e.kind==='npc'&&e.id==="
        + json.dumps(showcase_id, ensure_ascii=False)
        + "&&e.name==="
        + json.dumps(proxy, ensure_ascii=False)
        + "&&e.rendered_as==='sprite'))()"
    )
    npc = next(
        entity
        for entity in rendered(browser)["entities"]
        if entity["id"] == showcase_id and entity["name"] == proxy
    )
    previous_enemy_ids = [
        entity["id"]
        for entity in rendered(browser)["entities"]
        if entity["kind"] == "enemy" and entity["name"] == enemy
    ]
    browser.ev(
        "window.xlqy_cmd("
        + json.dumps("clickid " + npc["id"], ensure_ascii=False)
        + ");true"
    )
    advance(backend_url, 1, browser)
    browser.wait(
        R + ".dialogue?.text===" + json.dumps(text, ensure_ascii=False)
    )
    observed_dialogue = rendered(browser)["dialogue"]
    screenshot(browser, dialogue_screenshot)
    browser.click("dialogue.continue")
    actions.append(
        {"driver": "real-pointer", "role": "leader", "target": "dialogue.continue"}
    )
    browser.wait(
        "(()=>"
        + R
        + ".entities.some(e=>e.kind==='enemy'&&e.name==="
        + json.dumps(enemy, ensure_ascii=False)
        + "&&!"
        + json.dumps(previous_enemy_ids, ensure_ascii=False)
        + ".includes(e.id)"
        + "&&e.rendered_as==='sprite'))()"
    )
    spawned_enemy = next(
        entity
        for entity in rendered(browser)["entities"]
        if entity["kind"] == "enemy"
        and entity["name"] == enemy
        and entity["id"] not in previous_enemy_ids
    )
    return {
        "proxy": proxy,
        "proxy_id": showcase_id,
        "dialogue": observed_dialogue,
        "enemy": enemy,
        "enemy_id": spawned_enemy["id"],
    }


def assess(evidence: dict) -> dict[str, bool]:
    first_wave_chat = evidence["waves"][0]["chat"]
    second_wave_chat = evidence["waves"][1]["chat"]
    checks = {
        "two_player_team": all(
            side["members"] == 2 and side["leader"] == "攻城队长"
            for side in evidence["team"].values()
        ),
        "first_wave_exact": evidence["waves"][0]["counts"]
        == {"鬼兵头目": 1, "鬼兵精锐": 9},
        "second_wave_exact": evidence["waves"][1]["counts"]
        == {"鬼兵头目": 1, "鬼兵精锐": 9},
        "scheduled_chat_exact": any(
            "『怪物攻城』活动开始" in text for text in first_wave_chat
        )
        and any("杭州城北门出现大批鬼王精锐" in text for text in first_wave_chat)
        and any(
            "幽冥鬼王分身带领援兵出现在杭州城外" in text
            for text in second_wave_chat
        ),
        "three_rewards_exact": all(
            reward["delta"] == reward["expected"]
            for reward in evidence["rewards"].values()
        ),
        "proxy_dialogues_exact": [row["dialogue"]["text"] for row in evidence["proxies"]]
        == ["幽冥鬼王！哪里跑！！", "杀！！"],
        "all_combat_actors_sprites": all(
            reward["enemy"]["rendered_as"] == "sprite"
            for reward in evidence["rewards"].values()
        ),
        "three_reward_notices": all(
            any(f"打败{name}" in text for text in reward["chat"])
            for name, reward in evidence["rewards"].items()
        ),
        "real_pointer_social_and_dialogue": len(evidence["pointer_actions"]) >= 6
        and all(row["driver"] == "real-pointer" for row in evidence["pointer_actions"]),
    }
    if not all(checks.values()):
        raise AssertionError(checks)
    return checks


def screenshot(browser: GameBrowser, path: Path) -> None:
    foreground(browser)
    browser.pw("screenshot", "--filename", str(path))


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
    assert not options.work_dir.exists() and not options.out.exists()
    options.work_dir.mkdir(parents=True)
    options.out.mkdir(parents=True)
    subprocess.run([E2E_CHROME, "start"], check=True, capture_output=True, text=True)
    chrome_status = subprocess.run(
        [E2E_CHROME, "status"], check=True, capture_output=True, text=True
    ).stdout.strip()

    leader = GameBrowser(options.work_dir / "leader")
    member = GameBrowser(options.work_dir / "member")
    leader.work_dir.mkdir()
    member.work_dir.mkdir()
    report: dict[str, object] = {
        "status": "running",
        "scenario": "monster-siege-pwright",
        "chrome_cdp_status": chrome_status,
    }
    evidence: dict[str, object] = {"waves": [], "rewards": {}, "proxies": [], "pointer_actions": []}
    opened = []
    try:
        report["leader"] = open_player(leader, options.base_url, options.backend_url, options.ws_url, LEADER)
        opened.append(leader)
        report["member"] = open_player(member, options.base_url, options.backend_url, options.ws_url, MEMBER)
        opened.append(member)
        pause(options.backend_url, leader, member)
        setup_team(leader, member, evidence["pointer_actions"])
        evidence["team"] = {
            "leader": {
                "members": len(rendered(leader)["team_state"]["members"]),
                "leader": rendered(leader)["team_state"]["leader"],
            },
            "member": {
                "members": len(rendered(member)["team_state"]["members"]),
                "leader": rendered(member)["team_state"]["leader"],
            },
        }

        foreground(leader)
        advance(options.backend_url, 61_000, leader, member)
        evidence["waves"].append(wait_wave(leader))
        screenshot(leader, options.out / "01-first-four-gate-wave.png")
        arrange_head(leader, options.backend_url)
        evidence["rewards"]["鬼兵头目"] = defeat(leader, member, options.backend_url, "鬼兵头目")

        position = rendered(leader)["player"]["confirmed"]
        assert post(
            options.backend_url.rstrip("/") + "/debug/simulation/combat/showcase",
            {"map": "杭州城", "name": "赤血蝶", "x": position[0], "y": position[1], "count": 1, "reset": "true"},
        ) in (200, 204)
        foreground(leader)
        advance(options.backend_url, 300_000, leader, member)
        evidence["waves"].append(wait_wave(leader))
        screenshot(leader, options.out / "02-second-proxy-wave.png")
        assert post(
            options.backend_url.rstrip("/") + "/debug/simulation/combat/showcase",
            {"map": "杭州城", "name": "赤血蝶", "x": position[0], "y": position[1], "count": 1, "reset": "true"},
        ) in (200, 204)

        evidence["proxies"].append(
            proxy_to_enemy(
                leader,
                options.backend_url,
                "幽冥鬼王分身",
                "鬼王分身",
                "幽冥鬼王！哪里跑！！",
                evidence["pointer_actions"],
                options.out / "03-ghost-king-proxy-dialogue.png",
            )
        )
        evidence["rewards"]["鬼王分身"] = defeat(leader, member, options.backend_url, "鬼王分身")
        evidence["proxies"].append(
            proxy_to_enemy(
                leader,
                options.backend_url,
                "鬼王援兵",
                "鬼王刀兵",
                "杀！！",
                evidence["pointer_actions"],
                options.out / "04-reinforcement-proxy-dialogue.png",
            )
        )
        evidence["rewards"]["鬼王刀兵"] = defeat(leader, member, options.backend_url, "鬼王刀兵")
        screenshot(leader, options.out / "05-leader-final.png")
        screenshot(member, options.out / "06-member-final.png")
        checks = assess(evidence)
        report.update(status="passed", passed=True, checks=checks, evidence=evidence)
    except Exception as error:
        report.update(status="failed", passed=False, error=repr(error), evidence=evidence)
        for role, browser in (("leader", leader), ("member", member)):
            try:
                report[f"{role}_failure"] = rendered(browser)
                screenshot(browser, options.out / f"failure-{role}.png")
            except Exception as capture_error:  # noqa: BLE001
                report[f"{role}_capture_error"] = repr(capture_error)
        raise
    finally:
        (options.out / "report.json").write_text(
            json.dumps(report, ensure_ascii=False, indent=2) + "\n", encoding="utf-8"
        )
        for browser in reversed(opened):
            try:
                browser.pw("close")
            except subprocess.CalledProcessError:
                pass
        print(json.dumps({"status": report["status"]}, ensure_ascii=False))


if __name__ == "__main__":
    main()
