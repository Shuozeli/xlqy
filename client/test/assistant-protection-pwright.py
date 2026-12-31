"""Prove source Assistant threat lookup, escape, and chaser meditation in Chrome."""

from __future__ import annotations

import argparse
import hashlib
import json
import subprocess
from pathlib import Path
from urllib.parse import urlencode
from urllib.request import Request, urlopen

from gameplay_browser import GameBrowser
from gameplay_browser.driver import E2E_CHROME  # noqa: E402

R = "JSON.parse(window.xlqy_render())"
C = R + ".assistant_config_ui"
S = R + ".assistant_status_ui"
PLAYER = "entity/player/Art保护优先战甲"
PURPLE_TEMPLATE = "npc-template/npc-list/守护兽"
# Inside GetBossNpc's 700 and outside FindNpcAttackSpc's 300x200 window.
DANGER_DX = 448
CHASER = "entity/npc-spawn/debug-preview/actor"
CHASER_ATTEMPTS = 25


def sha256(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def post(url: str, query: dict[str, object] | None = None) -> int:
    if query:
        url += "?" + urlencode(query)
    with urlopen(Request(url, method="POST"), timeout=30) as response:
        response.read()
        return response.status


def clock(browser: GameBrowser, backend: str, command: str, milliseconds: int = 0) -> None:
    browser.ev("window.xlqy_time('advance',0);true")
    before = browser.ev(R + ".timeline.seconds") if command == "advance" else None
    suffix = f"/{command}" + (f"/{milliseconds}" if command == "advance" else "")
    assert post(backend.rstrip("/") + "/debug/simulation" + suffix) == 204
    browser.ev(
        "window.xlqy_time("
        + json.dumps(command)
        + ","
        + str(milliseconds)
        + ");true"
    )
    if command in {"pause", "resume"}:
        browser.wait(R + ".timeline.paused===" + str(command == "pause").lower())
    else:
        expected = before + milliseconds / 1000
        browser.wait(f"Math.abs({R}.timeline.seconds-{expected})<0.0005")


def window(browser: GameBrowser, opened: bool = True) -> None:
    current = "Assistant" in browser.ev("JSON.parse(window.xlqy_ui_state()).open")
    if current != opened:
        browser.click("hud.assistant-toggle" if opened else "assistant.close")
    browser.wait(
        "JSON.parse(window.xlqy_ui_state()).open.includes('Assistant')==="
        + str(opened).lower()
    )


def set_toggle(browser: GameBrowser, expression: str, identifier: str, desired: bool) -> None:
    if browser.ev(C + "." + expression) is not desired:
        browser.click(identifier)


def set_number(browser: GameBrowser, identifier: str, expression: str, value: int) -> None:
    if browser.ev(C + "." + expression) == value:
        return
    browser.click(identifier)
    # Select all: Ctrl+A in the Linux E2E Chrome, Cmd+A in a Chrome on a Mac.
    browser.pw("press", "Meta+a" if browser.on_mac() else "Control+a")
    browser.pw("type", str(value))
    browser.pw("press", "Enter")
    browser.wait(C + "." + expression + "===" + str(value))


def configure(browser: GameBrowser, *, escape: bool, meditation: bool) -> dict:
    """Use the original Assistant UI and leave only one protection mode enabled."""
    window(browser)
    browser.click("assistant.tab.基本设置")
    browser.wait(C + ".initialized===true")
    for code, kind in enumerate(("pickup", "skin", "gather", "mine", "combat")):
        if browser.ev(C + f".draft_activities.find(a=>a.kind==='{kind}').enabled"):
            browser.click(f"assistant.activity.{code}.toggle")
    for expression, identifier in (
        ("draft_medicine.enabled", "assistant.medicine.master"),
        ("draft_chat.enabled", "assistant.chat.master"),
        ("draft_auto_team", "assistant.auto-team.master"),
        ("draft_auto_mount", "assistant.auto-mount.master"),
        ("draft_auto_open_package", "assistant.auto-open-package.master"),
        ("draft_auto_repair", "assistant.auto-repair.master"),
    ):
        set_toggle(browser, expression, identifier, False)
    set_toggle(browser, "draft_escape.enabled", "assistant.escape.master", escape)
    set_toggle(
        browser, "draft_meditation.enabled", "assistant.meditation.master", meditation
    )
    browser.click("assistant.tab.保护助手")
    if browser.ev(C + ".draft_efficiency.enabled"):
        browser.click("assistant.efficiency.enabled")
    for grade in ("green", "blue", "purple", "gold"):
        set_toggle(
            browser,
            f"draft_escape.{grade}",
            f"assistant.escape.{grade}.enabled",
            escape and grade == "purple",
        )
    for resource in ("life", "thew", "mana", "pet-life"):
        field = resource.replace("-", "_")
        set_toggle(
            browser,
            f"draft_meditation.{field}.enabled",
            f"assistant.meditation.{resource}.enabled",
            meditation and resource == "life",
        )
    if meditation:
        set_number(
            browser,
            "assistant.meditation.life.threshold",
            "draft_meditation.life.threshold_percent",
            100,
        )
    browser.click("assistant.save")
    browser.wait("!" + C + ".dirty&&!" + C + ".saving")
    saved = browser.ev(C)
    window(browser, False)
    return {
        "revision": saved["base_revision"],
        "escape": saved["saved_escape"],
        "meditation": saved["saved_meditation"],
        "activities": saved["saved_activities"],
    }


def place_showcase(browser: GameBrowser, backend: str, name: str, x: int, y: int) -> None:
    """Spawn one debug showcase actor exactly at (x, y).

    The showcase route lays `count` actors out on an eight-column grid centred
    on its origin, so a single actor lands 392 px west of the requested point:
    an x+480 request put it at x+88, inside FindNpcAttackSpc's 300x200. The
    relocate route then pins the one actor to the source distance the test
    needs; (x, y) must be a passable cell centre or the route snaps it.
    """
    base = backend.rstrip("/") + "/debug/simulation/combat/"
    assert post(
        base + "showcase",
        {"map": "试炼幻境", "name": name, "x": x, "y": y, "count": 1, "reset": "true"},
    ) == 204
    assert post(
        base + "relocate", {"map": "试炼幻境", "name": name, "index": 0, "x": x, "y": y}
    ) == 204
    actor = "entity/npc-spawn/debug-combat-showcase/" + name + "/000"
    browser.wait(
        R
        + ".entities.some(e=>e.id==="
        + json.dumps(actor, ensure_ascii=False)
        + f"&&e.authoritative_world_x==={x}&&e.authoritative_world_y==={y})"
    )


def observe(browser: GameBrowser) -> dict:
    return browser.ev(
        "(()=>{const r="
        + R
        + ";return {map:r.map,player:{name:r.player.name,x:r.player.confirmed[0],"
        "y:r.player.confirmed[1],action:r.player.action,moving:r.player.moving,"
        "route_destination:r.player.route_destination},assistant:r.assistant_status_ui,"
        "actors:r.actor_sprites,enemies:r.entities.filter(e=>e.kind==='enemy').map(e=>"
        "({id:e.id,name:e.name,x:e.x,y:e.y,monster_grade:e.monster_grade,"
        "boss_kind:e.boss_kind,hp:e.hp,hp_max:e.hp_max}))};})()"
    )


def command(browser: GameBrowser, value: str) -> None:
    browser.ev("window.xlqy_cmd(" + json.dumps(value) + ");true")


def motion_plans(history: dict) -> list[dict]:
    return [
        event
        for event in history["events"]
        if event.get("event") == "motion_plan" and event.get("id") == PLAYER
    ]


def killed_first(cursor: int) -> str:
    """Whether the preview monster died before the character began to walk."""
    return (
        "(()=>{const e=JSON.parse(window.xlqy_transport_history("
        + str(cursor)
        + ")).events;return e.some(x=>x.event==='npc_died'&&x.id==="
        + json.dumps(CHASER)
        + ")&&!e.some(x=>x.event==='motion_plan'&&x.id==="
        + json.dumps(PLAYER)
        + ");})()"
    )


def assess(evidence: dict) -> dict[str, bool]:
    escape = evidence["escape"]
    meditation = evidence["meditation"]
    checks = {
        "passive_purple_enters_escape": (
            escape["danger"]["monster_grade"] == "purple"
            and escape["entry"]["assistant"]["phase"] == "escaping"
        ),
        "escape_entry_does_not_move_same_callback": not escape["entry"]["player"][
            "moving"
        ],
        "escape_followup_random_moves": (
            escape["roaming"]["assistant"]["phase"] == "escaping"
            and escape["roaming"]["player"]["moving"]
            and bool(motion_plans(escape["transport"]))
        ),
        "escape_clears_within_four_callbacks": (
            1 <= escape["recovery_callbacks"] <= 4
            and escape["recovered"]["assistant"]["phase"] != "escaping"
        ),
        "player_chaser_blocks_sit_and_random_moves": (
            meditation["roaming"]["assistant"]["phase"] == "meditating"
            and meditation["roaming"]["player"]["moving"]
            and meditation["roaming"]["player"]["action"] != "打坐"
            and bool(motion_plans(meditation["transport"]))
        ),
        "cleared_chaser_allows_source_sit": (
            meditation["seated"]["assistant"]["phase"] == "meditating"
            and meditation["seated"]["player"]["action"] == "打坐"
            and not meditation["seated"]["player"]["moving"]
        ),
        "transport_histories_have_no_gap": (
            escape["transport"].get("gap") is False
            and meditation["transport"].get("gap") is False
        ),
        "render_assets_stayed_loaded": all(
            row["actors"]["failed"] == 0
            for row in (
                escape["entry"],
                escape["roaming"],
                escape["recovered"],
                meditation["roaming"],
                meditation["seated"],
            )
        ),
    }
    if not all(checks.values()):
        raise AssertionError(checks)
    return checks


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--url", required=True)
    parser.add_argument("--backend-url", required=True)
    parser.add_argument("--work-dir", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    args = parser.parse_args()
    args.work_dir = args.work_dir.resolve()
    args.out = args.out.resolve()
    assert not args.work_dir.exists(), "preserve task-specific browser state"
    assert not args.out.exists(), "preserve prior browser evidence"
    args.work_dir.mkdir(parents=True)
    args.out.mkdir(parents=True)

    subprocess.run([E2E_CHROME, "start"], check=True, capture_output=True, text=True)
    chrome = subprocess.run(
        [E2E_CHROME, "status"], check=True, capture_output=True, text=True
    ).stdout.strip()
    browser = GameBrowser(args.work_dir)
    report: dict[str, object] = {
        "status": "running",
        "scope": "source-assistant-threat-escape-and-chaser-meditation",
        "chrome": chrome,
    }
    paused = False
    opened = False
    try:
        browser.pw("open", args.url)
        opened = True
        browser.wait("window.xlqy_ready===true&&document.visibilityState==='visible'")
        browser.websocket_preflight()
        browser.wait(
            "(()=>{const s=JSON.parse(window.xlqy_session_state()),r="
            + R
            + ";return s.screen==='Game'&&s.account==='assistant-protection-account'"
            "&&r.hud.name==='Art保护优先战甲'&&r.map.ready&&r.map.background.ready"
            "&&r.player.sprite_drawn&&r.actor_sprites.failed===0;})()"
        )
        browser.ready()
        clock(browser, args.backend_url, "pause")
        paused = True
        initial = observe(browser)
        if initial["map"]["name"] != "试炼幻境":
            raise AssertionError(f"wrong fixture map: {initial}")
        report["initial"] = initial

        # Arrange: one passive source-purple NPC inside 700 and outside the
        # 300x200 acquisition window (7 cells east, a passable cell centre). GetBossNpc must
        # use class+distance only, without inventing a pursuit requirement.
        report["escape_config"] = configure(browser, escape=True, meditation=False)
        x, y = initial["player"]["x"], initial["player"]["y"]
        place_showcase(browser, args.backend_url, "守护兽", x + DANGER_DX, y)
        danger = next(
            enemy for enemy in observe(browser)["enemies"] if enemy["name"] == "守护兽"
        )
        cursor = browser.ev("JSON.parse(window.xlqy_transport_history(0)).latest")
        window(browser)
        browser.click("assistant.start")
        window(browser, False)
        clock(browser, args.backend_url, "advance", 1_000)
        browser.wait(S + ".phase==='escaping'")
        entry = observe(browser)
        clock(browser, args.backend_url, "advance", 1_000)
        browser.wait(S + ".phase==='escaping'&&" + R + ".player.moving===true")
        roaming = observe(browser)
        escape_transport = browser.ev(
            f"JSON.parse(window.xlqy_transport_history({cursor}))"
        )
        browser.pw("screenshot", "--filename", str(args.out / "escaping.png"))

        # Act: replace the danger with source class 0. OnEscape must keep its
        # state until the next original four-callback boundary, then recover.
        place_showcase(browser, args.backend_url, "玄灵兽", x + DANGER_DX, y)
        browser.wait("!" + R + ".entities.some(e=>e.name==='守护兽')")
        recovery = []
        for callback in range(1, 5):
            clock(browser, args.backend_url, "advance", 1_000)
            value = observe(browser)
            recovery.append(value)
            if value["assistant"]["phase"] != "escaping":
                break
        if recovery[-1]["assistant"]["phase"] == "escaping":
            raise AssertionError("escape did not clear within four source callbacks")
        report["escape"] = {
            "danger": danger,
            "entry": entry,
            "roaming": roaming,
            "transport": escape_transport,
            "recovery": recovery,
            "recovery_callbacks": len(recovery),
            "recovered": recovery[-1],
        }
        window(browser)
        browser.click("assistant.stop")
        browser.wait("!" + S + ".running")

        # Arrange: a low-life meditation run and a close NPC whose source
        # target is the player. GetAttackNpc must keep the actor roaming instead
        # of sitting, even though escape is disabled.
        report["meditation_config"] = configure(
            browser, escape=False, meditation=True
        )
        # The character's own pet strikes the 1-HP preview too. When it stands
        # close by, chance decides whether the monster is still there at the
        # second callback; without it there is nothing to walk away from.
        for attempt in range(1, CHASER_ATTEMPTS + 1):
            command(browser, "previewreward " + PURPLE_TEMPLATE)
            browser.wait(R + f".entities.some(e=>e.id==='{CHASER}'&&e.name==='守护兽')")
            chaser = next(
                enemy for enemy in observe(browser)["enemies"] if enemy["id"] == CHASER
            )
            cursor = browser.ev("JSON.parse(window.xlqy_transport_history(0)).latest")
            window(browser)
            browser.click("assistant.start")
            window(browser, False)
            clock(browser, args.backend_url, "advance", 1_000)
            browser.wait(S + ".phase==='meditating'")
            meditation_entry = observe(browser)
            clock(browser, args.backend_url, "advance", 1_000)
            browser.wait(
                S + ".phase==='meditating'&&(" + R + ".player.moving===true||"
                + killed_first(cursor) + ")"
            )
            meditation_roaming = observe(browser)
            if meditation_roaming["player"]["moving"]:
                break
            report["pet_killed_the_chaser_first"] = attempt
            window(browser)
            browser.click("assistant.stop")
            browser.wait("!" + S + ".running")
        meditation_transport = browser.ev(
            f"JSON.parse(window.xlqy_transport_history({cursor}))"
        )
        browser.pw(
            "screenshot", "--filename", str(args.out / "chaser-blocks-sit.png")
        )

        # Act: replace the same preview with an untargeted source actor. The
        # next OnSiting callback must retire movement and enter the source pose.
        command(browser, "previewactor " + PURPLE_TEMPLATE)
        seated_now = (
            S + ".phase==='meditating'&&" + R + ".player.action==='打坐'&&"
            + R + ".player.moving===false"
        )
        # The step under way ends first: up to four source callbacks, as above.
        for _ in range(4):
            clock(browser, args.backend_url, "advance", 1_000)
            if browser.ev(seated_now):
                break
        browser.wait(seated_now)
        seated = observe(browser)
        browser.pw("screenshot", "--filename", str(args.out / "chaser-cleared-sit.png"))
        report["meditation"] = {
            "chaser": chaser,
            "entry": meditation_entry,
            "roaming": meditation_roaming,
            "transport": meditation_transport,
            "seated": seated,
        }
        report["checks"] = assess(report)
        report.update(status="passed", passed=True)
    except Exception as error:
        report.update(status="failed", passed=False, error=repr(error))
        try:
            report["failure"] = observe(browser)
            browser.pw("screenshot", "--filename", str(args.out / "failure.png"))
        except Exception as diagnostic_error:  # noqa: BLE001
            report["diagnostic_error"] = repr(diagnostic_error)
        raise
    finally:
        try:
            if opened and browser.ev(S + ".running"):
                window(browser)
                browser.click("assistant.stop")
                browser.wait("!" + S + ".running")
        except Exception as cleanup_error:  # noqa: BLE001
            report.update(status="failed", passed=False, cleanup_error=repr(cleanup_error))
        if paused:
            try:
                clock(browser, args.backend_url, "resume")
            except Exception as resume_error:  # noqa: BLE001
                report.update(status="failed", passed=False, resume_error=repr(resume_error))
        report_path = args.out / "report.json"
        report_path.write_text(
            json.dumps(report, ensure_ascii=False, indent=2) + "\n", encoding="utf-8"
        )
        if opened:
            try:
                browser.pw("close")
            except subprocess.CalledProcessError:
                pass
        print(json.dumps({"status": report["status"], "sha256": sha256(report_path)}))


if __name__ == "__main__":
    main()
