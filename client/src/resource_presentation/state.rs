use std::sync::{LazyLock, Mutex};

use bevy::prelude::*;

use super::model::{source_actor_action, ResourceFeedback, ResourceFeedbackPhase};

static INBOX: LazyLock<Mutex<Vec<ResourceFeedback>>> = LazyLock::new(|| Mutex::new(Vec::new()));

pub fn enqueue(feedback: ResourceFeedback) {
    INBOX.lock().unwrap().push(feedback);
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct ResourcePreparationProjection {
    cast_id: String,
    skill_id: String,
    skill_name: String,
    actor_action: String,
    duration_ms: u32,
}

fn project_preparation(
    world: &crate::ui::WorldSnapshot,
    feedback: &ResourceFeedback,
) -> Option<ResourcePreparationProjection> {
    if let Some(duration_ms) = feedback.treasure_delay_ms {
        return (duration_ms > 0).then(|| ResourcePreparationProjection {
            cast_id: format!("resource//{}", feedback.target_id),
            skill_id: String::new(),
            skill_name: "打开宝箱".into(),
            actor_action: "采集".into(),
            duration_ms,
        });
    }
    let definition = world
        .skill_defs
        .iter()
        .find(|skill| skill.skill_id == feedback.skill_id)?;
    let learned_level = world
        .skills
        .iter()
        .find(|skill| skill.skill_id == feedback.skill_id)
        .map(|skill| skill.level.max(1) as usize)
        .unwrap_or(1);
    let level = definition
        .levels
        .get(learned_level.saturating_sub(1))
        .or_else(|| definition.levels.first())?;
    let duration_ms = u32::from(level.cast_delay).checked_mul(1_000)?;
    (duration_ms > 0).then(|| ResourcePreparationProjection {
        cast_id: format!("resource/{}/{}", feedback.skill_id, feedback.target_id),
        skill_id: feedback.skill_id.clone(),
        skill_name: definition.name.clone(),
        actor_action: source_actor_action(&feedback.skill_id)
            .expect("validated resource skill")
            .to_owned(),
        duration_ms,
    })
}

pub fn advance_resource_preparation(
    timeline: Res<crate::clock::RenderTimeline>,
    mut preparation: ResMut<crate::preparation_lifecycle::CastPreparation>,
    mut walker: ResMut<crate::Walker>,
) {
    // Most frames carry no feedback: skip the world copy.
    let feedback = std::mem::take(&mut *INBOX.lock().unwrap());
    if feedback.is_empty() {
        return;
    }
    let world = crate::FBS_WORLD.lock().unwrap().clone().unwrap_or_default();
    let local_actor_id = format!("entity/player/{}", world.char.name);
    let now_ms = (timeline.now_seconds() * 1_000.0).round().max(0.0) as u64;
    for feedback in feedback {
        if feedback.actor_id != local_actor_id {
            continue;
        }
        match feedback.phase {
            ResourceFeedbackPhase::Preparing => {
                let Some(projected) = project_preparation(&world, &feedback) else {
                    continue;
                };
                preparation.actor_animation = Default::default();
                walker.facing = crate::source_direction_vector(feedback.direction);
                preparation.active = Some(crate::preparation_lifecycle::ActiveCastPreparation {
                    cast_id: projected.cast_id,
                    skill_id: projected.skill_id,
                    skill_name: projected.skill_name,
                    actor_action: projected.actor_action,
                    started_at_ms: now_ms,
                    duration_ms: projected.duration_ms,
                });
            }
            ResourceFeedbackPhase::Finished => {
                let cast_id = format!("resource/{}/{}", feedback.skill_id, feedback.target_id);
                if preparation
                    .active
                    .as_ref()
                    .is_some_and(|active| active.cast_id == cast_id)
                {
                    preparation.active = None;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn treasure_uses_source_npc_readiness_without_a_fake_learned_skill() {
        // Arrange
        let world = crate::ui::WorldSnapshot::default();
        let feedback = ResourceFeedback {
            phase: ResourceFeedbackPhase::Preparing,
            actor_id: "entity/player/开箱者".into(),
            target_id: "chest/1".into(),
            skill_id: String::new(),
            direction: 2,
            treasure_delay_ms: Some(5_000),
        };
        // Act
        let projected = project_preparation(&world, &feedback).unwrap();
        // Assert
        assert_eq!(
            (
                projected.skill_name.as_str(),
                projected.actor_action.as_str(),
                projected.duration_ms
            ),
            ("打开宝箱", "采集", 5_000)
        );
        assert!(projected.skill_id.is_empty());
    }

    #[test]
    fn missing_source_treasure_duration_does_not_invent_a_timer() {
        // Arrange
        let feedback = ResourceFeedback {
            phase: ResourceFeedbackPhase::Preparing,
            actor_id: "entity/player/开箱者".into(),
            target_id: "chest/1".into(),
            skill_id: String::new(),
            direction: 2,
            treasure_delay_ms: Some(0),
        };
        // Act
        let projected = project_preparation(&crate::ui::WorldSnapshot::default(), &feedback);
        // Assert
        assert!(projected.is_none());
    }

    #[test]
    fn projection_uses_the_learned_source_level_cast_delay() {
        // Arrange
        let mut world = crate::ui::WorldSnapshot::default();
        world.skills.push(crate::ui::SkillEntry {
            skill_id: "生活/挖矿".into(),
            name: "采矿".into(),
            level: 2,
            ..Default::default()
        });
        std::sync::Arc::make_mut(&mut world.skill_defs).push(crate::ui::SkillDef {
            skill_id: "生活/挖矿".into(),
            name: "采矿".into(),
            levels: vec![
                crate::ui::SkillLevel {
                    cast_delay: 4,
                    ..Default::default()
                },
                crate::ui::SkillLevel {
                    cast_delay: 5,
                    ..Default::default()
                },
            ],
            ..Default::default()
        });
        let feedback = ResourceFeedback {
            phase: ResourceFeedbackPhase::Preparing,
            actor_id: "entity/player/矿工".into(),
            target_id: "entity/resource/ore".into(),
            skill_id: "生活/挖矿".into(),
            direction: 5,
            treasure_delay_ms: None,
        };

        // Act
        let projected = project_preparation(&world, &feedback).expect("source preparation");

        // Assert
        assert_eq!(projected.skill_name, "采矿");
        assert_eq!(projected.actor_action, "采矿");
        assert_eq!(projected.duration_ms, 5_000);
    }
}
