"""AAA guards for the natural Run probe's initial clock arrangement."""

from __future__ import annotations

import importlib.util
import json
from pathlib import Path
from types import SimpleNamespace

import pytest


PATH = Path(__file__).with_name("assistant-reaffirm-peer-pwright.py")
SPEC = importlib.util.spec_from_file_location("assistant_reaffirm_peer_pwright", PATH)
assert SPEC is not None and SPEC.loader is not None
SUBJECT = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(SUBJECT)


class Browser:
    def __init__(self, role: str, calls: list):
        self.role, self.calls = role, calls

    def ev(self, expression: str):
        self.calls.append((self.role, "eval", expression))
        return {"paused": True, "seconds": 1} if expression.endswith(".timeline") else True

    def wait(self, expression: str):
        self.calls.append((self.role, "wait", expression))


def arrange(monkeypatch, fail_peer=False):
    calls = []
    owner, peer = Browser("owner", calls), Browser("peer", calls)
    args = SimpleNamespace(backend_url="http://example:14994", url="http://example:9391/site/")
    report = {"fixture": {"players": {
        role: {"account": role, "name": role} for role in ("owner", "peer")}}}
    monkeypatch.setattr(SUBJECT, "server_clock",
                        lambda backend, command: calls.append(("server", command)))
    monkeypatch.setattr(SUBJECT.MOTION, "select",
                        lambda browser: calls.append((browser.role, "select")))

    def login(browser, url, account, name):
        calls.append((browser.role, "login"))
        if fail_peer and browser.role == "peer":
            raise RuntimeError("peer login failed")
        return {"opened": True}

    monkeypatch.setattr(SUBJECT.MOTION, "login_seeded", login)
    return owner, peer, args, report, calls


def test_backend_and_first_client_are_paused_before_second_login(monkeypatch) -> None:
    # Arrange
    owner, peer, args, report, calls = arrange(monkeypatch)

    # Act
    SUBJECT.prepare_accounts(owner, peer, args, report)

    # Assert
    assert calls[0] == ("server", "pause")
    assert calls.index(("owner", "eval", "window.xlqy_time('pause',0);true")) < calls.index(("peer", "login"))
    assert report["paused"] and report["owner_clock_paused"] and report["peer_clock_paused"]
    assert report["clock_setup"]["server_paused_before_login"] is True


def test_partial_login_keeps_exact_pause_ownership_for_cleanup(monkeypatch) -> None:
    # Arrange
    owner, peer, args, report, calls = arrange(monkeypatch, fail_peer=True)

    # Act
    with pytest.raises(RuntimeError, match="peer login failed"):
        SUBJECT.prepare_accounts(owner, peer, args, report)

    # Assert
    assert report["paused"] and report["owner_clock_paused"]
    assert "peer_clock_paused" not in report
    assert calls[0] == ("server", "pause")


def test_both_render_clocks_advance_before_server_packet_delivery(monkeypatch) -> None:
    # Arrange
    owner, peer, args, report, calls = arrange(monkeypatch)
    monkeypatch.setattr(SUBJECT, "server_clock",
                        lambda backend, command, milliseconds: calls.append(("server", command, milliseconds)))

    # Act
    SUBJECT.advance_pair(owner, peer, args.backend_url, 100)

    # Assert
    assert calls[-1] == ("server", "advance", 100)
    assert calls.index(("owner", "eval", "window.xlqy_time('advance',100);true")) < len(calls) - 1
    assert calls.index(("peer", "eval", "window.xlqy_time('advance',100);true")) < len(calls) - 1


def test_sample_distinguishes_drawn_pose_authority_and_clock_bases(monkeypatch) -> None:
    # Arrange
    owner, peer, args, report, calls = arrange(monkeypatch)
    owner_view = {"timeline": {"paused": True, "seconds": 2}, "player": {
        "predicted": [10, 20], "sprite_drawn": True, "server_motion": {"movement_id": 9}}}
    owner.ev = lambda expression: owner_view
    peer.ev = lambda expression: {"paused": True, "seconds": 3}
    remote = {"remote": {"world_x": 300, "world_y": 400, "frame_url": "/run",
                         "render_intent": {"world_position": [100, 200], "state": 2}}}
    monkeypatch.setattr(SUBJECT.MOTION, "actor_view", lambda browser, actor: remote)
    monkeypatch.setattr(SUBJECT.MOTION, "peer_sprite_gate", lambda view, actor: True)

    # Act
    row = SUBJECT.sample(owner, peer, "actor", 100, 10000)

    # Assert
    assert row["peer"] == [100, 200] and row["peer_authoritative"] == [300, 400]
    assert row["peer_position_basis"] == "render_intent.world_position"
    assert row["owner_render_time_ms"] == 2000 and row["peer_render_time_ms"] == 3000
    assert row["server_clock_ms"] == 10100 and row["server_clock_basis"].startswith("derived:")
    assert row["both_render_clocks_paused"] is True


def test_initialize_mainloop_uses_due_poll_then_verifies_counter_zero(monkeypatch) -> None:
    # Arrange
    owner, peer, args, report, calls = arrange(monkeypatch)
    before = {"mainloop_initialized": 0, "mainloop_counter": 0, "sim_ms": 1000,
              "next_assistant_poll_due_ms": 1100}
    after = {"mainloop_initialized": 1, "mainloop_counter": 0, "sim_ms": 1120,
             "mainloop_last_ms": 1120, "mainloop_next_due_ms": 2120}
    phases = iter((before, after))
    monkeypatch.setattr(SUBJECT.MOTION, "scheduler_phase", lambda *unused: next(phases))
    monkeypatch.setattr(SUBJECT, "advance_natural_pair", lambda *arguments:
                        calls.append(("natural", arguments[-1])) or {"before": before, "after": after})

    # Act
    trace = SUBJECT.initialize_mainloop(owner, peer, args.backend_url, "owner")

    # Assert
    assert calls == [("natural", 3)]
    assert trace["after"]["mainloop_counter"] == 0 and trace["after"]["mainloop_initialized"] == 1


def test_prestart_callback_credit_is_rejected_not_silently_reset(monkeypatch) -> None:
    # Arrange
    owner, peer, args, report, calls = arrange(monkeypatch)
    monkeypatch.setattr(SUBJECT.MOTION, "scheduler_phase",
                        lambda *unused: {"mainloop_initialized": 1, "mainloop_counter": 1})

    # Act
    with pytest.raises(AssertionError, match="before the first MainLoop callback"):
        SUBJECT.initialize_mainloop(owner, peer, args.backend_url, "owner")

    # Assert
    assert calls == []


def test_next_callback_is_derived_from_phase_and_acknowledged(monkeypatch) -> None:
    # Arrange
    owner, peer, args, report, calls = arrange(monkeypatch)
    before = {"mainloop_initialized": 1, "mainloop_counter": 0, "sim_ms": 1120,
              "mainloop_next_due_ms": 2120}
    after = {**before, "mainloop_counter": 1, "sim_ms": 2120}
    monkeypatch.setattr(SUBJECT.MOTION, "scheduler_phase", lambda *unused: before)
    monkeypatch.setattr(SUBJECT, "advance_natural_pair", lambda *arguments:
                        calls.append(("natural", arguments[-1])) or {"before": before, "after": after})

    # Act
    trace = SUBJECT.next_mainloop(owner, peer, args.backend_url, "owner", 1)

    # Assert
    assert calls == [("natural", 25)] and trace["after"]["mainloop_counter"] == 1


def test_natural_advance_preserves_clock_order_without_explicit_ai(monkeypatch) -> None:
    # Arrange
    owner, peer, args, report, calls = arrange(monkeypatch)
    monkeypatch.setattr(SUBJECT.MOTION, "advance_natural_frames", lambda backend, frames, name, browsers:
                        calls.append(("natural_frames", frames, name, browsers)) or {"frames": frames})

    # Act
    trace = SUBJECT.advance_natural_pair(owner, peer, args.backend_url, "owner", 3)

    # Assert
    assert trace == {"frames": 3} and calls[-1] == ("natural_frames", 3, "owner", ())
    assert calls.index(("owner", "eval", "window.xlqy_time('advance',120);true")) < len(calls) - 1
    assert calls.index(("peer", "eval", "window.xlqy_time('advance',120);true")) < len(calls) - 1


def test_sample_labels_live_scheduler_clock_separately(monkeypatch) -> None:
    # Arrange
    owner, peer, args, report, calls = arrange(monkeypatch)
    owner.ev = lambda expression: {"timeline": {"paused": True, "seconds": 2}, "player": {
        "predicted": [10, 20], "sprite_drawn": True, "server_motion": {"movement_id": 9}}}
    peer.ev = lambda expression: {"paused": True, "seconds": 3}
    remote = {"remote": {"world_x": 300, "world_y": 400, "frame_url": "/run",
                         "render_intent": {"world_position": [100, 200], "state": 2}}}
    monkeypatch.setattr(SUBJECT.MOTION, "actor_view", lambda browser, actor: remote)
    monkeypatch.setattr(SUBJECT.MOTION, "peer_sprite_gate", lambda view, actor: True)
    phase = {"sim_ms": 12345, "mainloop_counter": 2, "paused": 1}

    # Act
    row = SUBJECT.sample(owner, peer, "actor", 100, 10000, phase)

    # Assert
    assert row["server_clock_ms"] == 12345 and row["server_phase"] == phase
    assert row["server_clock_basis"] == "read-only scheduler phase"


@pytest.mark.parametrize(("opt_in", "expected"), ((False, False), (True, True)))
def test_q7_cli_synchrony_gate_is_explicitly_opted_in(opt_in: bool, expected: bool) -> None:
    # Arrange
    argv = [
        "--url", "http://example.invalid:9391/site/",
        "--backend-url", "http://example.invalid:14994",
        "--expected-route", "/site/",
        "--expected-server-sha256", "a" * 64,
        "--storage-namespace", "isolated-q7",
        "--server-pid", "1",
        "--natural-phase-fixture",
        "--server-binary", "/tmp/q7-server",
        "--fixture", "/tmp/q7-fixture.json",
        "--fixture-provenance", "/tmp/q7-provenance.json",
        "--work-dir", "/tmp/q7-work",
        "--out", "/tmp/q7-evidence",
    ]
    if opt_in:
        argv.append("--require-synchrony")

    # Act
    args = SUBJECT.parse_args(argv)

    # Assert
    assert args.require_synchrony is expected


def test_default_assessment_keeps_only_the_six_original_gates(monkeypatch) -> None:
    # Arrange
    report = {}
    old_checks = {f"old_gate_{index}": True for index in range(6)}
    monkeypatch.setattr(SUBJECT.CONTRACT, "assess", lambda unused: old_checks.copy())
    monkeypatch.setattr(SUBJECT.SYNCHRONY, "assess",
                        lambda unused: pytest.fail("q7 gate must be opt-in"))

    # Act
    SUBJECT.assess_report(report, require_synchrony=False)

    # Assert
    assert report["checks"] == old_checks


def test_opt_in_assessment_keeps_six_gates_and_records_seventh_failure(monkeypatch) -> None:
    # Arrange
    clock_sample = {"server_clock_ms": 2_120, "owner_render_time_ms": 9_376,
                    "peer_render_time_ms": 9_327}
    timing = {"plan_apply": {"anchor_server_ms": 1_120,
                             "local_started_at_ms": 10_376}}
    report = {"samples": [clock_sample], "motion_timing": timing}
    old_checks = {f"old_gate_{index}": True for index in range(6)}
    new_failure = {"synchronized_drawn_pose_at_shared_server_time": False}
    monkeypatch.setattr(SUBJECT.CONTRACT, "assess", lambda unused: old_checks.copy())

    def reject(unused):
        raise AssertionError(new_failure)

    monkeypatch.setattr(SUBJECT.SYNCHRONY, "assess", reject)

    # Act
    with pytest.raises(AssertionError) as failure:
        SUBJECT.assess_report(report, require_synchrony=True)

    # Assert
    assert failure.value.args[0] == new_failure
    assert report["checks"] == {**old_checks, **new_failure}
    assert report["samples"] == [clock_sample] and report["motion_timing"] == timing


def test_opt_in_assessment_requires_all_seven_gates(monkeypatch) -> None:
    # Arrange
    report = {}
    old_checks = {f"old_gate_{index}": True for index in range(6)}
    new_check = {"synchronized_drawn_pose_at_shared_server_time": True}
    monkeypatch.setattr(SUBJECT.CONTRACT, "assess", lambda unused: old_checks.copy())
    monkeypatch.setattr(SUBJECT.SYNCHRONY, "assess", lambda unused: new_check.copy())

    # Act
    SUBJECT.assess_report(report, require_synchrony=True)

    # Assert
    assert report["checks"] == {**old_checks, **new_check}
    assert len(report["checks"]) == 7 and all(report["checks"].values())


def test_opt_in_cannot_pass_if_an_original_gate_is_false(monkeypatch) -> None:
    # Arrange
    report = {}
    old_checks = {f"old_gate_{index}": index != 4 for index in range(6)}
    monkeypatch.setattr(SUBJECT.CONTRACT, "assess", lambda unused: old_checks.copy())
    monkeypatch.setattr(SUBJECT.SYNCHRONY, "assess",
                        lambda unused: pytest.fail("q7 cannot rescue a failed original gate"))

    # Act
    with pytest.raises(AssertionError) as failure:
        SUBJECT.assess_report(report, require_synchrony=True)

    # Assert
    assert failure.value.args[0] == old_checks
    assert report["checks"] == old_checks


def test_q7_cannot_reuse_a_previous_evidence_directory(tmp_path) -> None:
    # Arrange
    old_report = tmp_path / "evidence-reaffirm-3" / "report.json"
    old_report.parent.mkdir()
    old_report.write_text("immutable", encoding="utf-8")
    args = SimpleNamespace(work_dir=tmp_path / "fresh-work", out=old_report.parent)

    # Act
    with pytest.raises(AssertionError, match="preserve earlier evidence"):
        SUBJECT.require_new_evidence_paths(args)

    # Assert
    assert old_report.read_text(encoding="utf-8") == "immutable"


def test_q7_failure_report_is_persisted_only_in_fresh_directory(tmp_path) -> None:
    # Arrange
    old_report = tmp_path / "evidence-reaffirm-3" / "report.json"
    old_report.parent.mkdir()
    old_report.write_text("immutable", encoding="utf-8")
    new_out = tmp_path / "evidence-reaffirm-q7"
    new_out.mkdir()
    failure = {"status": "failed", "browser_e2e": False,
               "checks": {"synchronized_drawn_pose_at_shared_server_time": False},
               "samples": [{"server_clock_ms": 2_120,
                            "owner_render_time_ms": 9_376,
                            "peer_render_time_ms": 9_327}],
               "motion_timing": {"plan_apply": {"anchor_server_ms": 1_120,
                                                 "local_started_at_ms": 10_376}}}

    # Act
    path = SUBJECT.persist_report(new_out, failure)

    # Assert
    assert path == new_out / "report.json"
    assert json.loads(path.read_text(encoding="utf-8")) == failure
    assert old_report.read_text(encoding="utf-8") == "immutable"
