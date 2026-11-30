"""Offline contract checks for the dedicated Chrome/Pwright continuation gate."""

from __future__ import annotations

import copy
import importlib.util
import json
import tempfile
import unittest
from pathlib import Path


def subject():
    path = Path(__file__).with_name("assistant-manual-skill-continuation-pwright.py")
    spec = importlib.util.spec_from_file_location("manual_skill_continuation", path)
    assert spec is not None and spec.loader is not None
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


SUBJECT = subject()


def observation(running_ms: int, sequence: int) -> dict:
    return {
        "player": {"sprite_drawn": True},
        "actors": {"failed": 0},
        "assistant": {
            "running": True,
            "run_id": 7,
            "runtime_revision": 1,
            "stop_reason": "none",
            "statistics": {"running_ms": running_ms, "sequence": sequence},
        },
    }


def evidence() -> dict:
    return {
        "pointer_actions": [
            {"driver": "real-pointer", "button": "right"},
            {"driver": "real-pointer", "button": "right"},
        ],
        "accepted": {"result": "accepted", "skill_id": SUBJECT.SKILL_ID},
        "rejected": {
            "result": "rejected", "skill_id": SUBJECT.SKILL_ID,
            "reason": "cooldown",
        },
        "started": observation(0, 0),
        "after_accepted": observation(0, 0),
        "first_statistics_refresh": {"running_ms": 1_000, "sequence": 1},
        "after_first_tick": observation(1_000, 1),
        "after_rejected": observation(1_000, 1),
        "second_statistics_refresh": {"running_ms": 2_000, "sequence": 2},
        "after_second_tick": observation(2_000, 2),
        "first_tick": {
            "before": {"mainloop_counter": 0},
            "after": {"mainloop_counter": 1},
        },
        "release_tail": {
            "before": {"mainloop_counter": 1},
            "after": {"mainloop_counter": 1},
            "frames": 10,
            "server_delta_ms": 400,
        },
        "second_tick": {
            "before": {"mainloop_counter": 1},
            "after": {"mainloop_counter": 2},
        },
        "transport": {"gap": False, "events": []},
    }


MUTATIONS = [
        lambda report: report["after_accepted"]["assistant"].update(running=False),
        lambda report: report["after_rejected"]["assistant"].update(run_id=8),
        lambda report: report["first_tick"]["after"].update(mainloop_counter=0),
        lambda report: report["release_tail"]["after"].update(mainloop_counter=2),
        lambda report: report["after_second_tick"]["assistant"]["statistics"].update(
            running_ms=1_000
        ),
        lambda report: report["rejected"].update(result="accepted"),
        lambda report: report["transport"]["events"].append(
            {"event": "motion_stopped", "reason": "manual_override"}
        ),
        lambda report: report["pointer_actions"][0].update(driver="console"),
]


class ManualSkillContinuationContract(unittest.TestCase):
    def test_accept_and_rejection_require_two_natural_mainloops(self) -> None:
        # Arrange
        report = evidence()

        # Act
        checks = SUBJECT.assess(report)

        # Assert
        self.assertTrue(all(checks.values()))
        self.assertTrue(checks["first_natural_mainloop"])
        self.assertTrue(checks["second_natural_mainloop"])

    def test_assessment_fails_closed_without_full_continuation_proof(self) -> None:
        for mutation in MUTATIONS:
            with self.subTest(mutation=mutation):
                # Arrange
                report = copy.deepcopy(evidence())
                mutation(report)

                # Act / Assert
                with self.assertRaises(AssertionError):
                    SUBJECT.assess(report)

    def test_source_gate_pins_original_client_and_real_skill_definition(self) -> None:
        # Arrange / Act
        if not SUBJECT.ORIGINAL_SOURCE_ROOT.is_dir():
            self.skipTest("set XLQY_ORIGINAL_SOURCE to a local original-source checkout")
        source = SUBJECT.source_gate()

        # Assert
        self.assertEqual(source["skill_id"], SUBJECT.SKILL_ID)
        self.assertEqual(len(source["source_assistant_sha256"]), 64)
        self.assertEqual(len(source["source_game_sha256"]), 64)
        self.assertEqual(len(source["skill_sha256"]), 64)

    def test_fixture_gate_requires_exact_seeded_declaration_identity(self) -> None:
        # Arrange
        fixture = (
            SUBJECT.ROOT
            / "server/crates/test-world/tests/fixtures/right-click-skill.world.json"
        )
        seeded = {
            "world_id": "skills/right-click-targetless",
            "declaration_sha256": SUBJECT.sha256(fixture),
            "random_seed": 260928,
            "clock": {"kind": "controlled", "unix_ms": 1790553600000},
            "resolved": {"character_count": 1},
            "initial_player_revisions": [{}],
            "storage_namespace": "xlqy3_test_world_offline_contract",
        }
        with tempfile.TemporaryDirectory(prefix="xlqy-manual-skill-contract-") as directory:
            provenance = Path(directory) / "provenance.json"
            provenance.write_text(json.dumps(seeded), encoding="utf-8")

            # Act / Assert
            self.assertEqual(
                SUBJECT.fixture_gate(fixture, provenance)["declaration_sha256"],
                seeded["declaration_sha256"],
            )
            seeded["declaration_sha256"] = "0" * 64
            provenance.write_text(json.dumps(seeded), encoding="utf-8")
            with self.assertRaises(AssertionError):
                SUBJECT.fixture_gate(fixture, provenance)
