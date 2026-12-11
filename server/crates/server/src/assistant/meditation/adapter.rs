use super::{has_chaser, Observation, Pose, Threat, Vitals};
use crate::{effects, items::ItemCatalogue, skills::SkillCatalogue};
use xlqy3_shared::models::{EntityState, NpcInstance, NpcTargetKind, PlayerState};

/// Project actual target identity: a monster targeting this player's pet is
/// not targeting the player object, even though target_player is the owner.
pub(crate) fn threat(player_name: &str, npc: &NpcInstance) -> Threat {
    Threat {
        targets_player: !player_name.is_empty()
            && npc.target_kind == NpcTargetKind::Player
            && npc.target_player == player_name,
        source_class: i32::from(npc.template.source_class),
        x: npc.x,
        y: npc.y,
    }
}

/// Running and AutoEscape are supplied by the authoritative MainLoop driver.
/// No default false escape decision is manufactured by this projection.
pub(crate) fn observe(
    player: &PlayerState,
    items: &ItemCatalogue,
    skills: &SkillCatalogue,
    npcs: &[NpcInstance],
    running: bool,
    escape_selected: bool,
) -> Observation {
    let stats = effects::effective_player_stats(player, skills);
    let pet_life = player
        .inventory
        .equip
        .get(9)
        .and_then(Option::as_ref)
        .filter(|pet| pet.kind == 8)
        .and_then(|pet| {
            items.definition(&pet.name).map(|definition| Vitals {
                current: pet.pet_life,
                maximum: crate::crafting::source_pet_life_max(
                    pet,
                    definition,
                    items.pet_mount_rules(),
                ),
            })
        })
        .unwrap_or_default();
    let threats: Vec<_> = npcs
        .iter()
        .filter(|npc| super::super::source_npcs::in_source_npc_list(npc))
        .map(|npc| threat(&player.name, npc))
        .collect();
    Observation {
        running,
        dead: player.actor.dead,
        casting_or_gathering: matches!(
            player.actor.entity_state,
            EntityState::Magic | EntityState::Gather | EntityState::Dig
        ) || player.cast.pending_skill_cast.is_some()
            || player.pending.pending_resource_action.is_some(),
        escape_selected,
        pose: match player.actor.entity_state {
            EntityState::Stand | EntityState::MountedStand => Pose::Stand,
            EntityState::Run | EntityState::MountedRun => Pose::Run,
            EntityState::Sit => Pose::Sit,
            _ => Pose::Other,
        },
        mounted: player.is_mounted(),
        chaser_within_800: has_chaser(player.location.x, player.location.y, &threats),
        life: Vitals {
            current: player.pools.life,
            maximum: stats.life_max,
        },
        thew: Vitals {
            current: player.pools.thew,
            maximum: stats.thew_max,
        },
        mana: Vitals {
            current: player.pools.mana,
            maximum: stats.mana_max,
        },
        pet_life,
    }
}
