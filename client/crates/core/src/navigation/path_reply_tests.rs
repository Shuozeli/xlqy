use super::{plan_path_reply, PathReplyContext, PathReplyPlan};
use crate::{MapCoord, PathResponse};

fn reply(end: (i32, i32), waypoints: &[(i32, i32)]) -> PathResponse {
    PathResponse {
        request_end: MapCoord { x: end.0, y: end.1 },
        effective_end: MapCoord { x: end.0, y: end.1 },
        target_was_blocked: false,
        waypoints: waypoints.iter().map(|&(x, y)| MapCoord { x, y }).collect(),
    }
}

fn context(destination: (f32, f32)) -> PathReplyContext<'static> {
    PathReplyContext {
        position: (1_000.0, 1_000.0),
        route_destination: Some(destination),
        pending: None,
        cell_size: (64.0, 32.0),
    }
}

#[test]
fn a_reply_for_another_destination_is_stale() {
    // Arrange
    let path = reply((3_000, 3_000), &[(1_064, 1_032)]);

    // Act
    let plan = plan_path_reply(&path, &context((2_000.0, 2_000.0)), |_| false);

    // Assert
    assert_eq!(plan, PathReplyPlan::Stale);
}

#[test]
fn waypoints_on_the_current_position_are_skipped() {
    // Arrange
    let path = reply(
        (2_000, 2_000),
        &[(1_000, 1_000), (1_064, 1_032), (2_000, 2_000)],
    );

    // Act
    let plan = plan_path_reply(&path, &context((2_000.0, 2_000.0)), |_| false);

    // Assert
    assert_eq!(
        plan,
        PathReplyPlan::Follow {
            target: (1_064.0, 1_032.0),
            waypoints: vec![(2_000.0, 2_000.0)],
        }
    );
}

#[test]
fn an_empty_route_without_an_action_gives_up() {
    // Arrange
    let path = reply((2_000, 2_000), &[]);

    // Act
    let plan = plan_path_reply(&path, &context((2_000.0, 2_000.0)), |_| false);

    // Assert
    assert_eq!(plan, PathReplyPlan::GiveUp);
}

#[test]
fn a_route_ending_on_the_talk_boundary_steps_one_unit_inside() {
    // Arrange
    let mut ctx = context((1_400.0, 1_100.0));
    ctx.pending = Some(("talk", (1_400.0, 1_100.0)));
    let path = reply((1_400, 1_100), &[(1_200, 1_000)]);

    // Act
    let plan = plan_path_reply(&path, &ctx, |_| false);

    // Assert
    assert_eq!(
        plan,
        PathReplyPlan::Follow {
            target: (1_200.0, 1_000.0),
            waypoints: vec![(1_201.0, 1_001.0)],
        }
    );
}

#[test]
fn an_unreachable_npc_cell_retries_the_closest_free_talk_cell() {
    // Arrange
    let mut ctx = context((1_400.0, 1_000.0));
    ctx.pending = Some(("talk", (1_400.0, 1_000.0)));
    let path = reply((1_400, 1_000), &[]);

    // Act
    let plan = plan_path_reply(&path, &ctx, |_| false);

    // Assert
    assert_eq!(plan, PathReplyPlan::Retry((1_208.0, 1_000.0)));
}

#[test]
fn an_action_already_in_range_is_applied_here() {
    // Arrange
    let mut ctx = context((1_100.0, 1_000.0));
    ctx.pending = Some(("talk", (1_100.0, 1_000.0)));
    let path = reply((1_100, 1_000), &[]);

    // Act
    let plan = plan_path_reply(&path, &ctx, |_| false);

    // Assert
    assert_eq!(plan, PathReplyPlan::ApplyPendingHere);
}

#[test]
fn an_attack_rejected_as_a_one_step_occupied_route_approaches_from_its_own_cell() {
    // Arrange: the complete Baxian run stopped an interrupted Run on the 太湖
    // cell edge (11616, 6592), one cell above 猪精 at (11586, 6640). The
    // server rejects that occupied one-step route, so the reply is empty.
    let target = (11_586.0, 6_640.0);
    let ctx = PathReplyContext {
        position: (11_616.0, 6_592.0),
        route_destination: Some(target),
        pending: Some(("attack", target)),
        cell_size: (64.0, 32.0),
    };
    let path = reply((11_586, 6_640), &[]);

    // Act
    let plan = plan_path_reply(&path, &ctx, |_| false);

    // Assert: the own cell centre (11616, 6608) is on the 32-unit boundary;
    // one unit further inside is in the strict basic-attack rectangle.
    assert_eq!(
        plan,
        PathReplyPlan::Follow {
            target: (11_616.0, 6_609.0),
            waypoints: Vec::new(),
        }
    );
}

#[test]
fn an_attack_with_no_route_outside_the_strict_box_attacks_from_here() {
    // Arrange: the ant daily loop clicked a live 黑蚂蚁 at dx 63, dy 40. The
    // diagonal neighbour cell is occupied, so FindPath refuses the one-step
    // route and the own cell centre is still outside the 64x32 box. Source
    // KmNpc::DoRun then calls DoWithObject -> AttackObject where it stands.
    let target = (1_063.0, 1_040.0);
    let ctx = PathReplyContext {
        position: (1_000.0, 1_000.0),
        route_destination: Some(target),
        pending: Some(("attack", target)),
        cell_size: (64.0, 32.0),
    };
    let path = reply((1_063, 1_040), &[]);

    // Act
    let plan = plan_path_reply(&path, &ctx, |_| false);

    // Assert
    assert_eq!(plan, PathReplyPlan::InteractHere);
}

#[test]
fn an_attack_with_no_route_beyond_the_server_hit_box_gives_up() {
    // Arrange: outside the server's 128x64 physical hit rectangle the swing
    // would only be refused, so the unrouted fallback does not send it.
    let target = (1_129.0, 1_000.0);
    let ctx = PathReplyContext {
        position: (1_000.0, 1_000.0),
        route_destination: Some(target),
        pending: Some(("attack", target)),
        cell_size: (64.0, 32.0),
    };
    let path = reply((1_129, 1_000), &[]);

    // Act
    let plan = plan_path_reply(&path, &ctx, |_| false);

    // Assert
    assert_eq!(plan, PathReplyPlan::GiveUp);
}
