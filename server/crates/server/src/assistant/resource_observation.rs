//! IsNpcCanBePeel uses a dead original NPC, its named peel table and learned skill.
use crate::world::World;
use xlqy3_shared::models::{EntityInteraction, EntityKind, EntityState, NpcInstance, PlayerState};

fn learned_at_required_level(
    player: &PlayerState,
    world: &World,
    interaction: EntityInteraction,
    resource_name: &str,
) -> bool {
    let Some(rule) = world.source_gathering.rule(interaction, resource_name) else {
        return false;
    };
    // The authoritative learned list corresponds to skills activated by
    // KmSkill::GetNetMsg. Match stable ID, never a display-name alias.
    player
        .skills
        .iter()
        .any(|skill| skill.skill_id == rule.skill_id && skill.level >= rule.required_level)
}

/// IsNpcCanBeGet/IsNpcCanBeDig filter unlearned and under-level resources
/// before GetNearest* can cache or pursue them.
pub(super) fn can_harvest(
    player: &PlayerState,
    world: &World,
    npc: &NpcInstance,
    interaction: EntityInteraction,
) -> bool {
    matches!(
        interaction,
        EntityInteraction::Gather | EntityInteraction::Dig
    ) && npc.entity_kind == EntityKind::TaskObject
        && npc.interaction == interaction
        && npc.state != EntityState::Dead
        && npc.hp > 0
        && learned_at_required_level(player, world, interaction, &npc.template.name)
}

pub(super) fn can_skin(player: &PlayerState, world: &World, npc: &NpcInstance) -> bool {
    if npc.entity_kind != EntityKind::Enemy
        || !matches!(
            npc.interaction,
            EntityInteraction::PassiveAttack | EntityInteraction::ActiveAttack
        )
        || npc.state != EntityState::Dead
    {
        return false;
    }
    learned_at_required_level(player, world, EntityInteraction::Item, &npc.template.name)
}
