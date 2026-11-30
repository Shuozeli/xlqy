"""Prove assigning a learned skill is inert and F2 alone casts that skill.

This is a deliberately narrow browser contract.  It records every user-visible
phase so a failure distinguishes skill picking, quick-slot assignment, panel
closing, and the actual function-key activation.
"""

from __future__ import annotations

import argparse
import importlib.util
import json
import time
import uuid
from pathlib import Path


def load_sibling(name: str, filename: str):
    path = Path(__file__).with_name(filename)
    spec = importlib.util.spec_from_file_location(name, path)
    if spec is None or spec.loader is None:
        raise ImportError(f"cannot load browser support from {path}")
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


SUPPORT = load_sibling(
    "quick_skill_assignment_support", "assistant-natural-pet-tanking-pwright.py"
)
R = "JSON.parse(window.xlqy_render())"
SUMMON_SKILL = "道家/咒术/001"


def observe(browser, phase: str, owner: str) -> dict:
    """Capture the typed UI and authoritative action boundary after one act."""
    time.sleep(0.35)
    return browser.ev(
        "(()=>{const r="
        + R
        + ",u=JSON.parse(window.xlqy_ui_state()),s=r.entities.find(e=>e.id==="
        + json.dumps("entity/summon/" + owner)
        + ");return {phase:"
        + json.dumps(phase)
        + ",last_action_seq:r.last_action_seq,last_action:r.last_action,"
        "picked_skill:u.picked_skill,open:u.open,quick_skill_ids:r.hud.quick_skill_ids,"
        "cast_preparation:r.cast_preparation,"
        "skill_presentation_events:r.skill_presentation_events,"
        "summon:s?{id:s.id,hp:s.hp,hp_max:s.hp_max,state:s.state,"
        "rendered_as:s.rendered_as,frame_url:s.frame_url}:null};})()"
    )


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--url", required=True)
    parser.add_argument("--work-dir", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    options = parser.parse_args()
    options.work_dir = options.work_dir.resolve()
    options.out = options.out.resolve()
    options.work_dir.mkdir(parents=True, exist_ok=True)
    if options.out.exists():
        raise ValueError("preserve prior evidence")
    options.out.mkdir(parents=True)

    browser = SUPPORT.GameBrowser(options.work_dir)
    report: dict[str, object] = {
        "status": "running",
        "contract": "assign-is-inert-and-f2-casts",
        "skill_id": SUMMON_SKILL,
        "phases": [],
    }
    phases: list[dict] = report["phases"]  # type: ignore[assignment]
    try:
        browser.pw("open", options.url)
        account = "qf" + uuid.uuid4().hex[:8]
        report["account"] = account
        SUPPORT.create_character(browser, account)
        owner = browser.ev(R + ".player.name")
        report["owner"] = owner

        baseline = observe(browser, "game-ready", owner)
        phases.append(baseline)
        baseline_seq = baseline["last_action_seq"]

        browser.pw("press", "s")
        browser.wait("JSON.parse(window.xlqy_ui_state()).open.includes('Skill')")
        phases.append(observe(browser, "skill-panel-open", owner))

        browser.click("skills.tab.0")
        browser.wait(
            R
            + ".ui_trace.nodes.some(n=>n.visible&&n.id==="
            + json.dumps("skills.icon." + SUMMON_SKILL)
            + ")"
        )
        phases.append(observe(browser, "combat-tab-selected", owner))

        browser.click("skills.icon." + SUMMON_SKILL)
        browser.wait(
            "JSON.parse(window.xlqy_ui_state()).picked_skill==="
            + json.dumps(SUMMON_SKILL)
        )
        picked = observe(browser, "skill-picked", owner)
        phases.append(picked)
        assert picked["last_action_seq"] == baseline_seq, (
            "picking a skill cast it",
            picked,
        )
        assert picked["summon"] is None, ("picking spawned summon", picked)

        browser.click("hud.quick-skill.1")
        browser.wait(R + ".hud.quick_skill_ids[1]===" + json.dumps(SUMMON_SKILL))
        assigned = observe(browser, "assigned-to-f2", owner)
        phases.append(assigned)
        assert assigned["picked_skill"] is None, assigned
        # The server acknowledges a durable quick-slot assignment with a
        # Skill-shaped ActionResult.  That acknowledgement is not a cast: no
        # preparation, presentation, actor transition, or summon may occur.
        assert assigned["last_action_seq"] >= baseline_seq, assigned
        assert assigned["cast_preparation"] is None, (
            "assignment began cast preparation",
            assigned,
        )
        assert not assigned["skill_presentation_events"], (
            "assignment presented a cast",
            assigned,
        )
        assert assigned["summon"] is None, ("assignment spawned summon", assigned)
        assignment_seq = assigned["last_action_seq"]

        browser.pw("press", "s")
        browser.wait("!JSON.parse(window.xlqy_ui_state()).open.includes('Skill')")
        closed = observe(browser, "skill-panel-closed", owner)
        phases.append(closed)
        assert closed["last_action_seq"] == assignment_seq, (
            "closing the skill panel cast it",
            closed,
        )

        # Pwright follows the canonical CDP/W3C key spelling.  Lower-case
        # ``f2`` is text, not the F2 function key, and dispatches no DOM key
        # event; keep the browser proof on the exact physical-key contract.
        browser.pw("press", "F2")
        browser.wait(R + ".last_action_seq>" + str(assignment_seq))
        activated = observe(browser, "f2-activated", owner)
        phases.append(activated)
        assert activated["last_action"]["result"] == "accepted", activated
        assert activated["last_action"]["skill_id"] == SUMMON_SKILL, activated

        browser.wait(
            R
            + ".entities.some(e=>e.id==="
            + json.dumps("entity/summon/" + owner)
            + "&&e.rendered_as==='sprite')"
        )
        released = observe(browser, "summon-released", owner)
        phases.append(released)
        assert released["summon"] is not None, released
        report["status"] = "passed"
        browser.pw("screenshot", "--filename", str(options.out / "summon-released.png"))
    except Exception as error:
        report.update(status="failed", error=repr(error))
        try:
            phases.append(observe(browser, "failure-observed", report.get("owner", "")))
        except Exception as diagnostic_error:  # noqa: BLE001 - preserve primary failure
            report["state_diagnostic_error"] = repr(diagnostic_error)
        try:
            browser.pw("screenshot", "--filename", str(options.out / "failure.png"))
        except Exception as diagnostic_error:  # noqa: BLE001 - preserve primary failure
            report["screenshot_diagnostic_error"] = repr(diagnostic_error)
        raise
    finally:
        try:
            browser.pw("close")
        except RuntimeError as close_error:
            report["close_error"] = repr(close_error)
        (options.out / "report.json").write_text(
            json.dumps(report, ensure_ascii=False, indent=2) + "\n"
        )
        print(json.dumps({"status": report["status"]}, ensure_ascii=False))


if __name__ == "__main__":
    main()
