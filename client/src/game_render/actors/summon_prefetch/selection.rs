use xlqy_core::{entity_visual_key, SkillActivation, SkillFunction, Sprite, WorldSnapshot};

/// Warm only learned, quick-bound summon levels through the authoritative CHR
/// registry. This projects resources, never creates or resurrects a world actor.
pub(crate) fn bound_visuals(world: &WorldSnapshot) -> Vec<&Sprite> {
    let mut keys = Vec::new();
    let mut visuals = Vec::new();
    for id in &world.quick_skill_ids {
        let Some(learned) = world
            .skills
            .iter()
            .find(|entry| &entry.skill_id == id && entry.level > 0)
        else {
            continue;
        };
        let Some(definition) = world.skill_defs.iter().find(|entry| &entry.skill_id == id) else {
            continue;
        };
        if definition.automation.activation != SkillActivation::Active
            || definition.automation.function != SkillFunction::Summon
        {
            continue;
        }
        let Some(level) = usize::try_from(learned.level - 1)
            .ok()
            .and_then(|index| definition.levels.get(index))
        else {
            continue;
        };
        if level.summon_chr.is_empty() {
            continue;
        }
        let key = entity_visual_key("summon", &level.summon_chr);
        if keys.contains(&key) {
            continue;
        }
        if let Some(sprite) = world.entity_visuals.get(&key) {
            keys.push(key);
            visuals.push(sprite);
        }
    }
    visuals
}
