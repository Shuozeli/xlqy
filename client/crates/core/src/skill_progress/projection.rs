use crate::SkillDef;

pub fn is_life(definition: &SkillDef) -> bool {
    definition.func.eq_ignore_ascii_case("LIVE") || definition.func.eq_ignore_ascii_case("CATCH")
}

/// Read-only mirror of original AddLivePoint / server source_life_required_exp.
/// The server remains authoritative and owns spending and proficiency reset.
pub fn required_proficiency(definition: &SkillDef, level: i64) -> Option<i64> {
    if !is_life(definition) || level >= definition.max_level {
        return None;
    }
    let level = level.max(0);
    if definition.func.eq_ignore_ascii_case("CATCH") {
        Some(50 * level * level)
    } else {
        let factor = if matches!(definition.name.as_str(), "剥取" | "摘取" | "采矿") {
            100
        } else {
            50
        };
        Some(factor * (level + 1) * (level + 1))
    }
}
