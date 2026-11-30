use crate::WorldSnapshot;

use super::{nearest_attack_candidate, AssistantActivity, AssistantModel};

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum AssistantAction {
    None,
    Engage { id: String, x: i64, y: i64 },
}

pub fn assistant_tick(model: &mut AssistantModel, world: &WorldSnapshot) -> AssistantAction {
    model.runtime.ticks = model.runtime.ticks.saturating_add(1);
    if !model.runtime.running || !model.config.auto_attack || world.char.dead {
        model.runtime.activity = if model.runtime.running {
            AssistantActivity::Idle
        } else {
            AssistantActivity::Stopped
        };
        return AssistantAction::None;
    }

    if let Some(target_id) = model.runtime.target_id.clone() {
        match world.entities.iter().find(|entity| entity.id == target_id) {
            Some(target) if target.hp > 0 => {
                model.runtime.activity = AssistantActivity::Fighting;
                return AssistantAction::None;
            }
            Some(_) => {
                model.runtime.kills = model.runtime.kills.saturating_add(1);
                model.runtime.activity = AssistantActivity::RecordedKill;
            }
            None => model.runtime.activity = AssistantActivity::TargetLost,
        }
        model.runtime.target_id = None;
        model.runtime.target_name = None;
        model.runtime.attack_attempts = 0;
        return AssistantAction::None;
    }

    let Some(target) = nearest_attack_candidate(
        world.char.x,
        world.char.y,
        &world.entities,
        &model.config.attack_filter,
    ) else {
        model.runtime.activity = AssistantActivity::Idle;
        return AssistantAction::None;
    };
    model.runtime.target_id = Some(target.id.clone());
    model.runtime.target_name = Some(target.name.clone());
    model.runtime.attack_attempts = 1;
    model.runtime.activity = AssistantActivity::Engaging;
    AssistantAction::Engage {
        id: target.id.clone(),
        x: target.x,
        y: target.y,
    }
}
