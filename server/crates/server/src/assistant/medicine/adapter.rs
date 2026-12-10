use super::{Observation, Vitals};
use crate::{effects, items::ItemCatalogue, skills::SkillCatalogue};
use xlqy3_shared::models::PlayerState;

/// Project the same effective maxima as the normal resource bars, including
/// temporary buffs; pet identity/life comes from the authoritative equipped pet.
pub(crate) fn observe(
    player: &PlayerState,
    items: &ItemCatalogue,
    skills: &SkillCatalogue,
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
    Observation {
        dead: player.actor.dead,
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
