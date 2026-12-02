//! Source SEND/MOVE/BLOW placement of one released magic object.

use super::geometry::{
    source_fall_blow_height, source_fall_steps, source_flight_ray, source_flight_steps,
    source_move_cosines, source_move_kind, source_parallel_origin, SourceMoveKind, SOURCE_COS,
    SOURCE_FLY_DIR, SOURCE_SIN,
};
use super::{SkillPresentation, SkillVisualDeclaration, SkillVisualMotion, SkillVisualPoint};

fn actor_point(event: &SkillPresentation) -> SkillVisualPoint {
    SkillVisualPoint {
        x: event.actor_x,
        y: event.actor_y,
    }
}

fn target_point(event: &SkillPresentation) -> SkillVisualPoint {
    SkillVisualPoint {
        x: event.target_x,
        y: event.target_y,
    }
}

pub(super) fn offset_point(point: SkillVisualPoint, dx: i32, dy: i32) -> SkillVisualPoint {
    let clamp = |value: i32| value.clamp(0, i32::from(u16::MAX)) as u16;
    SkillVisualPoint {
        x: clamp(i32::from(point.x) + dx),
        y: clamp(i32::from(point.y) + dy),
    }
}

fn fixed(point: SkillVisualPoint) -> (SkillVisualPoint, SkillVisualMotion) {
    (point, SkillVisualMotion::Fixed { lift: 0 })
}

/// `m_Victim` follow anchor plus `m_Pos`, falling back to `fallback`.
fn follow(
    actor_id: &str,
    fallback: SkillVisualPoint,
    offset_y: i32,
) -> (SkillVisualPoint, SkillVisualMotion) {
    (
        offset_point(fallback, 0, offset_y),
        SkillVisualMotion::Actor {
            actor_id: actor_id.to_owned(),
            offset_y,
        },
    )
}

/// Owner/victim anchor of OWNER, SECTOR and LOCK objects; `None` when a
/// LOCK object has no victim and stays on its destination.
fn anchored(
    kind: SourceMoveKind,
    declaration: &SkillVisualDeclaration,
    event: &SkillPresentation,
) -> Option<(SkillVisualPoint, SkillVisualMotion)> {
    let offset = declaration.ground_offset;
    let victim = (!event.target_id.is_empty()).then_some(event.target_id.as_str());
    match kind {
        // MOVE_REGION_OWNER passes no victim (KmMagicList.cpp:106).
        SourceMoveKind::Owner => Some(match victim.filter(|_| declaration.move_code == 0) {
            Some(victim) if victim != event.actor_id => follow(victim, target_point(event), offset),
            _ => follow(&event.actor_id, actor_point(event), offset),
        }),
        SourceMoveKind::Sector => Some(follow(&event.actor_id, actor_point(event), offset)),
        SourceMoveKind::Lock => victim.map(|victim| follow(victim, target_point(event), offset)),
        _ => None,
    }
}

/// SEND (`发出`) placement (KmMagic.cpp:164-175, 251-252, 301-302, 334,
/// 382-384, 404-406, 437-445, 478-479).
pub fn source_send_motion(
    declaration: &SkillVisualDeclaration,
    event: &SkillPresentation,
) -> (SkillVisualPoint, SkillVisualMotion) {
    let kind = source_move_kind(declaration.move_code);
    let speed = declaration.projectile_speed;
    match kind {
        SourceMoveKind::Owner | SourceMoveKind::Sector | SourceMoveKind::Lock => {
            anchored(kind, declaration, event).unwrap_or_else(|| fixed(target_point(event)))
        }
        SourceMoveKind::Fixed => fixed(target_point(event)),
        SourceMoveKind::Wall => fixed(offset_point(
            target_point(event),
            0,
            declaration.ground_offset,
        )),
        SourceMoveKind::Flight => {
            let (ray_x, ray_y, half_y) = source_flight_ray(declaration, event);
            let origin = if declaration.move_code == 2 {
                source_parallel_origin(actor_point(event), ray_x, ray_y, event.geometry_phase)
            } else {
                actor_point(event)
            };
            if matches!(declaration.move_code, 10 | 11) && !event.target_id.is_empty() {
                (
                    origin,
                    SkillVisualMotion::TraceFlight {
                        target_id: event.target_id.clone(),
                        fallback_ray_x: ray_x,
                        fallback_ray_y: ray_y,
                        speed,
                        start: 4,
                        steps: 0,
                    },
                )
            } else {
                (
                    origin,
                    SkillVisualMotion::Flight {
                        ray_x,
                        ray_y,
                        half_y,
                        speed,
                        start: 4,
                        steps: 0,
                    },
                )
            }
        }
        SourceMoveKind::VerticalFall | SourceMoveKind::SlopeFall => (
            offset_point(target_point(event), 0, declaration.ground_offset),
            SkillVisualMotion::Fall {
                slope: kind == SourceMoveKind::SlopeFall,
                speed,
                start: 0,
                steps: 0,
            },
        ),
        SourceMoveKind::Unknown => fixed(actor_point(event)),
    }
}

/// MOVE (`飞行`) placement, or `None` when the source object never enters
/// MAGIC_MOVE (KmMagic.cpp:190-200, 336-357, 389-393, 412-417).
pub fn source_move_motion(
    declaration: &SkillVisualDeclaration,
    event: &SkillPresentation,
) -> Option<(SkillVisualPoint, SkillVisualMotion)> {
    let kind = source_move_kind(declaration.move_code);
    let speed = declaration.projectile_speed;
    Some(match kind {
        _ if !kind.has_move_stage() => return None,
        SourceMoveKind::Flight => {
            let (ray_x, ray_y, half_y) = source_flight_ray(declaration, event);
            let origin = if declaration.move_code == 2 {
                source_parallel_origin(actor_point(event), ray_x, ray_y, event.geometry_phase)
            } else {
                actor_point(event)
            };
            let steps = source_flight_steps(declaration);
            if matches!(declaration.move_code, 10 | 11) && !event.target_id.is_empty() {
                (
                    origin,
                    SkillVisualMotion::TraceFlight {
                        target_id: event.target_id.clone(),
                        fallback_ray_x: ray_x,
                        fallback_ray_y: ray_y,
                        speed,
                        start: 4,
                        steps,
                    },
                )
            } else {
                (
                    origin,
                    SkillVisualMotion::Flight {
                        ray_x,
                        ray_y,
                        half_y,
                        speed,
                        // ChangeState(MAGIC_MOVE) is drawn at the SEND activation's
                        // last CheckObst(2, 4) sample, `4 * 速度 - 1`; each later
                        // activation checks `[m_Action, m_Action + 1) * 速度`
                        // exactly as the server's per-ray impact schedule does.
                        start: 4,
                        steps,
                    },
                )
            }
        }
        SourceMoveKind::VerticalFall | SourceMoveKind::SlopeFall => (
            offset_point(target_point(event), 0, declaration.ground_offset),
            SkillVisualMotion::Fall {
                slope: kind == SourceMoveKind::SlopeFall,
                speed,
                // `KmMagic::OnVerticalFall`/`OnSlopFall` set `m_Z = 350` and
                // `ChangeState(MAGIC_MOVE)` then `break;` — `FallDown()` first
                // decrements `m_Z` on the next activation (`ticks = 1`).
                start: 0,
                steps: source_fall_steps(speed),
            },
        ),
        SourceMoveKind::Owner => anchored(kind, declaration, event)?,
        _ => fixed(actor_point(event)),
    })
}

/// BLOW (`爆炸`) placement of a locally sequenced (non-offensive) release:
/// the object's last SEND/MOVE point, or the eight-direction OWNER/SECTOR
/// offsets (KmMagic.cpp:231-232, 274-275).
pub fn source_release_blow_motion(
    declaration: &SkillVisualDeclaration,
    event: &SkillPresentation,
) -> (SkillVisualPoint, SkillVisualMotion) {
    let kind = source_move_kind(declaration.move_code);
    let actor = actor_point(event);
    match kind {
        SourceMoveKind::Owner if declaration.source_directions == 8 => {
            let ray = SOURCE_FLY_DIR[usize::from(event.direction.min(7))];
            fixed(offset_point(
                actor,
                10 * SOURCE_COS[ray] / 1024,
                16 * SOURCE_SIN[ray] / 1024,
            ))
        }
        SourceMoveKind::Sector if declaration.source_directions == 8 => {
            let (cos_x, cos_y) = source_move_cosines(actor, target_point(event));
            fixed(offset_point(actor, 32 * cos_x / 1024, 16 * cos_y / 1024))
        }
        SourceMoveKind::VerticalFall | SourceMoveKind::SlopeFall => {
            let lift = source_fall_blow_height(declaration.projectile_speed);
            let shift = if kind == SourceMoveKind::SlopeFall {
                lift
            } else {
                0
            };
            (
                offset_point(target_point(event), shift, declaration.ground_offset),
                SkillVisualMotion::Fixed { lift },
            )
        }
        SourceMoveKind::Flight | SourceMoveKind::Unknown => fixed(target_point(event)),
        _ => source_send_motion(declaration, event),
    }
}

/// BLOW placement at the server's authoritative retirement point. Falls
/// keep the negative `m_Z` left by the final `m_Z -= m_Speed`.
pub fn source_retire_blow_motion(
    declaration: &SkillVisualDeclaration,
    event: &SkillPresentation,
) -> (SkillVisualPoint, SkillVisualMotion) {
    let point = SkillVisualPoint {
        x: event.retire_x,
        y: event.retire_y,
    };
    let lift = if source_move_kind(declaration.move_code).is_fall() {
        source_fall_blow_height(declaration.projectile_speed)
    } else {
        0
    };
    (point, SkillVisualMotion::Fixed { lift })
}
