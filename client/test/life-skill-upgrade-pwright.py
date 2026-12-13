"""Real-pointer life-skill upgrade and reconnect persistence proof."""

import argparse
import json
import subprocess
from pathlib import Path

from gameplay_browser import GameBrowser
from gameplay_browser.driver import E2E_CHROME  # noqa: E402


def label(browser: GameBrowser, identifier: str) -> str:
    return browser.ev(
        "JSON.parse(window.xlqy_render()).ui_trace.nodes"
        f".find(n=>n.id==={json.dumps(identifier)}).paint[0].value"
    )


def skill(browser: GameBrowser) -> dict:
    return browser.ev(
        "JSON.parse(window.xlqy_render()).window.skill.skills"
        ".find(s=>s.skill_id==='生活/挖矿')"
    )


def tooltip(browser: GameBrowser) -> list[str]:
    return browser.ev(
        "JSON.parse(window.xlqy_render()).ui_trace.nodes"
        ".filter(n=>n.id.startsWith('skills.tooltip.line.'))"
        ".flatMap(n=>n.paint.map(p=>p.value).filter(Boolean))"
    )


def prepare_output(report: Path) -> Path:
    assert not report.exists(), "preserve prior evidence"
    screenshot = report.with_suffix(".png")
    assert not screenshot.exists(), "preserve prior screenshot evidence"
    report.parent.mkdir(parents=True, exist_ok=True)
    return screenshot


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--url", required=True)
    parser.add_argument("--account", required=True)
    parser.add_argument("--character", required=True)
    parser.add_argument("--work-dir", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    options = parser.parse_args()
    screenshot = prepare_output(options.out)
    options.work_dir.mkdir(parents=True, exist_ok=True)
    subprocess.run([E2E_CHROME, "start"], check=True, capture_output=True, text=True)
    subprocess.run([E2E_CHROME, "status"], check=True, capture_output=True, text=True)

    browser = GameBrowser(options.work_dir)
    report = {
        "status": "running",
        "scenario": "life-skill-source-boundary-upgrade-reconnect",
        "steps": [],
    }
    try:
        browser.pw("open", options.url)

        # Arrange: the authoritative fixture begins at the exact source gate.
        # Ranks 1 to 5 of 采矿 are free, so rank 6 is the first one that costs a point.
        browser.wait(
            "(() => {const s=JSON.parse(window.xlqy_session_state());"
            "const r=JSON.parse(window.xlqy_render());"
            f"return s.screen==='Game'&&s.account==={json.dumps(options.account)}"
            f"&&r.hud?.name==={json.dumps(options.character)};}})()"
        )
        browser.ready()
        browser.click("hud.action.skill")
        browser.wait("JSON.parse(window.xlqy_ui_state()).open.includes('Skill')")
        browser.click("skills.tab.3")
        # The 生活 page paints its icons on the next frame after the tab click.
        browser.wait(
            "JSON.parse(window.xlqy_render()).ui_trace.nodes.some(n=>n.id==='skills.icon.生活/挖矿')"
        )
        browser.click("skills.icon.生活/挖矿")
        before = skill(browser)
        before_tooltip = tooltip(browser)
        assert before["level"] == 5 and before["can_advance"] is True, before
        # The login fix-up restores the source CheckSpcPoint allowance
        # (95d894ea1, CHAR-02/03), so the spare 生活点 follow the level, not
        # the fixture's stored value: the upgrade spends exactly one.
        life_points = int(label(browser, "skills.life-points"))
        assert life_points >= 1, life_points
        assert "熟练度 3600/3600" in before_tooltip, before_tooltip
        report["steps"].append(
            {"arranged": {"skill": before, "tooltip": before_tooltip, "life_points": life_points}}
        )

        # Act: use the original right-click allocation gesture once.
        browser.click("skills.icon.生活/挖矿", secondary=True)

        # Assert: server authority spends exactly one point and resets mastery.
        browser.wait(
            "(()=>{const r=JSON.parse(window.xlqy_render());"
            "const s=r.window.skill.skills.find(s=>s.skill_id==='生活/挖矿');"
            "return s?.level===6&&r.last_action?.result==='accepted';})()"
        )
        assert label(browser, "skills.life-points") == str(life_points - 1)
        browser.click("skills.icon.生活/挖矿")
        upgraded = skill(browser)
        upgraded_tooltip = tooltip(browser)
        assert "熟练度 0/4900" in upgraded_tooltip, upgraded_tooltip
        report["steps"].append(
            {
                "upgraded": {
                    "skill": upgraded,
                    "tooltip": upgraded_tooltip,
                    "life_points": life_points - 1,
                }
            }
        )

        # Act: reload through the real browser and reconnect to the same account.
        browser.pw("reload")
        browser.wait(
            "(() => {const s=JSON.parse(window.xlqy_session_state());"
            "const r=JSON.parse(window.xlqy_render());"
            f"return s.screen==='Game'&&s.account==={json.dumps(options.account)}"
            f"&&r.hud?.name==={json.dumps(options.character)}"
            "&&r.player?.sprite_drawn===true;})()"
        )
        browser.click("hud.action.skill")
        browser.wait("JSON.parse(window.xlqy_ui_state()).open.includes('Skill')")
        browser.click("skills.tab.3")
        # The 生活 page paints its icons on the next frame after the tab click.
        browser.wait(
            "JSON.parse(window.xlqy_render()).ui_trace.nodes.some(n=>n.id==='skills.icon.生活/挖矿')"
        )

        # Assert: level, reset proficiency and remaining points all persisted.
        reloaded = skill(browser)
        assert reloaded["level"] == 6, reloaded
        assert label(browser, "skills.life-points") == str(life_points - 1)
        browser.click("skills.icon.生活/挖矿")
        reloaded_tooltip = tooltip(browser)
        assert "熟练度 0/4900" in reloaded_tooltip, reloaded_tooltip
        browser.pw("screenshot", "--filename", str(screenshot))
        report["steps"].append(
            {
                "reloaded": {
                    "skill": reloaded,
                    "tooltip": reloaded_tooltip,
                    "life_points": life_points - 1,
                }
            }
        )
        report.update(status="passed", screenshot=str(screenshot))
    except Exception as error:
        report.update(status="failed", error=str(error))
        try:
            report["failure"] = {
                "render": browser.ev("JSON.parse(window.xlqy_render())"),
                "ui": browser.ev("JSON.parse(window.xlqy_ui_state())"),
            }
        except Exception:
            pass
        raise
    finally:
        options.out.write_text(json.dumps(report, ensure_ascii=False, indent=2) + "\n")
        try:
            browser.pw("close")
        except Exception:
            pass
        print(json.dumps({"status": report["status"], "steps": len(report["steps"])}, ensure_ascii=False))


if __name__ == "__main__":
    main()
