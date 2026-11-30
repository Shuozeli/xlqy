//! Source positions of an active stage at a render instant.

use super::geometry::source_move_cosines;
use super::{
    SkillVisualInstance, SkillVisualMotion, SkillVisualPlacement, SkillVisualPoint,
    SOURCE_FALL_HEIGHT,
};

impl SkillVisualInstance {
    /// Live `(dx, dy)` direction vector for 16-direction sprite selection.
    /// Homing `TraceFlight` projectiles re-aim toward their moving victim on
    /// every tick (`KmMagic::CheckVictimDirection`, `KmMagic.cpp:837-860`).
    pub fn direction_vector_at(
        &self,
        actor: impl Fn(&str) -> Option<SkillVisualPoint>,
    ) -> (i32, i32) {
        match &self.motion {
            SkillVisualMotion::TraceFlight {
                target_id,
                fallback_ray_x,
                fallback_ray_y,
                ..
            } => actor(target_id)
                .map(|target| source_move_cosines(self.origin, target))
                .unwrap_or((*fallback_ray_x, *fallback_ray_y)),
            _ => (self.direction_dx, self.direction_dy),
        }
    }
    /// Source objects advance at 25 Hz. The server's Retired event remains
    /// authoritative; this only determines where the client paints a stage
    /// between release and retirement. `actor` resolves live actor points.
    pub fn placement_at(
        &self,
        now_ms: u64,
        actor: impl Fn(&str) -> Option<SkillVisualPoint>,
    ) -> SkillVisualPlacement {
        self.placement_with_lift_at(now_ms, |id| actor(id).map(|point| (point, 0)))
    }

    /// Like [`Self::placement_at`], also propagating the owner/victim `m_Z`
    /// lift for `KmMagic` `MAGIC_OWNER` visuals (`KmMagic.cpp:168, 174, 194,
    /// 200`), while keeping `KmEffect` (`actor_effect_layer.is_some()`) on the
    /// ground (`KmEffect.cpp:52-53`).
    pub fn placement_with_lift_at(
        &self,
        now_ms: u64,
        actor: impl Fn(&str) -> Option<(SkillVisualPoint, i32)>,
    ) -> SkillVisualPlacement {
        let ticks = now_ms.saturating_sub(self.started_at_ms) / 40;
        let advance = |start: u16, steps: u16| {
            i32::from(start) + i32::try_from(ticks.min(u64::from(steps))).unwrap_or(0)
        };
        let origin_x = i32::from(self.origin.x);
        let origin_y = i32::from(self.origin.y);
        match &self.motion {
            SkillVisualMotion::Fixed { lift } => SkillVisualPlacement {
                x: origin_x,
                y: origin_y,
                lift: *lift,
            },
            SkillVisualMotion::Actor { actor_id, offset_y } => match actor(actor_id) {
                Some((point, lift)) => SkillVisualPlacement {
                    x: i32::from(point.x),
                    y: i32::from(point.y) + offset_y,
                    lift: if self.actor_effect_layer.is_some() {
                        0
                    } else {
                        lift
                    },
                },
                None => SkillVisualPlacement {
                    x: origin_x,
                    y: origin_y,
                    lift: 0,
                },
            },
            SkillVisualMotion::Flight {
                ray_x,
                ray_y,
                half_y,
                speed,
                start,
                steps,
            } => {
                let distance = (advance(*start, *steps) * i32::from(*speed) - 1).max(0);
                let y_distance = if *half_y { distance / 2 } else { distance };
                SkillVisualPlacement {
                    x: origin_x + distance * ray_x / 1024,
                    y: origin_y + y_distance * ray_y / 1024,
                    lift: 0,
                }
            }
            SkillVisualMotion::TraceFlight {
                target_id,
                fallback_ray_x,
                fallback_ray_y,
                speed,
                start,
                steps,
            } => {
                let (ray_x, ray_y) = actor(target_id)
                    .map(|(target, _)| source_move_cosines(self.origin, target))
                    .unwrap_or((*fallback_ray_x, *fallback_ray_y));
                let distance = (advance(*start, *steps) * i32::from(*speed) - 1).max(0);
                SkillVisualPlacement {
                    x: origin_x + distance * ray_x / 1024,
                    y: origin_y + distance * ray_y / 1024,
                    lift: 0,
                }
            }
            SkillVisualMotion::Fall {
                slope,
                speed,
                start,
                steps,
            } => {
                let height = SOURCE_FALL_HEIGHT - advance(*start, *steps) * i32::from(*speed);
                SkillVisualPlacement {
                    x: origin_x + if *slope { height } else { 0 },
                    y: origin_y,
                    lift: height,
                }
            }
        }
    }
}
