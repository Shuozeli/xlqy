"""AAA mutation tests keep the four-role browser report fail closed."""

from __future__ import annotations

import ast
import copy
import importlib.util
import unittest
from pathlib import Path


path = Path(__file__).with_name("assistant-team-distant-four-role-contract.py")
spec = importlib.util.spec_from_file_location("team_distant_contract", path)
assert spec is not None and spec.loader is not None
contract = importlib.util.module_from_spec(spec)
spec.loader.exec_module(contract)


def actor(name: str) -> dict:
    return {"id": "entity/player/" + name, "kind": "player",
            "has_sprite": True, "rendered_as": "sprite",
            "frame_url": f"/assets/{name}-frame.png",
            "texture_url": f"/assets/{name}-sheet.png"}


def view(name: str, map_name: str, point: list[int], players: list[dict],
         team: list[str] | None = None) -> dict:
    return {"player_name": name, "map": map_name, "point": point,
            "player_drawn": True, "assets_loaded": True,
            "players": players, "team": team or []}


def plan(movement_id: int, seq: int, start: list[int],
         endpoint: list[int], raw_dest: list[int] | None = None) -> dict:
    return {"event": "motion_plan", "id": "entity/player/DistantOwn",
            "map_id": contract.CITY, "from": start,
            "endpoint": endpoint, "raw_dest": raw_dest or endpoint,
            "waypoint_count": 12, "speed": 4,
            "movement_id": movement_id, "server_time_ms": 1787788802000,
            "mounted": False, "seq": seq}


def stop(movement_id: int, seq: int, position: list[int],
         server_time_ms: int = 1787788804000) -> dict:
    return {"event": "motion_stopped", "id": "entity/player/DistantOwn",
            "map_id": contract.CITY, "position": position,
            "movement_id": movement_id, "server_time_ms": server_time_ms,
            "reason": "blocked", "seq": seq}


def valid_report() -> dict:
    fixture = {
        "owner": {"account": "a", "name": "DistantOwn", "map": contract.CITY,
                  "point": [8142, 7777]},
        "far": {"account": "b", "name": "DistantFar", "map": contract.CITY,
                "point": [9360, 8832]},
        "near": {"account": "c", "name": "DistantNear", "map": contract.CITY,
                 "point": [8206, 7777]},
        "other": {"account": "d", "name": "DistantMap",
                  "map": contract.OTHER_MAP, "point": [5536, 7312]},
    }
    initial = plan(2, 21, [8142, 7777], [8160, 15536], [9734, 18406])
    blocked = stop(2, 22, [8352, 7888])
    replanned = plan(3, 23, [8352, 7888], [8160, 15536])
    owner = actor("DistantOwn")
    far = actor("DistantFar")
    return {
        "fixture": {"players": fixture},
        "source_path": {
            "request_end": [9734, 18406], "effective_end": [8160, 15536],
            "waypoints": [[8160, 7777 + 32 * step] for step in range(1, 12)]
            + [[8160, 15536]],
        },
        "after_leave_geometry": {"path": {
            "request_end": [8160, 15536], "effective_end": [8160, 15536],
            "waypoints": [[8160, 7777 + 32 * step] for step in range(1, 12)]
            + [[8160, 15536]],
        }},
        "websockets": {role: {"opened": True} for role in fixture},
        "baseline": {
            "owner": view("DistantOwn", contract.CITY, [8142, 7777], []),
            "far": view("DistantFar", contract.CITY, [9360, 8832], []),
            "near": view("DistantNear", contract.CITY, [8206, 7777], [owner]),
            "other": view("DistantMap", contract.OTHER_MAP, [5536, 7312], []),
        },
        "joined": {
            "owner": view("DistantOwn", contract.CITY, [8142, 7777],
                          [far], ["DistantOwn", "DistantFar"]),
            "far": view("DistantFar", contract.CITY, [9360, 8832],
                        [owner], ["DistantOwn", "DistantFar"]),
            "near": view("DistantNear", contract.CITY, [8206, 7777], [owner]),
            "other": view("DistantMap", contract.OTHER_MAP, [5536, 7312], []),
        },
        "pre_start_events": {role: [] for role in fixture},
        "pre_start_transport_gap": {role: False for role in fixture},
        "events": {
            "owner": [initial, blocked, replanned],
            "far": [{**initial, "seq": 31}, {**blocked, "seq": 32},
                    {**replanned, "seq": 33}],
            "near": [{**initial, "seq": 41}, {**blocked, "seq": 42},
                     {**replanned, "seq": 43}],
            "other": [],
        },
        "phase_views": {"initial_far": {"owner_motion_state": 2,
                                        "owner_has_sprite": True}},
        "assistant_run_id": 1, "assistant_run_id_after": 1,
        "after_leave": {
            "far_team": [], "owner_team": ["DistantOwn"],
            "far_still_has_owner": True,
            "owner_stop": stop(3, 24, [8480, 7952], 1787788808000),
            "near_stop": stop(3, 44, [8480, 7952], 1787788808000),
            "far_private_motion": [], "far_transport_gap": False,
        },
        "post_leave_events": {
            "owner": [stop(3, 24, [8480, 7952], 1787788808000)],
            "far": [],
            "near": [stop(3, 44, [8480, 7952], 1787788808000)],
            "other": [],
        },
        "after_refresh": {
            "member_point": [9952, 8832], "far_owner_actor": None,
            "far_team": [],
            "transport": [{"event": "resync", "reason": "npc_visibility"}],
            "transport_gap": False,
        },
        "transport_gap": {role: False for role in fixture},
    }


class FourRoleContractTests(unittest.TestCase):
    def test_boot_diagnostics_fail_on_real_script_errors_but_allow_one_unknown_retry(self):
        # Arrange
        runner = Path(__file__).with_name("assistant-team-distant-four-role-pwright.py")
        tree = ast.parse(runner.read_text(encoding="utf-8"))
        function = next(node for node in tree.body
                        if isinstance(node, ast.FunctionDef)
                        and node.name == "definite_boot_failure")
        namespace: dict = {}
        exec(compile(ast.Module(body=[function], type_ignores=[]), str(runner), "exec"),
             namespace)
        failed = namespace["definite_boot_failure"]
        # Act / Assert
        self.assertTrue(failed({"page": {"errors": [
            {"kind": "javascript", "message": "module failed"}]}}))
        self.assertTrue(failed({"page": {"resources": [
            {"name": "bundle.wasm", "status": 404}]}}))
        self.assertFalse(failed({"page": {"errors": [], "resources": [
            {"name": "bundle.wasm", "status": 200}]}}))
        source = runner.read_text(encoding="utf-8")
        self.assertLess(source.index('report.setdefault("failure_boot", {})[role] = boot_diagnostic'),
                        source.index('report.setdefault("failure_views", {})[role] = compact_view'))

    def test_server_sha_is_derived_from_source_binary_and_seeder_provenance(self):
        # Arrange
        source = Path(__file__).with_name(
            "assistant-team-distant-four-role-pwright.py"
        ).read_text(encoding="utf-8")
        # Act / Assert
        self.assertNotIn('add_argument("--expected-server-sha256"', source)
        self.assertIn('source_sha = sha256(args.source_build_binary)', source)
        self.assertIn('isolated_sha = sha256(args.server_binary)', source)
        self.assertIn('source_sha == isolated_sha == report["fixture"]["build_identity"]', source)

    def test_replan_source_reconstruction_uses_requested_destination(self):
        # Arrange
        source = Path(__file__).with_name(
            "assistant-team-distant-four-role-pwright.py"
        ).read_text(encoding="utf-8")
        # Act / Assert
        self.assertIn('LIVE.path_request(args.backend_url, second["from"], second["raw_dest"])', source)
        self.assertIn('followup["request_end"] == second["raw_dest"]', source)
        self.assertIn('followup["effective_end"] == second["endpoint"]', source)

    def test_origin_upgrade_gate_runs_before_any_chrome_tab(self):
        # Arrange
        runner = Path(__file__).with_name("assistant-team-distant-four-role-pwright.py")
        source = runner.read_text(encoding="utf-8")
        # Act
        preflight = source.index('report["origin_preflight"] = origin_preflight')
        require_upgrade = source.index('assert report["origin_preflight"]["http_status"] == 101')
        chrome_start = source.index('subprocess.run(["chrome-cdp", "start"]')
        # Assert
        self.assertLess(preflight, require_upgrade)
        self.assertLess(require_upgrade, chrome_start)

    def test_browser_waits_and_snapshots_activate_their_role_first(self):
        # Arrange
        runner = Path(__file__).with_name("assistant-team-distant-four-role-pwright.py")
        tree = ast.parse(runner.read_text(encoding="utf-8"))
        functions = [node for node in tree.body if isinstance(node, ast.FunctionDef)]
        helpers = [node for node in functions if node.name == "wait_active"]
        screenshots = [node for node in functions if node.name == "screenshot_active"]
        snapshots = [node for node in functions if node.name == "compact_view"]
        # Act
        raw_waits = [(function.name, node) for function in functions
                     for node in ast.walk(function)
                     if isinstance(node, ast.Call)
                     and isinstance(node.func, ast.Attribute)
                     and node.func.attr == "wait"]
        raw_screenshots = [(function.name, node) for function in functions
                           for node in ast.walk(function)
                           if isinstance(node, ast.Call)
                           and isinstance(node.func, ast.Attribute)
                           and node.func.attr == "pw" and node.args
                           and isinstance(node.args[0], ast.Constant)
                           and node.args[0].value == "screenshot"]
        # Assert
        self.assertEqual(len(helpers), 1)
        self.assertEqual(len(screenshots), 1)
        self.assertEqual(len(snapshots), 1)
        self.assertEqual(len(raw_waits), 1)
        self.assertEqual(raw_waits[0][0], "wait_active")
        self.assertEqual(ast.unparse(helpers[0].body[-2]), "PEER.select(browser)")
        self.assertEqual(ast.unparse(helpers[0].body[-1]), "browser.wait(expression)")
        self.assertEqual(len(raw_screenshots), 1)
        self.assertEqual(raw_screenshots[0][0], "screenshot_active")
        self.assertEqual(ast.unparse(screenshots[0].body[0]), "PEER.select(browser)")
        self.assertEqual(ast.unparse(snapshots[0].body[0]), "PEER.select(browser)")

    def test_valid_four_role_proof_passes_all_eight_gates(self):
        # Arrange
        report = valid_report()
        # Act
        checks = contract.assess(report)
        # Assert
        self.assertEqual(len(checks), 8)
        self.assertTrue(all(checks.values()), checks)

    def test_missing_distant_actor_introduction_is_not_a_pass(self):
        # Arrange
        report = valid_report()
        report["joined"]["far"]["players"].clear()
        # Act / Assert
        with self.assertRaises(AssertionError):
            contract.assess(report)

    def test_forged_far_movement_id_is_not_a_pass(self):
        # Arrange
        report = valid_report()
        report["events"]["far"][2]["movement_id"] = 9
        # Act / Assert
        with self.assertRaises(AssertionError):
            contract.assess(report)

    def test_initial_raw_destination_must_match_independent_source_path(self):
        # Arrange
        report = valid_report()
        for role in ("owner", "far", "near"):
            report["events"][role][0]["raw_dest"] = [8160, 15536]
        # Act / Assert
        with self.assertRaises(AssertionError):
            contract.assess(report)

    def test_missing_initial_raw_destination_is_not_a_pass(self):
        # Arrange
        report = valid_report()
        report["events"]["far"][0].pop("raw_dest")
        # Act / Assert
        with self.assertRaises(AssertionError):
            contract.assess(report)

    def test_replan_raw_destination_must_match_at_all_three_clients(self):
        # Arrange
        report = valid_report()
        report["events"]["far"][2]["raw_dest"] = [15744, 14096]
        # Act / Assert
        with self.assertRaises(AssertionError):
            contract.assess(report)

    def test_replan_raw_destination_must_match_independent_source_path(self):
        # Arrange
        report = valid_report()
        for role in ("owner", "far", "near"):
            report["events"][role][2]["raw_dest"] = [15744, 14096]
        # Act / Assert
        with self.assertRaises(AssertionError):
            contract.assess(report)

    def test_malformed_raw_destination_is_not_a_pass(self):
        # Arrange
        report = valid_report()
        for role in ("owner", "far", "near"):
            report["events"][role][0]["raw_dest"] = [True, 18406]
        # Act / Assert
        with self.assertRaises(AssertionError):
            contract.assess(report)

    def test_missing_post_leave_replan_destination_is_not_a_pass(self):
        # Arrange
        report = valid_report()
        owner_plan = plan(4, 25, [8480, 7952], [11680, 2928])
        near_plan = {**owner_plan, "seq": 45}
        owner_plan.pop("raw_dest")
        near_plan.pop("raw_dest")
        report["post_leave_events"]["owner"].append(owner_plan)
        report["post_leave_events"]["near"].append(near_plan)
        # Act / Assert
        with self.assertRaises(AssertionError):
            contract.assess(report)

    def test_other_map_private_plan_is_not_a_pass(self):
        # Arrange
        report = valid_report()
        report["events"]["other"].append(copy.deepcopy(report["events"]["owner"][0]))
        # Act / Assert
        with self.assertRaises(AssertionError):
            contract.assess(report)

    def test_near_nonteam_duplicate_private_copy_is_not_a_pass(self):
        # Arrange
        report = valid_report()
        report["events"]["near"].append(copy.deepcopy(report["events"]["near"][0]))
        # Act / Assert
        with self.assertRaises(AssertionError):
            contract.assess(report)

    def test_roster_leave_must_end_far_private_relay(self):
        # Arrange
        report = valid_report()
        report["after_leave"]["far_private_motion"].append(
            copy.deepcopy(report["after_leave"]["owner_stop"]))
        # Act / Assert
        with self.assertRaises(AssertionError):
            contract.assess(report)

    def test_post_leave_stop_must_not_leak_to_other_map(self):
        # Arrange
        report = valid_report()
        report["post_leave_events"]["other"].append(
            copy.deepcopy(report["post_leave_events"]["owner"][0]))
        # Act / Assert
        with self.assertRaises(AssertionError):
            contract.assess(report)

    def test_post_leave_same_tick_replan_is_valid_when_public_streams_match(self):
        # Arrange
        report = valid_report()
        owner_plan = plan(4, 25, [8480, 7952], [11680, 2928])
        near_plan = {**owner_plan, "seq": 45}
        report["post_leave_events"]["owner"].append(owner_plan)
        report["post_leave_events"]["near"].append(near_plan)
        # Act / Assert
        self.assertTrue(all(contract.assess(report).values()))
        report["post_leave_events"]["near"][1]["movement_id"] = 99
        with self.assertRaises(AssertionError):
            contract.assess(report)

    def test_roster_leave_does_not_immediately_delete_actor(self):
        # Arrange
        report = valid_report()
        report["after_leave"]["far_still_has_owner"] = False
        # Act / Assert
        with self.assertRaises(AssertionError):
            contract.assess(report)

    def test_source_refresh_requires_actual_threshold_and_removal(self):
        # Arrange
        report = valid_report()
        report["after_refresh"]["member_point"] = [9872, 8832]
        # Act / Assert
        with self.assertRaises(AssertionError):
            contract.assess(report)

    def test_source_refresh_accepts_half_cell_path_snap_but_not_y_drift(self):
        # Arrange
        report = valid_report()
        report["after_refresh"]["member_point"] = [9888, 8848]
        # Act / Assert
        self.assertTrue(all(contract.assess(report).values()))
        report["after_refresh"]["member_point"][1] = 8864
        with self.assertRaises(AssertionError):
            contract.assess(report)

    def test_transport_history_gap_is_not_a_pass(self):
        # Arrange
        report = valid_report()
        report["transport_gap"]["near"] = True
        # Act / Assert
        with self.assertRaises(AssertionError):
            contract.assess(report)

    def test_pre_start_history_gap_is_not_a_pass(self):
        # Arrange
        report = valid_report()
        report["pre_start_transport_gap"]["far"] = True
        # Act / Assert
        with self.assertRaises(AssertionError):
            contract.assess(report)


if __name__ == "__main__":
    unittest.main()
