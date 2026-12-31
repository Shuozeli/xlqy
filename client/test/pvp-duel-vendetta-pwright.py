"""切磋 / 仇杀 in the full Web client (docs/design/pvp-duel-vendetta.md §5.3).

Four real sessions against a production server, driven with real pointer and
key input through the dedicated Chrome CDP profile:

1. 切磋甲 and 切磋乙 switch to 切磋 through the PK menu (`PkMenu.cpp:52-55` →
   `KmGame::SetPkMode`); both see the `[切磋]` name suffix (`KmObj::DrawName`).
2. 切磋甲 left-clicks 切磋乙 (`KmNpc::DoWithObject` → `IsCanPk` →
   `AttackObject`) and then casts 索命一剑 with F1 while hovering over her
   (`KmGame::UseQuickSkill`); her life drops each time (`IsCanPk`: both 切磋).
3. 仇杀丙 switches to 仇杀 in 杭州城 (map PK mode 0) and clicks and casts at
   切磋乙: no damage (`IsCanPk` step 5, town maps never allow 仇杀).
4. 切磋甲 switches again inside three minutes: the source refusal
   「切换一次PK模式最少间隔3分钟」 (`GC:2417-2438`), mode unchanged.
5. 野外丁 in 仙霞岭 (map PK mode 1) switches to 切磋 and chooses 退出游戏:
   the six-second countdown starts (`KmGame::BeginLogout`) and a ground click
   cancels it (`KmGame::CancelLogout`「你取消了退出游戏」).
"""

from __future__ import annotations

import argparse
import json
import subprocess
import time
from pathlib import Path
from urllib.parse import urlencode

from gameplay_browser import GameBrowser
from gameplay_browser.driver import E2E_CHROME  # noqa: E402

PASSWORD = "dev"
ATTACKER = ("pvp-browser-attacker", "切磋甲")
DEFENDER = ("pvp-browser-defender", "切磋乙")
FEUD = ("pvp-browser-feud", "仇杀丙")
WILD = ("pvp-browser-wild", "野外丁")
DEFENDER_ID = "entity/player/" + DEFENDER[1]
SKILL = "道家/剑术/001"
PEACE, DUEL, VENDETTA = 0, 1, 2
R = "JSON.parse(window.xlqy_render())"
U = "JSON.parse(window.xlqy_ui_state())"
COOLDOWN_NOTICE = "切换一次PK模式最少间隔3分钟"
CANCEL_NOTICE = "你取消了退出游戏"
QUIT_NOTICE = "6秒后退出游戏……"
# `chat_route::channel::SYSTEM`: the 【系】 system log channel.
SYSTEM_CHANNEL = 6


def build_url(options: argparse.Namespace, account: str, character: str) -> str:
    return options.base_url.rstrip("/") + "/?" + urlencode(
        {
            # The production server serves no art; a verified serve-lib
            # origin provides assets/.
            "asset-base": options.asset_base.rstrip("/"),
            "account": account,
            "password": PASSWORD,
            "char": character,
            "debug-simulation": "1",
            "ws-url": options.ws_url,
            "server-http-base": options.backend_url.rstrip("/"),
        }
    )


def enter(browser: GameBrowser, url: str, character: str) -> None:
    browser.pw("open", url)
    browser.wait(
        "(()=>{const s=JSON.parse(window.xlqy_session_state()),r=" + R
        + ";return s.screen==='Game'&&r.hud?.name==="
        + json.dumps(character, ensure_ascii=False) + ";})()"
    )
    browser.activate()
    browser.ready()


def wait_for(predicate, what: str, timeout_s: float = 30.0):
    deadline = time.monotonic() + timeout_s
    while time.monotonic() < deadline:
        value = predicate()
        if value:
            return value
        time.sleep(0.25)
    raise AssertionError(f"timed out waiting for {what}")


def system_log_has(text: str) -> str:
    """A wait expression for one 【系】 system-log line with exactly `text`."""
    return (
        "(()=>{const r=" + R + ";return r.chat.some(line=>line.channel==="
        + str(SYSTEM_CHANNEL) + "&&line.text===" + json.dumps(text, ensure_ascii=False)
        + ");})()"
    )


def ui(browser: GameBrowser) -> dict:
    return browser.ev(U)


def own_life(browser: GameBrowser) -> int:
    return browser.ev(R + ".player.source_life")


def seen(browser: GameBrowser, entity_id: str) -> dict | None:
    return browser.ev(
        "(()=>{const e=" + R + ".entities.find(e=>e.id===" + json.dumps(entity_id, ensure_ascii=False)
        + ");return e?{name_label:e.name_label,source_hp:e.source_hp,hp_max:e.hp_max,"
        "x:e.authoritative_world_x,y:e.authoritative_world_y,screen_x:e.screen_x,"
        "screen_y:e.screen_y}:null;})()"
    )


def page_point(browser: GameBrowser, logical_x: float, logical_y: float) -> tuple[int, int]:
    """Logical 800x600 game point -> page pixels (letterboxed canvas)."""
    x, y = browser.ev(
        "(()=>{const b=document.querySelector('#game').getBoundingClientRect(),"
        "s=Math.min(b.width/800,b.height/600);return [Math.round(b.left+(b.width-800*s)/2+"
        + json.dumps(logical_x) + "*s),Math.round(b.top+(b.height-600*s)/2+"
        + json.dumps(logical_y) + "*s)];})()"
    )
    return x, y


def entity_point(browser: GameBrowser, entity_id: str) -> tuple[int, int]:
    """A point on the actor's body, inside the 36 px world-click radius."""
    entity = seen(browser, entity_id)
    assert entity is not None, f"{entity_id} is not visible"
    logical = (400 + entity["screen_x"], 300 + entity["screen_y"] - 24)
    assert 40 < logical[0] < 760 and 60 < logical[1] < 440, (entity, logical)
    return page_point(browser, *logical)


def click_at(browser: GameBrowser, point: tuple[int, int]) -> None:
    browser.pw("hover-at", str(point[0]), str(point[1]))
    browser.settle_paint()
    browser.pw("click-at", str(point[0]), str(point[1]), "--button", "left")


def select_pk(browser: GameBrowser, row: int) -> None:
    """HUD PK模式 button, then the menu row (和平 / 切磋 / 仇杀)."""
    browser.activate()
    browser.click("hud.action.battle")
    browser.wait(R + ".ui_trace.nodes.some(n=>n.id==='hud.pk-menu.row." + str(row) + "'&&n.rect)")
    browser.click(f"hud.pk-menu.row.{row}")


def switch_pk(browser: GameBrowser, row: int, name: str, suffix: str) -> dict:
    select_pk(browser, row)
    label = name + suffix
    browser.wait(
        "(()=>{const u=" + U + ",r=" + R + ";return u.pk_mode===" + str(row)
        + "&&r.player.name_label===" + json.dumps(label, ensure_ascii=False) + ";})()"
    )
    return {"pk_mode": ui(browser)["pk_mode"], "own_label": browser.ev(R + ".player.name_label")}


def cast_f1_at(browser: GameBrowser, entity_id: str) -> None:
    """Hover the target (m_SelObj) and press F1 (UseQuickSkill(0))."""
    point = entity_point(browser, entity_id)
    browser.pw("hover-at", str(point[0]), str(point[1]))
    browser.settle_paint()
    browser.pw("press", "F1")


def released_count(browser: GameBrowser) -> int:
    return browser.ev(
        R + ".skill_presentation_events.filter(e=>e.skill_id===" + json.dumps(SKILL, ensure_ascii=False)
        + "&&e.kind==='released').length"
    )


def stop_attacking(browser: GameBrowser) -> None:
    """A ground click replaces m_Spc.m_Object (GameMain.cpp:667)."""
    click_at(browser, page_point(browser, 400, 360))
    time.sleep(1.5)


def town(browsers: dict[str, GameBrowser], options: argparse.Namespace, report: dict) -> None:
    attacker, defender, feud = browsers["attacker"], browsers["defender"], browsers["feud"]
    for role, (account, name) in (("defender", DEFENDER), ("attacker", ATTACKER), ("feud", FEUD)):
        enter(browsers[role], build_url(options, account, name), name)
        report[f"{role}_opened"] = True

    # 1. Both switch to 切磋 through the PK menu; both name tags read [切磋].
    report["defender_switch"] = switch_pk(defender, DUEL, DEFENDER[1], "[切磋]")
    report["attacker_switch"] = switch_pk(attacker, DUEL, ATTACKER[1], "[切磋]")
    attacker.wait(
        "(()=>{const e=" + R + ".entities.find(e=>e.id===" + json.dumps(DEFENDER_ID, ensure_ascii=False)
        + ");return e&&e.name_label===" + json.dumps(DEFENDER[1] + "[切磋]", ensure_ascii=False) + ";})()"
    )
    report["attacker_sees_defender"] = seen(attacker, DEFENDER_ID)
    defender.activate()
    report["defender_life_start"] = own_life(defender)
    defender.wait(
        "(()=>{const e=" + R + ".entities.find(e=>e.id==='entity/player/'+"
        + json.dumps(ATTACKER[1], ensure_ascii=False) + ");return e&&e.name_label==="
        + json.dumps(ATTACKER[1] + "[切磋]", ensure_ascii=False) + ";})()"
    )
    report["defender_sees_attacker"] = seen(defender, "entity/player/" + ATTACKER[1])
    defender.pw("screenshot", "--filename", str(options.out / "01-defender-duel-tags.png"))

    # 2a. Basic attack: a left click on the other 切磋 player.
    attacker.activate()
    before = seen(attacker, DEFENDER_ID)["source_hp"]
    click_at(attacker, entity_point(attacker, DEFENDER_ID))
    try:
        hit = wait_for(
            lambda: (lambda e: e and e["source_hp"] < before and e)(seen(attacker, DEFENDER_ID)),
            "basic attack damage on the 切磋 defender",
            20,
        )
    except AssertionError:
        report["basic_attack_failure"] = {
            "before": before,
            "after": seen(attacker, DEFENDER_ID),
            "player": attacker.ev(R + ".player"),
            "last_action": attacker.ev(R + ".last_action"),
        }
        raise
    report["basic_attack"] = {"before": before, "after": hit["source_hp"]}
    attacker.pw("screenshot", "--filename", str(options.out / "02-basic-attack.png"))

    # 2b. Skill: stop the basic attack (her life must hold still), then F1.
    stop_attacking(attacker)
    before = seen(attacker, DEFENDER_ID)["source_hp"]
    time.sleep(2.5)
    held = seen(attacker, DEFENDER_ID)["source_hp"]
    assert held == before, {"basic attack kept landing after a ground click": [before, held]}
    released_before = released_count(attacker)
    cast_f1_at(attacker, DEFENDER_ID)
    wait_for(lambda: released_count(attacker) > released_before, "skill release")
    hit = wait_for(
        lambda: (lambda e: e and e["source_hp"] < before and e)(seen(attacker, DEFENDER_ID)),
        "skill damage on the 切磋 defender",
        20,
    )
    report["skill_attack"] = {"before": before, "after": hit["source_hp"]}
    attacker.pw("screenshot", "--filename", str(options.out / "03-skill-attack.png"))
    stop_attacking(attacker)

    # The victim's own session agrees.
    defender.activate()
    report["defender_life_after_duel"] = wait_for(
        lambda: (lambda life: life < report["defender_life_start"] and life)(own_life(defender)),
        "defender's own life drop",
    )

    # 3. 仇杀 in town: no damage from a click or a skill.
    report["feud_switch"] = switch_pk(feud, VENDETTA, FEUD[1], "[仇杀]")
    feud.wait(
        "(()=>{const e=" + R + ".entities.find(e=>e.id===" + json.dumps(DEFENDER_ID, ensure_ascii=False)
        + ");return e&&e.name_label===" + json.dumps(DEFENDER[1] + "[切磋]", ensure_ascii=False) + ";})()"
    )
    before = seen(feud, DEFENDER_ID)["source_hp"]
    click_at(feud, entity_point(feud, DEFENDER_ID))
    time.sleep(3)
    stop_attacking(feud)
    released_before = released_count(feud)
    cast_f1_at(feud, DEFENDER_ID)
    wait_for(lambda: released_count(feud) > released_before, "仇杀 skill release")
    time.sleep(4)
    after = seen(feud, DEFENDER_ID)["source_hp"]
    report["feud_in_town"] = {"before": before, "after": after}
    feud.pw("screenshot", "--filename", str(options.out / "04-feud-in-town.png"))
    assert after >= before, report["feud_in_town"]
    defender.activate()
    defender_after_feud = own_life(defender)
    report["defender_life_after_feud"] = defender_after_feud
    assert defender_after_feud >= report["defender_life_after_duel"], report

    # 4. A second switch inside three minutes is refused, mode unchanged.
    # Since 90041dceb/c080da004 (CHAT-08) every local notice is a 【系】
    # system-log line (Status.cpp:569-664 `GpSystemLog->AddLog`), so the
    # refusal is read from the system log instead of the transient notice.
    select_pk(attacker, VENDETTA)
    attacker.wait(system_log_has(COOLDOWN_NOTICE))
    time.sleep(1)
    state = ui(attacker)
    report["second_switch"] = {
        "notice": COOLDOWN_NOTICE,
        "pk_mode": state["pk_mode"],
        "own_label": attacker.ev(R + ".player.name_label"),
    }
    attacker.pw("screenshot", "--filename", str(options.out / "05-second-switch-refused.png"))
    assert state["pk_mode"] == DUEL, report["second_switch"]
    assert report["second_switch"]["own_label"] == ATTACKER[1] + "[切磋]", report["second_switch"]


def wild(browser: GameBrowser, options: argparse.Namespace, report: dict) -> None:
    enter(browser, build_url(options, *WILD), WILD[1])
    report["wild_opened"] = True
    report["wild_switch"] = switch_pk(browser, DUEL, WILD[1], "[切磋]")

    # 5. 退出游戏 outside town in a PK mode: the six-second countdown.
    browser.click("hud.action.exit")
    browser.wait(R + ".ui_trace.nodes.some(n=>n.id==='hud.exit.quit'&&n.rect)")
    browser.click("hud.exit.quit")
    # The countdown notices are 【系】 system-log lines too (CHAT-08,
    # 90041dceb/c080da004), not the transient chat notice.
    browser.wait(
        "(()=>{const u=" + U + ";return u.logout_countdown===6;})()&&" + system_log_has(QUIT_NOTICE)
    )
    started = ui(browser)
    browser.wait("(()=>{const u=" + U + ";return u.logout_countdown!=null&&u.logout_countdown<=5;})()")
    counting = ui(browser)
    browser.pw("screenshot", "--filename", str(options.out / "06-quit-countdown.png"))
    # Right of the chat window: a boss line in it holds places to click.
    click_at(browser, page_point(browser, 520, 420))
    browser.wait(
        "(()=>{const u=" + U + ";return u.logout_countdown==null;})()&&" + system_log_has(CANCEL_NOTICE)
    )
    cancelled = ui(browser)
    browser.pw("screenshot", "--filename", str(options.out / "07-quit-cancelled.png"))
    time.sleep(7)
    screen = browser.ev("JSON.parse(window.xlqy_session_state()).screen")
    report["quit_countdown"] = {
        "started": {"seconds": started["logout_countdown"], "system_log": QUIT_NOTICE},
        "counting": {"seconds": counting["logout_countdown"]},
        "cancelled": {"seconds": cancelled["logout_countdown"], "system_log": CANCEL_NOTICE},
        "screen_after_7s": screen,
    }
    assert screen == "Game", report["quit_countdown"]


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--base-url", required=True)
    parser.add_argument("--backend-url", required=True)
    parser.add_argument("--ws-url", required=True)
    parser.add_argument("--asset-base", required=True)
    parser.add_argument("--work-dir", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    options = parser.parse_args()
    # Pwright runs in each role's work dir; screenshots need absolute paths.
    options.out = options.out.resolve()
    options.out.mkdir(parents=True, exist_ok=True)
    roles = ("attacker", "defender", "feud", "wild")
    browsers = {role: GameBrowser(options.work_dir.resolve() / role) for role in roles}
    for browser in browsers.values():
        Path(browser.work_dir).mkdir(parents=True, exist_ok=True)
    subprocess.run([E2E_CHROME, "start"], check=True, capture_output=True, text=True)
    subprocess.run([E2E_CHROME, "status"], check=True, capture_output=True, text=True)
    report: dict[str, object] = {"status": "running", "scenario": "pvp-duel-vendetta"}
    try:
        town(browsers, options, report)
        for role in ("attacker", "defender", "feud"):
            browsers[role].pw("close")
            report[f"{role}_opened"] = False
        wild(browsers["wild"], options, report)
        report.update(status="passed", passed=True)
    except Exception as error:
        report.update(status="failed", passed=False, error=repr(error))
        for role in roles:
            if report.get(f"{role}_opened"):
                try:
                    browser = browsers[role]
                    browser.activate()
                    report[f"{role}_failure"] = {
                        "ui": ui(browser),
                        "player": browser.ev(R + ".player"),
                        "entities": browser.ev(
                            R + ".entities.filter(e=>e.kind==='player').map(e=>({id:e.id,"
                            "name_label:e.name_label,source_hp:e.source_hp}))"
                        ),
                    }
                    browser.pw("screenshot", "--filename", str(options.out / f"{role}-failure.png"))
                except RuntimeError as diagnostic_error:
                    report[f"{role}_diagnostic_error"] = repr(diagnostic_error)
        raise
    finally:
        (options.out / "report.json").write_text(
            json.dumps(report, ensure_ascii=False, indent=2) + "\n", encoding="utf-8"
        )
        for role in roles:
            if report.get(f"{role}_opened"):
                try:
                    browsers[role].pw("close")
                except RuntimeError:
                    pass


if __name__ == "__main__":
    main()
