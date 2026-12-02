"""Character/LifeSkill left-dock replacement through Chrome CDP and Pwright."""

from __future__ import annotations

import argparse
import json
import subprocess
from pathlib import Path

from gameplay_browser import GameBrowser
from gameplay_browser.driver import E2E_CHROME  # noqa: E402


def overflow(view: dict, prefixes: tuple[str, ...]) -> list[str]:
    rows = []
    for node in (view.get("ui_trace") or {}).get("nodes") or []:
        identifier = node.get("id") or ""
        components = node.get("components") or {}
        size = components.get("text_layout_size")
        rect = node.get("rect")
        relevant = any(
            identifier == prefix or identifier.startswith(f"{prefix}.")
            for prefix in prefixes
        )
        if (
            relevant
            and node.get("visible")
            and components.get("text_present")
            and rect
            and size
            and (size[0] > rect["width"] or size[1] > rect["height"])
        ):
            rows.append(identifier)
    return rows


def assess(checkpoints: list[dict], actions: list[dict], gate: dict) -> dict:
    by_id = {row.get("id"): row for row in checkpoints}
    character_first = by_id.get("01-character-from-hud") or {}
    life = by_id.get("02-life-replaces-character") or {}
    character_final = by_id.get("03-character-replaces-life") or {}
    checks = {
        "only_real_hud_pointer_actions": (
            [row.get("target") for row in actions]
            == ["hud.action.status", "hud.action.crafting", "hud.action.status"]
            and all(row.get("driver") == "pwright-cdp" for row in actions)
            and not any("xlqy_ui" in json.dumps(row) for row in actions)
        ),
        "character_opens_from_hud": (
            "Character" in character_first.get("open", [])
            and "LifeSkill" not in character_first.get("open", [])
            and character_first.get("character") is not None
        ),
        "character_does_not_block_life_skill_hud": (
            "LifeSkill" in life.get("open", [])
            and "Character" not in life.get("open", [])
            and life.get("life_skill") is not None
        ),
        "life_skill_does_not_block_character_hud": (
            "Character" in character_final.get("open", [])
            and "LifeSkill" not in character_final.get("open", [])
            and character_final.get("character") is not None
        ),
        "left_dock_never_contains_both_panels": all(
            int("Character" in row.get("open", []))
            + int("LifeSkill" in row.get("open", []))
            <= 1
            for row in checkpoints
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


def click(browser: GameBrowser, identifier: str, actions: list[dict]) -> None:
    browser.activate()
    browser.click(identifier)
    browser.ev(
        "new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(()=>r(true))))"
    )
    actions.append(
        {"driver": "pwright-cdp", "kind": "semantic-pointer", "target": identifier}
    )


def wait_open(browser: GameBrowser, opened: str, closed: str) -> None:
    projection = "character" if opened == "Character" else "life_skill"
    browser.wait(
        "(()=>{const s=JSON.parse(window.xlqy_ui_state()),"
        "r=JSON.parse(window.xlqy_render());return s.open.includes("
        + json.dumps(opened)
        + ")&&!s.open.includes("
        + json.dumps(closed)
        + ")&&r.window?.open?.includes("
        + json.dumps(opened)
        + ")&&!r.window?.open?.includes("
        + json.dumps(closed)
        + ")&&r.window?."
        + projection
        + "!=null;})()"
    )


def checkpoint(browser: GameBrowser, identifier: str, output: Path) -> dict:
    browser.activate()
    view = render(browser)
    state = browser.ev("JSON.parse(window.xlqy_ui_state())")
    screenshot = output / f"{identifier}.png"
    browser.pw("screenshot", "--filename", str(screenshot.resolve()))
    return {
        "id": identifier,
        "screenshot": screenshot.name,
        "open": state.get("open") or [],
        "character": (view.get("window") or {}).get("character"),
        "life_skill": (view.get("window") or {}).get("life_skill"),
        "overflow": overflow(
            view,
            ("window.Character", "character", "window.LifeSkill", "life-skill"),
        ),
    }


def close(browser: GameBrowser) -> None:
    try:
        browser.activate()
        browser.pw("close")
    except Exception:  # noqa: BLE001, S110 - retain the primary result
        pass


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--url", required=True)
    parser.add_argument("--character", required=True)
    parser.add_argument("--work-dir", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    options = parser.parse_args()
    options.work_dir = options.work_dir.resolve()
    options.out = options.out.resolve()
    assert not options.work_dir.exists(), "task-specific Pwright directory already exists"
    assert not options.out.exists(), "preserve prior character evidence"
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
        "scenario": "character-life-skill-left-dock-pwright",
        "chrome": chrome,
    }
    try:
        browser.pw("open", options.url)
        browser.wait(
            "(()=>{const s=JSON.parse(window.xlqy_session_state()),"
            "r=JSON.parse(window.xlqy_render());return window.xlqy_ready===true&&"
            "s.screen==='Game'&&r.hud?.name==="
            + json.dumps(options.character)
            + "&&r.player?.sprite_drawn===true&&r.map?.ready===true;})()"
        )
        browser.ready()
        initial = browser.ev("JSON.parse(window.xlqy_ui_state()).open")
        assert "Character" not in initial and "LifeSkill" not in initial, initial
        view = render(browser)
        gate = {
            "player_sprite": (view.get("player") or {}).get("sprite_drawn"),
            "actor_failures": (view.get("actor_sprites") or {}).get("failed"),
            "actor_loaded": (view.get("actor_sprites") or {}).get("loaded"),
            "actor_count": view.get("actor_count"),
            "map_ready": (view.get("map") or {}).get("ready"),
            "map_texture_failures": ((view.get("map") or {}).get("textures") or {}).get(
                "failed"
            ),
        }

        click(browser, "hud.action.status", actions)
        wait_open(browser, "Character", "LifeSkill")
        checkpoints.append(checkpoint(browser, "01-character-from-hud", options.out))

        click(browser, "hud.action.crafting", actions)
        wait_open(browser, "LifeSkill", "Character")
        checkpoints.append(
            checkpoint(browser, "02-life-replaces-character", options.out)
        )

        click(browser, "hud.action.status", actions)
        wait_open(browser, "Character", "LifeSkill")
        checkpoints.append(
            checkpoint(browser, "03-character-replaces-life", options.out)
        )

        result = assess(checkpoints, actions, gate)
        report.update(
            status="passed" if result["passed"] else "failed",
            passed=result["passed"],
            checks=result["checks"],
            gate=gate,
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
