use crate::{Entity, EntityInteraction};

pub const SOURCE_ASSISTANT_ENGAGE_RANGE: i64 = 400;
pub const SOURCE_ASSISTANT_ATTACK_LIMIT: u8 = 50;

pub fn source_distance(player_x: i64, player_y: i64, entity: &Entity) -> i64 {
    let dx = i128::from(player_x) - i128::from(entity.x);
    let dy = i128::from(player_y) - i128::from(entity.y);
    ((dx * dx + 4 * dy * dy) as f64).sqrt() as i64
}

pub fn is_attack_candidate(entity: &Entity, filters: &[String]) -> bool {
    entity.kind == "enemy"
        && entity.hp > 0
        && matches!(
            entity.interaction,
            EntityInteraction::PassiveAttack | EntityInteraction::ActiveAttack
        )
        && (filters.is_empty() || filters.iter().any(|name| entity.name == *name))
}

pub fn nearest_attack_candidate<'a>(
    player_x: i64,
    player_y: i64,
    entities: &'a [Entity],
    filters: &[String],
) -> Option<&'a Entity> {
    entities
        .iter()
        .filter(|entity| is_attack_candidate(entity, filters))
        .min_by_key(|entity| source_distance(player_x, player_y, entity))
}
