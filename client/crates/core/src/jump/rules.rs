//! `KmNpc::DoJump` (blade2 KmNpc.cpp:416-475) acceptance, in source order.

use super::flight::JumpFlight;
use super::model::{source_distance, JumpPose, JumpRefusal, JumpRequest, JUMP_MAX_DISTANCE};
use crate::navigation::source_path::{ObstacleClass, CELL_HEIGHT, CELL_WIDTH};

/// `CheckObst` samples the straight path every 8 source units.
const PATH_STEP: usize = 8;

/// Accept or refuse a jump. `obstacle(x, y)` is the owner's obstacle map
/// (`GetObst` for the landing point, `CheckObst` along the path).
pub fn check_jump(
    request: &JumpRequest,
    obstacle: impl Fn(i32, i32) -> ObstacleClass,
) -> Result<JumpFlight, JumpRefusal> {
    if request.cooling_down {
        return Err(JumpRefusal::Cooldown);
    }
    if request.mounted {
        return Err(JumpRefusal::Mounted);
    }
    if request.rooted {
        return Err(JumpRefusal::Rooted);
    }
    if request.stunned {
        return Err(JumpRefusal::Stunned);
    }
    if request.pose != JumpPose::StandOrRun {
        return Err(JumpRefusal::Busy);
    }
    let (x, y) = request.dest;
    if obstacle(x, y) != ObstacleClass::Passable {
        return Err(JumpRefusal::Blocked);
    }
    let (dx, dy) = (x - request.from.0, y - request.from.1);
    let distance = source_distance(dx, dy);
    if distance <= 0 {
        return Err(JumpRefusal::NoDistance);
    }
    if distance > JUMP_MAX_DISTANCE {
        return Err(JumpRefusal::TooFar);
    }
    let (cos_x, cos_y) = (dx * 1000 / distance, dy * 1000 / distance);
    let path_blocked = (0..distance).step_by(PATH_STEP).any(|along| {
        // A jump passes over a low obstacle but may not land on one.
        obstacle(
            request.from.0 + along * cos_x / 1000,
            request.from.1 + along * cos_y / 1000,
        ) == ObstacleClass::MapObstacle
    });
    // Frame eight keeps the frame-seven offset. The clicked cell can be
    // dry even when the actual landing cell is water or a single-cell island.
    let flight = JumpFlight::new(request.from, request.dest).ok_or(JumpRefusal::NoDistance)?;
    if path_blocked || !can_land(flight.landing(), |x, y| obstacle(x, y) == ObstacleClass::Passable) {
        return Err(JumpRefusal::Blocked);
    }
    if request.thew < i64::from(distance / 10) {
        return Err(JumpRefusal::Stamina);
    }
    Ok(flight)
}

/// Both manual jumps and automatic routes need an on-foot exit.
pub(crate) fn can_land((x, y): (i32, i32), open: impl Fn(i32, i32) -> bool) -> bool {
    let (w, h) = (i32::from(CELL_WIDTH), i32::from(CELL_HEIGHT));
    open(x, y) && [-w, 0, w].into_iter().any(|dx| {
        [-h, 0, h].into_iter().any(|dy| {
            (dx != 0 || dy != 0) && x + dx >= 0 && y + dy >= 0 && open(x + dx, y + dy)
        })
    })
}
