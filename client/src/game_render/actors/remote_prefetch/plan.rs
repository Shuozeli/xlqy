use super::ClipBudget;
use crate::game_render::actors::remote_entity_action;
use crate::game_render::sprite::sheet_frame_with_override;
use crate::ui::Entity;
use bevy::platform::collections::HashSet;

/// The prefetch centre and the half extents of the (画面缩放) view around it.
/// The centre is the camera, not the hero: at a map edge the clamped view
/// reaches up to two half extents past the hero on one side (1600 px at 50%).
#[derive(Clone, Copy, Debug)]
pub(crate) struct ViewOrigin {
    x: f64,
    y: f64,
    half: (f64, f64),
}

impl ViewOrigin {
    pub(crate) fn around(pos: bevy::prelude::Vec2, view: crate::movement_sync::WorldView) -> Self {
        let half = view.half_extents();
        Self {
            x: f64::from(pos.x),
            y: f64::from(pos.y),
            half: (f64::from(half.x), f64::from(half.y)),
        }
    }

    pub(super) fn sees(&self, entity: &Entity) -> bool {
        (entity.x as f64 - self.x).abs() <= self.half.0
            && (entity.y as f64 - self.y).abs() <= self.half.1
    }

    fn distance(&self, entity: &Entity) -> f64 {
        (entity.x as f64 - self.x).hypot(entity.y as f64 - self.y)
    }
}

/// The source 800x600 view around a point.
impl From<(f32, f32)> for ViewOrigin {
    fn from((x, y): (f32, f32)) -> Self {
        Self {
            x: f64::from(x),
            y: f64::from(y),
            half: (400.0, 300.0),
        }
    }
}

/// The actors `frame_urls` plans for, nearest first (`plan_key` hashes the
/// same selection).
pub(super) fn frame_plan_actors(entities: &[Entity], origin: ViewOrigin) -> Vec<&Entity> {
    let mut actors: Vec<_> = entities
        .iter()
        .filter(|entity| {
            matches!(entity.kind.as_str(), "enemy" | "pet" | "summon" | "corpse")
                && (entity.hp > 0 || entity.state == 8 || entity.kind == "corpse")
        })
        .collect();
    actors.sort_by(|a, b| {
        origin
            .distance(a)
            .total_cmp(&origin.distance(b))
            .then_with(|| a.id.cmp(&b.id))
    });
    actors
}

const LIVING: &[Option<&str>] = &[None, Some("跑步"), Some("攻击"), Some("死亡")];
const DEAD: &[Option<&str>] = &[Some("死亡")];

pub(super) fn actions(entity: &Entity) -> &'static [Option<&'static str>] {
    if entity.state == 8 || entity.kind == "corpse" {
        DEAD
    } else {
        LIVING
    }
}

fn should_prewarm_death(entity: &Entity) -> bool {
    entity.kind == "enemy"
        && entity.hp > 0
        && entity.hp_max > 0
        && entity.hp.saturating_mul(4) <= entity.hp_max
}

/// Start immutable atlas transfers before the compatibility frame-crop pool
/// occupies the browser connection queue. Retain the current atlas plus the
/// cheap living transitions (run and idle), and selectively retain death for
/// visible enemies at or below 25% life. Their next authoritative hit can
/// transition directly to an 80 ms death clip before frame crops finish
/// decoding. Healthy actors and companions still rely on the bounded crop
/// fallback so inactive full atlases do not duplicate hundreds of MiB.
pub(crate) fn sheet_urls(entities: &[Entity], origin: impl Into<ViewOrigin>) -> Vec<String> {
    let origin = origin.into();
    let mut actors: Vec<_> = entities
        .iter()
        .filter(|entity| {
            matches!(entity.kind.as_str(), "enemy" | "pet" | "summon" | "corpse")
                && (entity.hp > 0 || entity.state == 8 || entity.kind == "corpse")
                && origin.sees(entity)
        })
        .collect();
    actors.sort_by(|a, b| {
        should_prewarm_death(b)
            .cmp(&should_prewarm_death(a))
            .then_with(|| {
                remote_entity_action(b)
                    .is_some()
                    .cmp(&remote_entity_action(a).is_some())
            })
            .then_with(|| (b.kind == "enemy").cmp(&(a.kind == "enemy")))
            .then_with(|| origin.distance(a).total_cmp(&origin.distance(b)))
            .then_with(|| a.id.cmp(&b.id))
    });
    let mut seen = HashSet::new();
    let mut urls = Vec::new();
    for entity in actors {
        let planned = if entity.state == 8 || entity.kind == "corpse" {
            vec![Some("死亡")]
        } else {
            let mut planned = Vec::with_capacity(4);
            if let Some(active) = remote_entity_action(entity) {
                planned.push(Some(active));
            }
            if should_prewarm_death(entity) {
                planned.push(Some("死亡"));
            }
            planned.extend([Some("跑步"), None]);
            planned
        };
        for action in planned {
            if let Some(frame) = entity.sprite.as_ref().and_then(|sprite| {
                sheet_frame_with_override(sprite, entity.direction, action, 0.0, Some(0))
            }) {
                if seen.insert(frame.url.clone()) {
                    urls.push(frame.url);
                }
            }
        }
    }
    urls.truncate(64);
    urls
}

/// Reserve complete facing clips across the viewport before filling other
/// directions. A nearby pet must not consume every lease while its enemy has
/// no prepared frames. Distant actors use only the remaining fixed budget.
pub(crate) fn frame_urls(
    entities: &[Entity],
    origin: impl Into<ViewOrigin>,
    summons: &[&xlqy_core::Sprite],
    seconds: f64,
) -> Vec<String> {
    let origin = origin.into();
    let actors = frame_plan_actors(entities, origin);
    // World-space half extents of the (zoomed) 800x600 viewport, independent
    // of CSS dimensions or black bars.
    let visible = |entity: &&Entity| origin.sees(entity);
    let mut budget = ClipBudget::default();
    let mut current: Vec<_> = actors.iter().copied().filter(visible).collect();
    current.sort_by(|a, b| {
        // Moving/attacking/dead actors need their currently projected clip
        // before an idle companion consumes the browser connection queue.
        remote_entity_action(b)
            .is_some()
            .cmp(&remote_entity_action(a).is_some())
    });
    for entity in current {
        let action = remote_entity_action(entity);
        if actions(entity).contains(&action) {
            let (frames, frame_ms) = entity.sprite.as_ref().map_or((1, 80), |sprite| {
                action
                    .and_then(|name| sprite.actions.iter().find(|clip| clip.name == name))
                    .map_or((sprite.frames.max(1), sprite.frame_ms.max(40)), |clip| {
                        (clip.frames.max(1), clip.frame_ms.max(40))
                    })
            });
            let first_frame = ((seconds.max(0.0) * 1_000.0) as u64 / frame_ms as u64)
                .rem_euclid(frames as u64) as usize;
            budget.append_starting_at(
                entity.sprite.as_ref(),
                action,
                Some(entity.direction),
                first_frame,
            );
        }
    }
    for &action in LIVING {
        for entity in actors.iter().copied().filter(visible) {
            if actions(entity).contains(&action) {
                budget.append(entity.sprite.as_ref(), action, Some(entity.direction));
            }
        }
    }
    // Upgrade whole clips across actors by action, not all four actions of
    // one actor before considering the next actor.
    for &action in LIVING {
        for entity in actors.iter().copied().filter(visible) {
            if actions(entity).contains(&action) {
                budget.append(entity.sprite.as_ref(), action, None);
            }
        }
        // Source-bound quick skills retain these clips before creation and
        // throughout the corpse/cooldown phase. Same URLs share the budget
        // with actual entities; no synthetic world actor or larger pool.
        for sprite in summons {
            budget.append(Some(sprite), action, None);
        }
    }
    for entity in actors.iter().copied().filter(|entity| !visible(entity)) {
        for &action in actions(entity) {
            budget.append(entity.sprite.as_ref(), action, None);
        }
    }
    budget.finish()
}
