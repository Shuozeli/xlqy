const NPC_TALK_RANGE_X: f32 = 200.0;
const NPC_TALK_RANGE_Y: f32 = 100.0;
const SOURCE_BASIC_ATTACK_APPROACH_X: f32 = 64.0;
const SOURCE_BASIC_ATTACK_APPROACH_Y: f32 = 32.0;
/// `KmGame::PeelNpc` / `DigNpc` / `GetNpc` (GameClient GameMain.cpp:4256-4300)
/// act only when `GpSpc->GetDistance(Npc) <= 100`, where
/// `KmObj::GetDistance` (blade2/src/KmObj.cpp:493-504) truncates
/// `sqrt(dx² + 4dy²)`. The server's `source_client_resource_in_range` uses the
/// same shell; a wider client gate sends a request the server refuses with
/// 距离太远.
const SOURCE_RESOURCE_DISTANCE_EXCLUSIVE: f32 = 101.0;
/// The server's inclusive physical-hit rectangle (`SOURCE_ENTITY_ACTION_RANGE`
/// in the server world), which validates every basic attack.
const SOURCE_PHYSICAL_HIT_RANGE_X: f32 = 128.0;
const SOURCE_PHYSICAL_HIT_RANGE_Y: f32 = 64.0;

/// Per-command ranges. NPC dialogue deliberately uses the relaxed 200x100
/// product range; combat keeps the original 64x32 approach threshold.
pub fn pending_action_in_range(action: &str, current: (f32, f32), target: (f32, f32)) -> bool {
    let dx = (target.0 - current.0).abs();
    let dy = (target.1 - current.1).abs();
    match action {
        "talk" => dx < NPC_TALK_RANGE_X && dy < NPC_TALK_RANGE_Y,
        "attack" => dx < SOURCE_BASIC_ATTACK_APPROACH_X && dy < SOURCE_BASIC_ATTACK_APPROACH_Y,
        "open-treasure" => dx < 80.0 && dy < 40.0,
        "harvest" | "skin" => {
            dx * dx + 4.0 * dy * dy
                < SOURCE_RESOURCE_DISTANCE_EXCLUSIVE * SOURCE_RESOURCE_DISTANCE_EXCLUSIVE
        }
        "pickup" => dx * dx + 4.0 * dy * dy < 201.0 * 201.0,
        _ => false,
    }
}

/// Source `KmNpc::DoRun` (blade2/src/KmNpc.cpp:255-262): when `FindPath`
/// fails while the player has an `m_Object`, it calls `DoWithObject` at once,
/// so `AttackObject` swings from where the actor stands even outside the
/// strict 64x32 approach box (an occupied one-step route, `EndObst &&
/// Length == 1`, or a start cell that is already the nearest reachable end).
/// Only a basic attack the server's physical-hit rectangle can still accept
/// takes that fallback; any other action, or a farther target, gives up.
pub fn source_unrouted_action_in_reach(
    action: &str,
    current: (f32, f32),
    target: (f32, f32),
) -> bool {
    action == "attack"
        && (target.0 - current.0).abs() <= SOURCE_PHYSICAL_HIT_RANGE_X
        && (target.1 - current.1).abs() <= SOURCE_PHYSICAL_HIT_RANGE_Y
}

/// Complete the source client's blocked-target fallback without weakening the
/// server's strict per-action validation. Source path waypoints are 64x32 cell
/// centres, so the closest reachable centre can sit exactly on an interaction
/// boundary. Move one source unit further inside the same cell before issuing
/// the pending command.
///
/// `None` means the authoritative path stopped genuinely out of range; callers
/// must not send the action as a fallback from that position.
pub fn source_path_interaction_approach(
    action: &str,
    route_end: (f32, f32),
    target: (f32, f32),
) -> Option<(f32, f32)> {
    if pending_action_in_range(action, route_end, target) {
        return Some(route_end);
    }

    let (range_x, range_y) = match action {
        "talk" => (NPC_TALK_RANGE_X, NPC_TALK_RANGE_Y),
        "open-treasure" => (80.0, 40.0),
        "attack" => (
            SOURCE_BASIC_ATTACK_APPROACH_X,
            SOURCE_BASIC_ATTACK_APPROACH_Y,
        ),
        // Weighted-distance shells: no single-axis boundary to step inside.
        "harvest" | "skin" | "pickup" => return None,
        _ => return None,
    };
    let dx = (target.0 - route_end.0).abs();
    let dy = (target.1 - route_end.1).abs();
    if dx > range_x || dy > range_y {
        return None;
    }

    let step_inside = |current: f32, destination: f32, distance: f32, range: f32| {
        if distance >= range {
            current + (destination - current).signum()
        } else {
            current
        }
    };
    let approach = (
        step_inside(route_end.0, target.0, dx, range_x),
        step_inside(route_end.1, target.1, dy, range_y),
    );
    pending_action_in_range(action, approach, target).then_some(approach)
}

/// Source-cell centres around an occupied NPC that are still inside the
/// original strict talk rectangle. A path request to the NPC's own blocked
/// cell can fall back outside talk range (for example 齐夫人 in 杭州城); the
/// caller filters these candidates through the live typed obstacle grid and
/// chooses the closest reachable centre.
pub fn source_interaction_retry_candidates(
    action: &str,
    target: (f32, f32),
    cell_size: (f32, f32),
) -> Vec<(f32, f32)> {
    // A corpse or resource node can also sit on an occupied or blocked cell;
    // retry the closest reachable centre inside its 100-unit shell.
    if !matches!(action, "talk" | "harvest" | "skin") || cell_size.0 <= 0.0 || cell_size.1 <= 0.0 {
        return Vec::new();
    }

    let mut candidates = Vec::new();
    for row in -3..=3 {
        for column in -3..=3 {
            let candidate = (
                target.0 + column as f32 * cell_size.0,
                target.1 + row as f32 * cell_size.1,
            );
            if candidate.0 >= 0.0
                && candidate.1 >= 0.0
                && pending_action_in_range(action, candidate, target)
            {
                candidates.push(candidate);
            }
        }
    }
    candidates
}

#[cfg(test)]
mod tests {
    use super::{
        pending_action_in_range, source_interaction_retry_candidates,
        source_path_interaction_approach,
    };

    #[test]
    fn talk_uses_strict_relaxed_axis_bounds() {
        assert!(pending_action_in_range(
            "talk",
            (1_000.0, 1_000.0),
            (1_199.0, 1_099.0)
        ));
        assert!(!pending_action_in_range(
            "talk",
            (1_000.0, 1_000.0),
            (1_200.0, 1_099.0)
        ));
        assert!(!pending_action_in_range(
            "talk",
            (1_000.0, 1_000.0),
            (1_199.0, 1_100.0)
        ));
    }

    #[test]
    fn attack_keeps_the_original_strict_approach_bounds() {
        assert!(pending_action_in_range(
            "attack",
            (1_000.0, 1_000.0),
            (1_063.0, 1_031.0)
        ));
        assert!(!pending_action_in_range(
            "attack",
            (1_000.0, 1_000.0),
            (1_064.0, 1_031.0)
        ));
    }

    #[test]
    fn resource_actions_use_the_source_client_get_distance_shell() {
        // Arrange: GetDistance = (long)sqrt(dx² + 4dy²) <= 100.
        let origin = (1_000.0, 1_000.0);
        let cases = [
            ("harvest", (1_100.0, 1_000.0), true),
            ("harvest", (1_101.0, 1_000.0), false),
            ("skin", (1_000.0, 1_050.0), true),
            ("skin", (1_000.0, 1_051.0), false),
            // Inside the old 128x64 rectangle, refused by the server shell.
            ("skin", (1_120.0, 1_000.0), false),
            ("skin", (1_064.0, 1_060.0), false),
            ("skin", (1_064.0, 1_032.0), true),
        ];

        // Act
        let results: Vec<bool> = cases
            .iter()
            .map(|(action, target, _)| pending_action_in_range(action, origin, *target))
            .collect();

        // Assert
        let expected: Vec<bool> = cases.iter().map(|(_, _, expected)| *expected).collect();
        assert_eq!(results, expected);
    }

    #[test]
    fn blocked_corpse_retry_candidates_stay_inside_the_skin_shell() {
        // Arrange
        let target = (2_080.0, 1_040.0);

        // Act
        let candidates = source_interaction_retry_candidates("skin", target, (64.0, 32.0));

        // Assert
        assert!(candidates.contains(&(2_016.0, 1_040.0)));
        assert!(candidates
            .iter()
            .all(|candidate| pending_action_in_range("skin", *candidate, target)));
        assert!(!source_interaction_retry_candidates("harvest", target, (64.0, 32.0)).is_empty());
    }

    #[test]
    fn pickup_uses_the_source_weighted_distance_shell() {
        assert!(pending_action_in_range(
            "pickup",
            (1_000.0, 1_000.0),
            (1_200.0, 1_000.0)
        ));
        assert!(!pending_action_in_range(
            "pickup",
            (1_000.0, 1_000.0),
            (1_201.0, 1_000.0)
        ));
        assert!(!pending_action_in_range(
            "pickup",
            (1_000.0, 1_000.0),
            (1_000.0, 1_101.0)
        ));
    }

    #[test]
    fn unknown_pending_actions_fail_closed() {
        assert!(!pending_action_in_range("unknown", (0.0, 0.0), (0.0, 0.0)));
    }

    #[test]
    fn source_path_boundary_is_moved_one_unit_inside_talk_range() {
        let target = (1_000.0, 1_000.0);
        assert_eq!(
            source_path_interaction_approach("talk", (800.0, 900.0), target),
            Some((801.0, 901.0))
        );
        assert!(pending_action_in_range("talk", (801.0, 901.0), target));
    }

    #[test]
    fn source_path_approach_preserves_an_already_valid_endpoint() {
        assert_eq!(
            source_path_interaction_approach("talk", (1_199.0, 1_099.0), (1_000.0, 1_000.0)),
            Some((1_199.0, 1_099.0))
        );
    }

    #[test]
    fn source_path_approach_fails_closed_when_route_stops_too_far_away() {
        assert_eq!(
            source_path_interaction_approach("talk", (700.0, 850.0), (1_000.0, 1_000.0)),
            None
        );
        assert_eq!(
            source_path_interaction_approach("unknown", (936.0, 968.0), (1_000.0, 1_000.0)),
            None
        );
    }

    #[test]
    fn blocked_npc_retry_candidates_are_source_centres_inside_talk_range() {
        let target = (15_584.0, 11_312.0);
        let candidates = source_interaction_retry_candidates("talk", target, (64.0, 32.0));
        assert!(candidates.contains(&(15_392.0, 11_376.0)));
        assert!(candidates
            .iter()
            .all(|candidate| pending_action_in_range("talk", *candidate, target)));
        assert!(source_interaction_retry_candidates("attack", target, (64.0, 32.0)).is_empty());
    }
}
