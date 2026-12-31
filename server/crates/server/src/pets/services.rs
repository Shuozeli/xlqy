//! Selected-server pet services that act on durable pet items rather than the
//! embedded runtime `KsSpc::m_Pet` projection.

use anyhow::{Context, Result};
use xlqy3_shared::models::PlayerState;

use crate::items::ItemCatalogue;

use super::PET_KIND;

/// 宠物自动复活卷轴 (owner request 2026-12-11, docs/pet-mount-progression.md
/// §11): the remake item that replaced the original 宠物忠诚卷轴. It is found
/// the same way the original scroll was (`FindCarryItem` in
/// `PetBeAttackByNpc`/`PetBeAttackByMpc`, GameMain.cpp:12767, 12795):
/// carried in the backpack, unexpired, checked and never consumed.
pub(crate) const AUTO_REVIVE_SCROLL: &str = "宠物自动复活卷轴";
/// The retired original item. Saves still holding it are converted on load
/// ([`migrate_legacy_faith_scrolls`]); no data file references it any more.
pub(crate) const LEGACY_FAITH_SCROLL: &str = "宠物忠诚卷轴";
const EQUIPPED_PET_SLOT: usize = 9;

/// Messages and durable mutation produced by one carried-pet service.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct CarriedPetService {
    pub changed: bool,
    pub gold_spent: u64,
    pub messages: Vec<&'static str>,
}

/// What the death of the equipped pet did to its durable item.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct PetDeathOutcome {
    /// One faith point was lost (no scroll, faith above zero).
    pub faith_lost: bool,
    /// The carried 宠物自动复活卷轴 brought the pet back to full life.
    pub revived: bool,
}

/// Whether an unexpired 宠物自动复活卷轴 is carried in the backpack.
pub(crate) fn carries_auto_revive_scroll(player: &PlayerState, today: i32) -> bool {
    player.inventory.bag.iter().flatten().any(|item| {
        item.name == AUTO_REVIVE_SCROLL
            && item.quantity >= 1
            && !crate::inventory::is_expired(item, today)
    })
}

/// The pet that the character has with him stays dead until it is revived.
pub(crate) fn equipped_pet_is_dead(player: &PlayerState) -> bool {
    player.inventory.equip[EQUIPPED_PET_SLOT]
        .as_ref()
        .is_some_and(|item| item.kind == PET_KIND && item.pet_life == 0)
}

/// The equipped pet has just reached zero life (`PetBeAttackByNpc` death
/// branch). Without a carried 宠物自动复活卷轴 it loses one faith point,
/// clamped at zero (`AddPetFaith(-1)`, GameMain.cpp:14407), and stays dead
/// until it is revived at the pet merchant or by 合成. With the scroll it
/// keeps its faith and is revived at once to the full life the merchant
/// revive gives (`RelivePet`); the scroll is not consumed.
pub(crate) fn apply_pet_death(
    player: &mut PlayerState,
    items: &ItemCatalogue,
    today: i32,
) -> PetDeathOutcome {
    let protected = carries_auto_revive_scroll(player, today);
    let Some(pet) = player.inventory.equip[EQUIPPED_PET_SLOT]
        .as_mut()
        .filter(|item| item.kind == PET_KIND)
    else {
        return PetDeathOutcome::default();
    };
    if !protected {
        let next = pet.pet_faith.saturating_sub(1).max(0);
        let faith_lost = next != pet.pet_faith;
        pet.pet_faith = next;
        return PetDeathOutcome {
            faith_lost,
            revived: false,
        };
    }
    let Some(definition) = items.definition(&pet.name) else {
        return PetDeathOutcome::default();
    };
    let life = crate::crafting::source_pet_life_max(pet, definition, items.pet_mount_rules());
    if life <= 0 {
        return PetDeathOutcome::default();
    }
    pet.pet_life = life;
    PetDeathOutcome {
        faith_lost: false,
        revived: true,
    }
}

/// Convert every retired 宠物忠诚卷轴 the character owns into a
/// 宠物自动复活卷轴: equipment, backpack, quick bar, craft grid, stall,
/// warehouse, trade grid, cursor, the unsaved pick queue and unclaimed mail
/// attachments. Only the name changes, so the count, the remaining validity
/// (`expires_at_day`), binding and cash-shop flag are kept. Idempotent; runs
/// on every save load.
pub(crate) fn migrate_legacy_faith_scrolls(player: &mut PlayerState) -> bool {
    let mut changed = false;
    let inventory = &mut player.inventory;
    let slots = inventory
        .equip
        .iter_mut()
        .chain(inventory.bag.iter_mut())
        .chain(inventory.quick.iter_mut())
        .chain(inventory.craft.iter_mut())
        .chain(inventory.sale.iter_mut())
        .chain(inventory.store.iter_mut())
        .chain(inventory.trade.iter_mut())
        .chain(std::iter::once(&mut inventory.cursor))
        .flatten()
        .chain(inventory.pending_pick_items.iter_mut());
    for item in slots {
        if item.name == LEGACY_FAITH_SCROLL {
            item.name = AUTO_REVIVE_SCROLL.to_string();
            changed = true;
        }
    }
    for mail in &mut player.mailbox.mails {
        for attachment in &mut mail.attachments {
            if let xlqy3_shared::mailbox::MailAttachment::Item { name, .. } = attachment {
                if name == LEGACY_FAITH_SCROLL {
                    *name = AUTO_REVIVE_SCROLL.to_string();
                    changed = true;
                }
            }
        }
    }
    changed
}

/// 雪刃虎, the 新手大礼包 pet.
pub(crate) const SNOWBLADE_TIGER: &str = "雪刃虎";

/// The stars every 雪刃虎 of an old save was raised to; the 3.0 starter pack
/// gives fewer.
const RAISED_TIGER_STARS: u8 = 11;

/// Raise every 雪刃虎 the character owns to 11 stars
/// (owner request 2026-12-11 to raise all of them; 11 stars decided
/// 2026-12-12: "雪虎改成11星吧"). Every pet
/// item named 雪刃虎 counts, whatever its source (the 新手大礼包, the
/// 雪刃虎卷轴 or a trade): equipment, backpack, quick bar, craft grid, stall,
/// warehouse, trade grid, cursor and the unsaved pick queue. Mail
/// attachments name an item and a count only; no reward mails a pet, and a
/// claimed attachment is a new item, so there is no star to raise there.
///
/// A pet already at 11 or more is left alone (never lowered). Only the
/// star count changes; current pet life is kept, as a source enhancement
/// keeps it (the maximum grows, the pet heals up to it). Idempotent. The
/// save loader runs it once, for saves written before version 13, so a
/// 雪刃虎 obtained later keeps its own stars.
pub(crate) fn raise_snowblade_tigers(player: &mut PlayerState) -> bool {
    let target = RAISED_TIGER_STARS;
    let mut changed = false;
    let inventory = &mut player.inventory;
    let slots = inventory
        .equip
        .iter_mut()
        .chain(inventory.bag.iter_mut())
        .chain(inventory.quick.iter_mut())
        .chain(inventory.craft.iter_mut())
        .chain(inventory.sale.iter_mut())
        .chain(inventory.store.iter_mut())
        .chain(inventory.trade.iter_mut())
        .chain(std::iter::once(&mut inventory.cursor))
        .flatten()
        .chain(inventory.pending_pick_items.iter_mut());
    for item in slots {
        if item.name == SNOWBLADE_TIGER && item.kind == PET_KIND && item.enchant < target {
            item.enchant = target;
            changed = true;
        }
    }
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
        let cost = i64::from(item.pet_level)
            * i64::from(1 + item.quality + item.item_class * 5);
        let cost = u64::try_from(cost.max(0)).context("pet revival cost")?;
        if player.gold < cost {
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
        player.gold -= cost;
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
        if player.gold < cost {
            outcome.messages.push(xlqy3_shared::tr!("金钱不足"));
            break;
        }
        player.gold -= cost;
        item.pet_faith += 1;
        outcome.gold_spent += cost;
        outcome.changed = true;
    }
    outcome
}

#[cfg(test)]
#[path = "services_tests.rs"]
mod tests;
