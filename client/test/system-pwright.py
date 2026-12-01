"""系统设置 (the Option.cpp options in the redesigned tabbed sheet) through Chrome
CDP and Pwright only."""

from __future__ import annotations

import argparse
import hashlib
import json
import math
import subprocess
from pathlib import Path

from gameplay_browser import GameBrowser
from gameplay_browser.driver import E2E_CHROME  # noqa: E402



# Same-shape stand-in for the page Fullscreen API (screen-mode-pwright.py).
FULLSCREEN_STAND_IN = """(()=>{let el=null;const fire=()=>document.dispatchEvent(new Event('fullscreenchange'));
Object.defineProperty(Document.prototype,'fullscreenElement',{configurable:true,get(){return el}});
Element.prototype.requestFullscreen=function(){el=this;setTimeout(fire,0);return Promise.resolve()};
Document.prototype.exitFullscreen=function(){if(!el)return Promise.reject(new TypeError('not fullscreen'));
el=null;setTimeout(fire,0);return Promise.resolve()};return true})()"""

def option(system: dict, index: int) -> bool | None:
    options = system.get("options") or []
    return options[index].get("checked") if index < len(options) else None


def distance(left: list[float], right: list[float]) -> float:
    return math.hypot(left[0] - right[0], left[1] - right[1])


# The redesigned 系统设置 sheet: every Option.cpp checkbox lives on exactly one
# tab; 画面 also holds 画面缩放 and 显示模式, 语言 the language buttons.
TABS = ("display", "sound", "game", "language")
SHEET_CONTROLS = {
    "display": ("system.zoom.100", "system.zoom.70", "system.screen.windowed",
                "system.screen.fullscreen"),
    "sound": (),
    "game": (),
    "language": ("system.locale.zh", "system.locale.en"),
}
EXPECTED_ACTIONS = 26
# eee8fb5dd added 发送错误报告 (SystemOption::ErrorReports, index 25, 游戏 tab,
# default on): the sheet now has 26 Option checkboxes.
OPTION_COUNT = 26
# A world point left of the 系统设置 sheet (source x 150..650), clear of the HUD.
WORLD_POINT = (90, 330)


def tab_options(row: dict) -> list[int]:
    return sorted(
        int(value.removeprefix("system.option."))
        for value in row.get("semantic_ids") or []
        if value.startswith("system.option.")
        and value.removeprefix("system.option.").isdigit()
    )


def assess(
    checkpoints: list[dict],
    actions: list[dict],
    gate: dict,
    initial_marker_count: int,
    tab_toggles: dict,
    moving_start: list[float],
) -> dict:
    by_id = {row.get("id"): row for row in checkpoints}
    tabs = {tab: by_id.get(f"00-tab-{tab}") or {} for tab in TABS}
    first = tabs["display"]
    marker_off = by_id.get("01-minimap-entities-off") or {}
    minimap_off = by_id.get("02-minimap-off") or {}
    overlays_off = by_id.get("03-player-overlays-off") or {}
    blocked = by_id.get("04-move-close-disabled") or {}
    moved = by_id.get("05-move-closes-system") or {}
    closed = by_id.get("06-close-button") or {}
    listed = [index for tab in TABS for index in tab_options(tabs[tab])]
    checks = {
        "actual_pointers_only": (
            len(actions) == EXPECTED_ACTIONS
            and all(row.get("driver") == "pwright-cdp" for row in actions)
            and all(row.get("target") or row.get("world_pointer") for row in actions)
            and not any("xlqy_ui" in json.dumps(row) for row in actions)
        ),
        "every_option_on_exactly_one_tab": sorted(listed) == list(range(OPTION_COUNT)),
        "sheet_controls_on_their_tabs": all(
            all(
                value in (tabs[tab].get("semantic_ids") or [])
                for value in (
                    "window.System",
                    "window.System.close",
                    "system.reset",
                    *(f"system.section.{name}" for name in TABS),
                    *SHEET_CONTROLS[tab],
                )
            )
            for tab in TABS
        ),
        "one_option_toggled_on_each_tab": all(tab_toggles.get(tab) is True for tab in TABS),
        "source_defaults_projected": (
            len((first.get("system") or {}).get("options") or []) == OPTION_COUNT
            and option(first.get("system") or {}, 0) is True
            and option(first.get("system") or {}, 16) is False
            and option(first.get("system") or {}, 24) is True
            and option(first.get("system") or {}, 25) is True
        ),
        "minimap_entity_toggle_has_visible_effect": (
            initial_marker_count > 0
            and (marker_off.get("effects") or {}).get("minimap_visible") is True
            and (marker_off.get("effects") or {}).get("minimap_entity_count") == 0
            and "hud.minimap.player" in (marker_off.get("semantic_ids") or [])
        ),
        "minimap_visibility_toggle_has_visible_effect": (
            (minimap_off.get("effects") or {}).get("minimap_visible") is False
            and "hud.minimap" not in (minimap_off.get("semantic_ids") or [])
            and "hud.minimap.player" not in (minimap_off.get("semantic_ids") or [])
        ),
        "player_overlay_toggles_have_visible_effect": (
            (overlays_off.get("effects") or {}).get("local_name_visible") is False
            and (overlays_off.get("effects") or {}).get("local_life_visible") is False
        ),
        "screen_modes_are_typed": all(
            any(row.get("target") == target for row in actions)
            for target in ("system.screen.windowed", "system.screen.fullscreen")
        ),
        # Source: a ground click always runs; 移动关闭窗口 only decides
        # whether CloseAllWindow follows it.
        "disabled_move_close_keeps_system_open": "System" in (blocked.get("open") or []),
        "enabled_move_close_closes_and_moves": (
            "System" not in (moved.get("open") or [])
            and distance((moved.get("player") or {}).get("predicted") or moving_start, moving_start)
            > 4
        ),
        "close_button_covered": "System" not in (closed.get("open") or []),
        "presentation_options_restored": (
            (moved.get("effects") or {}).get("minimap_visible") is True
            and (moved.get("effects") or {}).get("local_name_visible") is True
            and (moved.get("effects") or {}).get("local_life_visible") is True
        ),
        "no_text_overflow": all(not row.get("overflow") for row in checkpoints),
        "render_gate_healthy": (
            gate.get("player_sprite") is True
            and gate.get("actor_failures") == 0
            and gate.get("map_ready") is True
            and gate.get("map_texture_failures") == 0
        ),
    }
    return {"passed": all(checks.values()), "checks": checks}


def render(browser: GameBrowser) -> dict:
    return browser.ev("JSON.parse(window.xlqy_render())")


def settle(browser: GameBrowser) -> None:
    browser.ev(
        "new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(()=>r(true))))"
    )


def click(browser: GameBrowser, identifier: str, actions: list[dict]) -> None:
    browser.activate()
    browser.click(identifier)
    settle(browser)
    actions.append(
        {"driver": "pwright-cdp", "kind": "semantic-pointer", "target": identifier}
    )


def click_world(
    browser: GameBrowser,
    logical_x: int,
    logical_y: int,
    label: str,
    actions: list[dict],
) -> None:
    browser.activate()
    x, y = browser.ev(
        "(()=>{const c=document.querySelector('#game').getBoundingClientRect(),"
        "s=Math.min(c.width/800,c.height/600);return [Math.round(c.left+(c.width-800*s)/2+"
        f"{logical_x}*s),Math.round(c.top+(c.height-600*s)/2+{logical_y}*s)];}})()"
    )
    covering = browser.ev(
        "JSON.parse(window.xlqy_render()).ui_trace.nodes.filter(n=>n.visible&&n.interaction&&"
        "n.rect&&"
        f"{logical_x}>=n.rect.x/100&&{logical_x}<=(n.rect.x+n.rect.width)/100&&"
        f"{logical_y}>=n.rect.y/100&&{logical_y}<=(n.rect.y+n.rect.height)/100).map(n=>n.id)"
    )
    browser.pw("hover-at", str(x), str(y))
    settle(browser)
    browser.pw("click-at", str(x), str(y), "--button", "left")
    settle(browser)
    actions.append(
        {
            "driver": "pwright-cdp",
            "kind": "world-pointer",
            "world_pointer": label,
            "logical_point": [logical_x, logical_y],
            "covering_interactions": covering,
        }
    )


def text_overflow(view: dict) -> list[str]:
    rows = []
    for node in (view.get("ui_trace") or {}).get("nodes") or []:
        identifier = node.get("id") or ""
        components = node.get("components") or {}
        size = components.get("text_layout_size")
        rect = node.get("rect")
        if (
            (identifier == "window.System" or identifier.startswith("system."))
            and node.get("visible")
            and components.get("text_present")
            and rect
            and size
            and (size[0] > rect["width"] or size[1] > rect["height"])
        ):
            rows.append(identifier)
    return rows


def checkpoint(browser: GameBrowser, identifier: str, output: Path) -> dict:
    browser.activate()
    view = render(browser)
    state = browser.ev("JSON.parse(window.xlqy_ui_state())")
    screenshot = output / f"{identifier}.png"
    browser.pw("screenshot", "--filename", str(screenshot.resolve()))
    return {
        "id": identifier,
        "screenshot": screenshot.name,
        "open": (view.get("window") or {}).get("open") or [],
        "system": state.get("system") or {},
        "effects": view.get("system_effects") or {},
        "player": view.get("player") or {},
        "semantic_ids": view.get("semantic_ids") or [],
        "overflow": text_overflow(view),
    }


def close(browser: GameBrowser) -> None:
    try:
        browser.activate()
        browser.pw("close")
    except Exception:  # noqa: BLE001, S110 - retain primary result
        pass


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--url", required=True)
    parser.add_argument("--character", required=True)
    parser.add_argument("--work-dir", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--server-binary", type=Path,
                        help="Exact isolated server executable for build provenance")
    options = parser.parse_args()
    options.work_dir = options.work_dir.resolve()
    options.out = options.out.resolve()
    if options.server_binary is not None:
        assert (not options.server_binary.is_symlink() and options.server_binary.is_file()), (
            "build provenance requires a regular server executable"
        )
        server_digest = hashlib.sha256(options.server_binary.read_bytes()).hexdigest()
    else:
        server_digest = None
    assert not options.work_dir.exists(), "task-specific Pwright directory already exists"
    assert not options.out.exists(), "preserve prior system evidence"
    options.work_dir.mkdir(parents=True)
    options.out.mkdir(parents=True)
    subprocess.run([E2E_CHROME, "start"], check=True, capture_output=True, text=True)
    chrome = subprocess.run(
        [E2E_CHROME, "status"], check=True, capture_output=True, text=True
    ).stdout.strip()
    browser = GameBrowser(options.work_dir)
    actions: list[dict] = []
    checkpoints: list[dict] = []
    report: dict[str, object] = {
        "status": "running",
        "scenario": "system-option-pwright",
        "chrome": chrome,
        "page_url": options.url,
        "server_binary_sha256": server_digest,
    }
    try:
        browser.pw("open", options.url)
        # 系统设置 persists in the origin's localStorage, which every harness
        # on this static origin shares: start from the source defaults.
        browser.wait("typeof window.xlqy_render==='function'")
        browser.ev("localStorage.removeItem('xlqy.options');location.reload();true")
        browser.wait(
            "(()=>{const s=JSON.parse(window.xlqy_session_state()),"
            "r=JSON.parse(window.xlqy_render());return window.xlqy_ready===true&&"
            "s.screen==='Game'&&r.hud?.name==="
            + json.dumps(options.character)
            + "&&r.player?.sprite_drawn===true&&r.map?.ready===true&&"
            "r.system_effects?.minimap_visible===true&&"
            "r.system_effects?.local_name_visible===true&&"
            "r.system_effects?.local_life_visible===true;})()"
        )
        browser.ready()
        report["client_resources"] = browser.ev(
            "(()=>{const base=new URL('.',location.href).href;"
            "const urls=performance.getEntriesByType('resource').map(e=>e.name);"
            "return {javascript:[...new Set(urls.filter(u=>u.startsWith(base)&&u.endsWith('.js')))],"
            "wasm:[...new Set(urls.filter(u=>u.startsWith(base)&&u.endsWith('.wasm')))]};})()"
        )
        initial = render(browser)
        initial_marker_count = (initial.get("system_effects") or {}).get(
            "minimap_entity_count", 0
        )
        gate = {
            "player_sprite": (initial.get("player") or {}).get("sprite_drawn"),
            "actor_failures": (initial.get("actor_sprites") or {}).get("failed"),
            "actor_loaded": (initial.get("actor_sprites") or {}).get("loaded"),
            "actor_count": initial.get("actor_count"),
            "map_ready": (initial.get("map") or {}).get("ready"),
            "map_texture_failures": (
                (initial.get("map") or {}).get("textures") or {}
            ).get("failed"),
        }

        def wait_option(index: int, checked: bool) -> None:
            browser.wait(
                "JSON.parse(window.xlqy_ui_state()).system.options["
                + str(index) + "].checked===" + ("true" if checked else "false")
            )

        def wait_locale_row(text: str) -> None:
            browser.wait(
                "JSON.stringify(JSON.parse(window.xlqy_render()).ui_trace.nodes"
                ".find(n=>n.id==='system.locale')?.paint||[]).includes("
                + json.dumps(text, ensure_ascii=False) + ")"
            )

        def wait_semantic(identifier: str) -> None:
            browser.wait(
                "JSON.parse(window.xlqy_render()).semantic_ids.includes("
                + json.dumps(identifier) + ")"
            )

        tab_toggles: dict[str, bool] = {}
        click(browser, "hud.action.system", actions)
        browser.wait(
            "JSON.parse(window.xlqy_render()).window.open.includes('System')"
        )
        # 系统设置 opens on 画面; visit every tab and list its options.
        checkpoints.append(checkpoint(browser, "00-tab-display", options.out))

        # 声音: toggle 音乐开关 off and back on with real clicks.
        click(browser, "system.section.sound", actions)
        wait_semantic("system.option.4")
        checkpoints.append(checkpoint(browser, "00-tab-sound", options.out))
        click(browser, "system.option.4", actions)
        wait_option(4, False)
        click(browser, "system.option.4", actions)
        wait_option(4, True)
        tab_toggles["sound"] = True

        click(browser, "system.section.game", actions)
        wait_semantic("system.option.21")
        checkpoints.append(checkpoint(browser, "00-tab-game", options.out))

        # 语言: switch to English and back; the row shows the current value.
        click(browser, "system.section.language", actions)
        wait_semantic("system.locale.en")
        checkpoints.append(checkpoint(browser, "00-tab-language", options.out))
        click(browser, "system.locale.en", actions)
        wait_locale_row("English")
        click(browser, "system.locale.zh", actions)
        wait_locale_row("中文")
        tab_toggles["language"] = True

        click(browser, "system.section.display", actions)
        wait_semantic("system.option.13")
        click(browser, "system.option.13", actions)
        browser.wait(
            "(()=>{const s=JSON.parse(window.xlqy_ui_state()),"
            "e=JSON.parse(window.xlqy_render()).system_effects;return "
            "s.system.options[13].checked===false&&e.minimap_visible===true&&"
            "e.minimap_entity_count===0;})()"
        )
        tab_toggles["display"] = True
        checkpoints.append(checkpoint(browser, "01-minimap-entities-off", options.out))

        click(browser, "system.option.24", actions)
        browser.wait(
            "JSON.parse(window.xlqy_render()).system_effects?.minimap_visible===false"
        )
        checkpoints.append(checkpoint(browser, "02-minimap-off", options.out))

        click(browser, "system.option.9", actions)
        click(browser, "system.option.8", actions)
        browser.wait(
            "(()=>{const e=JSON.parse(window.xlqy_render()).system_effects;return "
            "e.local_name_visible===false&&e.local_life_visible===false;})()"
        )
        checkpoints.append(checkpoint(browser, "03-player-overlays-off", options.out))

        # Since POST-04 (68dced2d2) 全屏 asks the page Fullscreen API, which
        # an unfocused or locked automation browser refuses. The real request
        # is proven by screen-mode-pwright.py; here the same in-page stand-in
        # it uses keeps the card's own Fullscreen/Windowed state testable.
        browser.ev(FULLSCREEN_STAND_IN)
        click(browser, "system.screen.windowed", actions)
        browser.wait(
            "JSON.parse(window.xlqy_ui_state()).system.screen_mode==='Windowed'"
        )
        click(browser, "system.screen.fullscreen", actions)
        browser.wait(
            "JSON.parse(window.xlqy_ui_state()).system.screen_mode==='Fullscreen'"
        )

        for identifier in (
            "system.option.8",
            "system.option.9",
            "system.option.24",
            "system.option.13",
        ):
            click(browser, identifier, actions)
        # 游戏: 移动关闭窗口 off, then a world click left of the sheet.
        click(browser, "system.section.game", actions)
        wait_semantic("system.option.21")
        click(browser, "system.option.21", actions)
        wait_option(21, False)
        tab_toggles["game"] = True
        blocked_start = render(browser)["player"]["predicted"]
        click_world(browser, WORLD_POINT[0], WORLD_POINT[1], "close-windows-disabled", actions)
        browser.ev("new Promise(r=>setTimeout(()=>r(true),600))")
        checkpoints.append(checkpoint(browser, "04-move-close-disabled", options.out))
        report["disabled_branch_motion"] = distance(
            blocked_start, render(browser)["player"]["predicted"]
        )

        click(browser, "system.option.21", actions)
        wait_option(21, True)
        moving_start = render(browser)["player"]["predicted"]
        click_world(
            browser, WORLD_POINT[0], WORLD_POINT[1] - 60, "close-windows-enabled", actions
        )
        browser.wait(
            "(()=>{const r=JSON.parse(window.xlqy_render()),p=r.player.predicted;"
            "return !r.window.open.includes('System')&&Math.hypot(p[0]-"
            + str(moving_start[0])
            + ",p[1]-"
            + str(moving_start[1])
            + ")>4;})()"
        )
        checkpoints.append(checkpoint(browser, "05-move-closes-system", options.out))

        click(browser, "hud.action.system", actions)
        click(browser, "window.System.close", actions)
        browser.wait(
            "!JSON.parse(window.xlqy_render()).window.open.includes('System')"
        )
        checkpoints.append(checkpoint(browser, "06-close-button", options.out))

        result = assess(
            checkpoints,
            actions,
            gate,
            initial_marker_count,
            tab_toggles,
            moving_start,
        )
        report.update(
            status="passed" if result["passed"] else "failed",
            passed=result["passed"],
            checks=result["checks"],
            gate=gate,
            initial_marker_count=initial_marker_count,
            actions=actions,
            checkpoints=checkpoints,
        )
        assert result["passed"], result["checks"]
    except Exception as error:
        report.update(
            status="failed",
            passed=False,
            error=repr(error),
            actions=actions,
            checkpoints=checkpoints,
        )
        try:
            report["failure_render"] = render(browser)
            browser.pw(
                "screenshot",
                "--filename",
                str((options.out / "failure.png").resolve()),
            )
        except Exception as capture_error:  # noqa: BLE001
            report["failure_capture_error"] = repr(capture_error)
        raise
    finally:
        (options.out / "report.json").write_text(
            json.dumps(report, ensure_ascii=False, indent=2) + "\n"
        )
        close(browser)
        print(json.dumps({"status": report["status"]}, ensure_ascii=False))


if __name__ == "__main__":
    main()
