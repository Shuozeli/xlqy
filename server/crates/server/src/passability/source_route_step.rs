//! `KmNpc::OnRun` follows a source cell-centre waypoint with independent
//! speed*2 / speed increments, even when a retreat stopped off-centre.
//! Only used for server-authored routes; raw player checkpoints stay strict.
use super::{CELL_HEIGHT, CELL_WIDTH};

pub(super) fn is_source_diagonal_step(
    start: (u16, u16),
    next: (u16, u16),
    waypoint: (u16, u16),
) -> bool {
    if waypoint.0 % CELL_WIDTH != CELL_WIDTH / 2
        || waypoint.1 % CELL_HEIGHT != CELL_HEIGHT / 2
        || (start.0 / CELL_WIDTH).abs_diff(waypoint.0 / CELL_WIDTH) != 1
        || (start.1 / CELL_HEIGHT).abs_diff(waypoint.1 / CELL_HEIGHT) != 1
    {
        return false;
    }
    // Infer the smallest source speed consistent with this step, then require
    // both independently clamped axes to match. A skewed/overshooting point is
    // not an OnRun activation. Callers already own and bound the actual speed.
    let speed = start
        .1
        .abs_diff(next.1)
        .max(start.0.abs_diff(next.0).div_ceil(2));
    if speed == 0 || speed > u16::from(u8::MAX) {
        return false;
    }
    let approach = |from: u16, to: u16, amount: u16| {
        if from < to {
            from.saturating_add(amount).min(to)
        } else {
            from.saturating_sub(amount).max(to)
        }
    };
    next == (
        approach(start.0, waypoint.0, speed * 2),
        approach(start.1, waypoint.1, speed),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_vertex_and_off_center_source_steps_are_recognized() {
        for (start, next, waypoint) in [
            ((188, 66), (192, 64), (224, 48)),
            ((5480, 7100), (5488, 7104), (5536, 7120)),
            ((5480, 7100), (5500, 7110), (5536, 7120)),
            ((5480, 7100), (5536, 7120), (5536, 7120)),
        ] {
            // Arrange / Act
            let recognized = is_source_diagonal_step(start, next, waypoint);
            // Assert
            assert!(recognized, "{start:?} -> {next:?} -> {waypoint:?}");
        }
    }

    #[test]
    fn invalid_nodes_skewed_steps_and_nonadjacent_jumps_are_rejected() {
        for (next, waypoint) in [
            ((192, 64), (224, 40)), // Not a source cell centre.
            ((192, 64), (288, 16)), // Nonadjacent.
            ((196, 64), (224, 48)), // X and Y do not share a source speed.
            ((228, 46), (224, 48)), // Overshoot.
            ((184, 68), (224, 48)), // Moving away.
            ((188, 66), (224, 48)), // No movement.
        ] {
            // Arrange / Act
            let recognized = is_source_diagonal_step((188, 66), next, waypoint);
            // Assert
            assert!(!recognized, "{next:?} -> {waypoint:?}");
        }
    }
}
