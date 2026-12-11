//! Selected-server pet services that act on durable pet items rather than the
//! embedded runtime `KsSpc::m_Pet` projection.

use anyhow::{Context, Result};
use xlqy3_shared::models::PlayerState;

use crate::items::ItemCatalogue;

use super::PET_KIND;

/// Carried item that `PetBeAttackByNpc` / `PetBeAttackByMpc` look up with
/// `FindCarryItem` (GameMain.cpp:12767, 12795) to waive the death faith loss.
pub(crate) const FAITH_SCROLL: &str = "宠物忠诚卷轴";
const EQUIPPED_PET_SLOT: usize = 9;

/// Messages and durable mutation produced by one carried-pet service.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct CarriedPetService {
    pub changed: bool,
    pub gold_spent: u64,
    pub messages: Vec<&'static str>,
}

/// `PetBeAttackByNpc`/`PetBeAttackByMpc` death branch: unless an unexpired
/// `宠物忠诚卷轴` is carried in the backpack (checked, never consumed), the
/// equipped pet loses one faith point clamped at zero (`AddPetFaith(-1)`,
/// GameMain.cpp:14407). Returns whether the durable item changed.
pub(crate) fn apply_death_faith_loss(player: &mut PlayerState, today: i32) -> bool {
    let protected = player.inventory.bag.iter().flatten().any(|item| {
        item.name == FAITH_SCROLL
            && item.quantity >= 1
            && !crate::inventory::is_expired(item, today)
    });
    if protected {
        return false;
    }
    let Some(pet) = player.inventory.equip[EQUIPPED_PET_SLOT]
        .as_mut()
        .filter(|item| item.kind == PET_KIND)
    else {
        return false;
    };
    let next = pet.pet_faith.saturating_sub(1).max(0);
    let changed = next != pet.pet_faith;
    pet.pet_faith = next;
    changed
}

/// Server command `复活宠物` (`TMainForm::RelivePet`, GameMain.cpp:13204),
/// sent by the pet merchant script. Every dead backpack pet that the owner
/// can afford is revived to full life for `level * (1 + quality + class * 5)`;
/// unaffordable pets are skipped silently and later ones are still tried.
pub(crate) fn relive_carried_pets(
    player: &mut PlayerState,
    items: Option<&ItemCatalogue>,
) -> Result<CarriedPetService> {
    let mut outcome = CarriedPetService::default();
    for index in player.inventory.source_ordered_bag_indices() {
        let Some(item) = player.inventory.bag[index].as_mut() else {
            continue;
        };
        if item.kind != PET_KIND || item.pet_life != 0 {
            continue;
        }
        let cost = i64::from(item.pet_level) * i64::from(1 + item.quality + item.item_class * 5);
        let cost = u64::try_from(cost.max(0)).context("pet revival cost")?;
        if player.wallet.gold < cost {
            continue;
        }
        let definition = items
            .context("RelivePet requires the source item catalogue")?
            .definition(&item.name)
            .with_context(|| format!("pet item '{}' is absent from source catalogue", item.name))?;
        item.pet_life = crate::crafting::source_pet_life_max(
            item,
            definition,
            items.and_then(|items| items.pet_mount_rules()),
        );
        player.wallet.gold -= cost;
        outcome.gold_spent += cost;
        outcome.changed = true;
        outcome.messages.push(xlqy3_shared::tr!("宠物已经复活"));
    }
    Ok(outcome)
}

/// Server command `驯服宠物` (`TMainForm::TamePet`, GameMain.cpp:13227):
/// each backpack pet below 100 faith gains one point for 100 gold, or
/// `(faith - 50) * 100` above 50 faith. The first unaffordable pet reports
/// `金钱不足` and stops the walk.
pub(crate) fn tame_carried_pets(player: &mut PlayerState) -> CarriedPetService {
    let mut outcome = CarriedPetService::default();
    for index in player.inventory.source_ordered_bag_indices() {
        let Some(item) = player.inventory.bag[index].as_mut() else {
            continue;
        };
        if item.kind != PET_KIND || item.pet_faith >= 100 {
            continue;
        }
        let cost = if item.pet_faith > 50 {
            u64::try_from((item.pet_faith - 50) * 100).unwrap_or(0)
        } else {
            100
        };
        if player.wallet.gold < cost {
            outcome.messages.push(xlqy3_shared::tr!("金钱不足"));
            break;
        }
        player.wallet.gold -= cost;
        item.pet_faith += 1;
        outcome.gold_spent += cost;
        outcome.changed = true;
    }
    outcome
}

#[cfg(test)]
#[path = "services_tests.rs"]
mod tests;
