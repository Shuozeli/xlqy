//! Pure ports of where `KmMagic` paints each source state.
//!
//! Move codes are `KmMagicList.h` MOVE_* values; the source `KmMagic` move
//! types they construct decide which states exist and where each is drawn.

use super::{SkillPresentation, SkillVisualDeclaration, SkillVisualPoint};

/// `KmMagic::OnVerticalFall`/`OnSlopFall` start every fall at `m_Z = 350`.
pub const SOURCE_FALL_HEIGHT: i32 = 350;

/// KmMagic.cpp `iSin`/`iCos` (value * 1024).
pub(super) const SOURCE_SIN: [i32; 32] = [
    -1024, -1004, -946, -851, -724, -569, -392, -200, 0, 200, 392, 569, 724, 851, 946, 1004, 1024,
    1004, 946, 851, 724, 569, 392, 200, 0, -200, -392, -569, -724, -851, -946, -1004,
];
pub(super) const SOURCE_COS: [i32; 32] = [
    0, -200, -392, -569, -724, -851, -946, -1004, -1024, -1004, -946, -851, -724, -569, -392, -200,
    0, 200, 392, 569, 724, 851, 946, 1004, 1024, 1004, 946, 851, 724, 569, 392, 200,
];
/// `KmMagicList::OnOwner`/`OnFlySingleLine` eight-direction table.
pub(super) const SOURCE_FLY_DIR: [usize; 8] = [16, 12, 8, 4, 0, 28, 24, 20];
/// `KmMagic::OnMove` without `距离` deletes after 75 activations.
const SOURCE_DEFAULT_FLIGHT_ACTIONS: u32 = 75;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SourceMoveKind {
    /// MAGIC_OWNER (`OnFixedAttack`): MOVE_FIX_OWNER 0, MOVE_REGION_OWNER 17.
    Owner,
    /// MAGIC_REGION_SECTOR (`OnSectorAttack`): 29.
    Sector,
    /// MAGIC_FIXED (`OnFixed`): 16, 18, 19, 22-25.
    Fixed,
    /// MAGIC_FLY/TRACE/FLY_PLUS_CIRCLE (`OnMove`): 1-5, 8, 10, 11.
    Flight,
    /// MAGIC_LOCK/LOCK_REGION (`OnLock`): 12, 13, 30.
    Lock,
    /// MAGIC_FIREWALL/FIX_PLUS_CIRCLE (`OnLineWall`): 26-28.
    Wall,
    /// MAGIC_*_VERT_FALL: 14, 20.
    VerticalFall,
    /// MAGIC_*_SLOP_FALL: 15, 21.
    SlopeFall,
    Unknown,
}

pub fn source_move_kind(move_code: i32) -> SourceMoveKind {
    match move_code {
        0 | 17 => SourceMoveKind::Owner,
        29 => SourceMoveKind::Sector,
        16 | 18 | 19 | 22..=25 => SourceMoveKind::Fixed,
        1..=5 | 8 | 10 | 11 => SourceMoveKind::Flight,
        12 | 13 | 30 => SourceMoveKind::Lock,
        26..=28 => SourceMoveKind::Wall,
        14 | 20 => SourceMoveKind::VerticalFall,
        15 | 21 => SourceMoveKind::SlopeFall,
        _ => SourceMoveKind::Unknown,
    }
}

impl SourceMoveKind {
    /// Only these source states ever `ChangeState(MAGIC_MOVE)`; FIXED, LOCK,
    /// SECTOR and wall objects go straight from SEND to BLOW.
    pub fn has_move_stage(self) -> bool {
        !matches!(self, Self::Fixed | Self::Lock | Self::Sector | Self::Wall)
    }

    /// Flights and falls explode through `MagicBlow`, which resets the
    /// explode image to one direction (KmMagic.cpp:873-878).
    pub fn blows_single_direction(self) -> bool {
        matches!(self, Self::Flight | Self::VerticalFall | Self::SlopeFall)
    }

    pub(super) fn is_fall(self) -> bool {
        matches!(self, Self::VerticalFall | Self::SlopeFall)
    }
}

/// `KmMagic::InitMoveKind` direction cosines (value * 1024).
pub fn source_move_cosines(from: SkillVisualPoint, to: SkillVisualPoint) -> (i32, i32) {
    let dx = i32::from(to.x) - i32::from(from.x);
    let dy = i32::from(to.y) - i32::from(from.y);
    let squared = i64::from(dx) * i64::from(dx) + i64::from(dy) * i64::from(dy);
    if squared <= 0 {
        return (0, 1024);
    }
    let distance = (squared as f64).sqrt() as i32;
    (dx * 1024 / distance, dy * 1024 / distance)
}

/// Flight ray `(cos_x, cos_y, m_Circle)` for one released object.
pub fn source_flight_ray(
    declaration: &SkillVisualDeclaration,
    event: &SkillPresentation,
) -> (i32, i32, bool) {
    let direction = usize::from(event.direction.min(7));
    let phase = usize::from(event.geometry_phase);
    match declaration.move_code {
        // OnFlySingleLine: eight-direction images fly along the owner facing.
        1 if declaration.source_directions == 8 => {
            let ray = SOURCE_FLY_DIR[direction];
            (SOURCE_COS[ray], SOURCE_SIN[ray], true)
        }
        // OnFlySector: eight rays starting four steps before `m_Dir * 4 - 8`.
        3 => {
            let ray = ((direction as i32 * 4 - 12).rem_euclid(32) as usize + phase.min(7)) % 32;
            (SOURCE_SIN[ray], SOURCE_COS[ray], true)
        }
        // OnFlyCircle: 32 radial rays in construction order.
        4 => (SOURCE_COS[phase.min(31)], SOURCE_SIN[phase.min(31)], true),
        _ => {
            let (x, y) = source_move_cosines(
                SkillVisualPoint {
                    x: event.actor_x,
                    y: event.actor_y,
                },
                SkillVisualPoint {
                    x: event.target_x,
                    y: event.target_y,
                },
            );
            (x, y, false)
        }
    }
}

/// Lateral origin offset for `KmMagicList::OnFlyParallelLine` (`move_code = 2`,
/// `KmMagicList.cpp:246-247`): `OrgX = X + i*32*CosY/1024`, `OrgY = Y - i*16*CosX/1024`.
pub(super) fn source_parallel_origin(
    actor: SkillVisualPoint,
    cos_x: i32,
    cos_y: i32,
    phase: u16,
) -> SkillVisualPoint {
    let i = i32::from(phase.min(6)) - 3;
    let dx = i * 32 * cos_y / 1024;
    let dy = -(i * 16 * cos_x / 1024);
    let clamp = |v: i32| v.clamp(0, i32::from(u16::MAX)) as u16;
    SkillVisualPoint {
        x: clamp(i32::from(actor.x) + dx),
        y: clamp(i32::from(actor.y) + dy),
    }
}

/// Activations a MOVE image is drawn after entering MAGIC_MOVE at action 4:
/// `OnMove` deletes in the activation whose `m_Action` passes the limit, so
/// the last drawn sample is `limit * 速度 - 1`.
pub(super) fn source_flight_steps(declaration: &SkillVisualDeclaration) -> u16 {
    let speed = u32::from(declaration.projectile_speed.max(1));
    let mut limit = if declaration.max_distance > 0 {
        declaration.max_distance / speed
    } else {
        SOURCE_DEFAULT_FLIGHT_ACTIONS
    };
    if declaration.move_code == 1 && declaration.source_directions == 8 {
        limit = limit.min(15);
        // `KmMagic.cpp:344-353`: 8-dir flights also delete on the first
        // animation frame wrap (`NextFrame() && m_Frame == 0`).
        if let Some(fly) = declaration.fly {
            let loop_ticks = u32::try_from(fly.duration_ms() / 40).unwrap_or(u32::MAX);
            if loop_ticks > 0 {
                limit = limit.min(4 + loop_ticks.saturating_sub(1));
            }
        }
    }
    u16::try_from(limit.saturating_sub(4)).unwrap_or(u16::MAX)
}

/// Remaining `m_Z` when a fall's `m_Z < 1` triggers `MagicBlow` (<= 0).
pub fn source_fall_blow_height(speed: u16) -> i32 {
    let speed = i32::from(speed.max(1));
    SOURCE_FALL_HEIGHT - ((SOURCE_FALL_HEIGHT - 1) / speed + 1) * speed
}

pub(super) fn source_fall_steps(speed: u16) -> u16 {
    let speed = i32::from(speed.max(1));
    u16::try_from(((SOURCE_FALL_HEIGHT - 1) / speed).max(0)).unwrap_or(0)
}
