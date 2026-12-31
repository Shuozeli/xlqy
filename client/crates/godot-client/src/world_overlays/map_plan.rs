//! When the new map may be shown.

use xlqy_core::{
    MapPresentationEvent, MapPresentationKind, SkillPresentation, SkillPresentationKind,
};

pub enum MapPresentationPlan {
    AttachedEffect(SkillPresentation),
    LevelUpTip(u8),
}

pub fn plan_map_presentation(
    event: MapPresentationEvent,
    local_actor_id: &str,
    local_map: &str,
    local_x: u16,
    local_y: u16,
    local_dir: u8,
) -> Option<MapPresentationPlan> {
    let presentation = match event {
        MapPresentationEvent::LevelUp { level, .. } => {
            return Some(MapPresentationPlan::LevelUpTip(level));
        }
        MapPresentationEvent::Presentation(p) => p,
    };
    if presentation.map_id != local_map {
        return None;
    }
    match presentation.kind {
        MapPresentationKind::SelfAttachedEffect => {
            Some(MapPresentationPlan::AttachedEffect(SkillPresentation {
                kind: SkillPresentationKind::ActorEffect,
                cast_id: presentation.event_id.clone(),
                geometry_seed: presentation.event_id,
                actor_id: local_actor_id.to_owned(),
                target_id: String::new(),
                skill_id: presentation.definition_id,
                level: 1,
                actor_x: local_x,
                actor_y: local_y,
                target_x: local_x,
                target_y: local_y,
                direction: local_dir,
                geometry_phase: 0,
                retire_x: 0,
                retire_y: 0,
                explode: false,
                map_id: presentation.map_id,
                timer_carry: 0,
                duration_ms: 0,
            }))
        }
        MapPresentationKind::WeatherLayer => None,
    }
}
