//! Building the pack contents and opening the pack.

use anyhow::{bail, Context, Result};
use rand::Rng;
use xlqy3_shared::models::{ItemSlot, PlayerState};

use super::contents::{profession_set, PET, PET_FAITH, PET_LEVEL, PET_STARS};
use super::mount::MountRules;
use crate::{
    equipment::EffectiveItemStats,
    equipment_progression::classes::{ARTIFACT_CLASS, TOP_QUALITY},
    inventory::{self, ItemScriptUse},
    items::ItemCatalogue,
};

/// Source pet metadata the original newcomer script gives 雪刃虎
/// (`GiveTaskItem("雪刃虎",4,4,9999999,1)`): 神兽, 极品.
const PET_APPEARANCE: u32 = 9_999_999;

/// Why the pack stayed closed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum OpenRejection {
    /// `强化礼包` wording for the same condition.
    BagFull,
}

impl OpenRejection {
    pub(crate) const fn reason(&self) -> &'static str {
        match self {
            Self::BagFull => "inventory-full",
        }
    }

    pub(crate) const fn message(&self) -> &'static str {
        match self {
            Self::BagFull => xlqy3_shared::tr!("物品栏空间不足"),
        }
    }
}

/// Every item the pack grants to `player`, in bag order. All are bound
/// (认主) like the source newcomer grants. Equipment gets the source
/// class-three `SetItemAppe` roll from `rng`; the mount is
/// [`MountRules::new_starter`].
/// Build the XLQY 3.0 starter pack contents from `world_tables.fbs` v3 economy
/// (starter pet, ascension pill, the permanent scrolls, 3× 经验丹).
pub(crate) fn contents_for_items(items: &ItemCatalogue) -> Result<Vec<ItemSlot>> {
    let cfg = crate::v3_config::current();
    let sp = &cfg.economy.starter_pack;
    let mut granted = Vec::with_capacity(6);
    granted.push(starter_pet(items)?);
    if let Some(first_pill) = sp.ascension_pills.first() {
        granted.push(bound(items.new_source_slot(first_pill, 1)?));
    }
    for scroll_name in &sp.permanent_scrolls {
        if let Ok(slot) = items.new_source_slot(scroll_name, 1) {
            granted.push(bound(slot));
        } else {
            let mut slot = ItemSlot::default();
            slot.name = scroll_name.clone();
            slot.quantity = 1;
            slot.bound = true;
            granted.push(slot);
        }
    }
    if sp.exp_pill_count > 0 {
        granted.push(bound(
            items.new_source_slot(&sp.exp_pill_name, sp.exp_pill_count)?,
        ));
    }
    Ok(granted)
}

pub(crate) fn contents_for<R: Rng + ?Sized>(
    player: &PlayerState,
    rules: &MountRules<'_>,
    _rng: &mut R,
) -> Result<Vec<ItemSlot>> {
    let cfg = crate::v3_config::current();
    let sp = &cfg.economy.starter_pack;
    let mut granted = Vec::with_capacity(16);

    // 1. Starter Lv50 8-piece equipment set (法器 starter tier, 0 stars, bound).
    if sp.grant_legacy_equipment {
        if let Some(set) = profession_set(player.profession, player.gender) {
            for equip_name in set.equipment {
                let mut piece = rules
                    .items
                    .new_task_reward_slot(equip_name, 1, 1, 0, true, 0)
                    .with_context(|| format!("missing starter Lv50 gear `{equip_name}`"))?;
                piece.wear = piece.wear_max;
                granted.push(piece);
            }
        }
    }

    // 2. The bound level-50 宝器 mount of the sect.
    if sp.grant_legacy_mount {
        if let Ok(mount) = rules.new_starter(player.profession) {
            granted.push(mount);
        }
    }

    // 3. Starter pet, ascension pill, the permanent scrolls, 3× 经验丹.
    granted.extend(contents_for_items(rules.items)?);
    Ok(granted)
}

/// 雪刃虎 at level 80, 220 faith (the scripted maximum) and 11 stars (owner
/// decision 2026-12-12), alive at full life.
pub(crate) fn starter_pet(items: &ItemCatalogue) -> Result<ItemSlot> {
    let mut pet = items.new_task_reward_slot(
        PET,
        ARTIFACT_CLASS,
        TOP_QUALITY,
        PET_APPEARANCE,
        true,
        PET_STARS,
    )?;
    pet.pet_level = PET_LEVEL;
    // The least accumulated EXP a level-80 pet can hold: source AddPetExp
    // keeps EXP across levels and levels while EXP >= level³ × (class + 1).
    pet.pet_exp = pet_level_floor_exp(PET_LEVEL, pet.item_class);
    pet.pet_faith = PET_FAITH;
    let definition = items.definition(PET).context("missing 雪刃虎 definition")?;
    pet.pet_life = EffectiveItemStats::from_source(&pet, definition, items.pet_mount_rules()).life;
    Ok(pet)
}

pub(crate) fn pet_level_floor_exp(level: u8, item_class: i32) -> i64 {
    let previous = i64::from(level.saturating_sub(1));
    previous * previous * previous * (i64::from(item_class) + 1)
}

fn bound(mut item: ItemSlot) -> ItemSlot {
    item.bound = true;
    item
}

/// Consume the selected pack and add its contents. Either everything is
/// granted or nothing changes.
pub(crate) fn open<R: Rng + ?Sized>(
    player: &mut PlayerState,
    rules: &MountRules<'_>,
    intent: &ItemScriptUse,
    rng: &mut R,
) -> Result<std::result::Result<(), OpenRejection>> {
    let items = rules.items;
    let mut granted = contents_for(player, rules, rng)?;
    crate::travel_scrolls::gift::leave_out_a_second_time(player, &mut granted);
    let mut next = player.clone();
    inventory::consume_script_item(&mut next, intent)
        .map_err(|error| anyhow::anyhow!(error.0))
        .context("starter pack selection changed")?;
    for item in granted {
        // Each item is a source NM_SPC_GET_ITEM receipt (its 你得到了 line).
        match inventory::receive_source_item_to_bag(&mut next.inventory, items, item) {
            Ok(_) => {}
            Err(error) if error.0 == "inventory-full" => return Ok(Err(OpenRejection::BagFull)),
            Err(error) => bail!("starter pack item rejected: {}", error.0),
        }
    }
    crate::travel_scrolls::gift::note(&mut next)?;
    *player = next;
    Ok(Ok(()))
}
