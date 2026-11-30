"""Offline AAA regressions for the source partial step and paused phase proof."""

import os
from pathlib import Path

import pytest

from test_assistant_roam_same_cell_vacancy_pwright import (
    SUBJECT,
    paused_natural_report,
)

# The original C++ client source is not part of this repository; point
# XLQY_ORIGINAL_SOURCE at a local checkout to run the source gates.
ORIGINAL_SOURCE_ROOT = Path(
    os.environ.get("XLQY_ORIGINAL_SOURCE", "/path/to/original-source")
)


SOURCE_NPC = ORIGINAL_SOURCE_ROOT / "blade2/src/KmNpc.cpp"


@pytest.mark.skipif(
    not SOURCE_NPC.is_file(),
    reason="set XLQY_ORIGINAL_SOURCE to a local original-source checkout",
)
def test_source_onrun_checks_old_obstacle_before_nonterminal_partial_step() -> None:
    # Arrange: original code checks the current waypoint before it consumes it.
    source = SOURCE_NPC.read_text(encoding="latin-1")
    on_run = source.split("void KmNpc::OnRun()", 1)[1].split(
        "void KmNpc::OnAttack()", 1
    )[0]
    positions = [on_run.index(token) for token in (
        "WORD Obst = GpMap->m_MapObst.GetObst(NextX, NextY);",
        "if (Obst == MAP_OBST || (Obst && Mount < 256))",
        "if (m_X == NextX && m_Y == NextY)",
        "m_Path.m_Index++;",
        "if (m_Path.m_Index + 1 == m_Path.m_Length)",
        "if (GpMap->m_MapObst.GetObst(m_Path.GetX(), m_Path.GetY()))",
    )]
    positions.extend((
        on_run.index("NextX = m_Path.GetX();", positions[-1]),
        on_run.index("m_X += m_Speed << 1;"),
    ))
    route = [[9056, 9328], [9120, 9328], [9184, 9360]]

    # Act: the newly selected blocked node is nonterminal, so OnRun moves X by 2*4.
    stopped = SUBJECT.source_nonterminal_blocked_stop(route, 1, 4)

    # Assert: the next 40 ms frame checks the obstacle and stops at this partial pose.
    assert positions == sorted(positions)
    assert stopped == [9064, 9328]
    assert stopped != route[0]


@pytest.mark.parametrize("mutation", (
    "missing_world_frame", "extra_ai_pass", "missing_browser_advance",
    "wrong_before_phase", "zero_callback_frames",
))
def test_paused_callback_proof_rejects_missing_or_mismatched_frame_ack(
    mutation: str,
) -> None:
    # Arrange: all other proof fields retain a valid natural-paused report.
    evidence = paused_natural_report()
    callback = evidence["natural_phase_fixture"]["post_run_callback"]
    if mutation == "missing_world_frame":
        callback["after"]["world_frame_count"] -= 1
    elif mutation == "extra_ai_pass":
        callback["after"]["natural_ai_pass_count"] += 1
    elif mutation == "missing_browser_advance":
        callback["browser_delta_ms"] = 0
    elif mutation == "wrong_before_phase":
        callback["before"]["sim_ms"] -= 40
    elif mutation == "zero_callback_frames":
        callback["frames"] = 0

    # Act / Assert: no synthetic or unacknowledged callback can close this phase.
    with pytest.raises(AssertionError):
        SUBJECT.assess(evidence)
