//! 仙器 → 神器 锻造 at 欧冶子 (design §9.3, 2026-11-19).
//!
//! The 欧冶子 equipment window's second mode. The craft-bar item must be a
//! single 仙器 equipment piece or mount; the result is the same template as a
//! 神器. Kept: level (template), stars, quality, binding, gems, timed effects,
//! 洗练 lines and every non-roll permanent bit. Rerolled: the class-four
//! `SetItemAppe` bits (one per range, source order). Durability is refilled
//! to the new class's maximum, like an upgrade.
//!
//! Cost (tunable): 10 神器碎片 below level 70, 10 70级神器碎片 from level
//! 70; [`GOLD_PER_LEVEL`] × level 金钱 and [`NUMEN_PER_LEVEL`] × level 元神.
//! The checks keep the upgrade window's order: class, one craft item,
//! fragments (one stack, like `FindCarryItem`), gold, numen.
use rand::Rng;
use xlqy3_shared::equipment_upgrade::{
    EquipmentUpgradeItem, EquipmentUpgradeMode, EquipmentUpgradePreview, EquipmentUpgradeReject,
    EquipmentUpgradeStat, EquipmentUpgradeStatChange,
};
use xlqy3_shared::models::{ItemSlot, PlayerState};

use super::classes::{self, ALL_ROLL_BITS, ARTIFACT_CLASS, IMMORTAL_CLASS};
use crate::equipment::EffectiveItemStats;
use crate::equipment_lines::UpgradeContext;
use crate::items::ItemDefinition;

/// Reward ledger source of a forge (spend row).
pub(crate) const SOURCE_FORGE: &str = "forge_artifact";
pub(crate) const NOT_FORGEABLE: &str = "只有仙器装备和坐骑可以锻造成神器";
pub(crate) const CRAFT_SLOT_COUNT: &str = "生活技能栏只能放置一件物品";
pub(crate) const GOLD_SHORT: &str = "锻造所需金钱不足";
pub(crate) const NUMEN_SHORT: &str = "锻造所需元神不足";
pub(crate) const FRAGMENT: &str = "神器碎片";
pub(crate) const HIGH_FRAGMENT: &str = "70级神器碎片";
pub(crate) const FRAGMENT_COUNT: u16 = 10;
/// Required level from which the 70级 fragment is used.
pub(crate) const HIGH_FRAGMENT_LEVEL: i32 = 70;
pub(crate) const GOLD_PER_LEVEL: u64 = 20_000;
pub(crate) const NUMEN_PER_LEVEL: i32 = 500;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ForgeReject {
    pub(crate) kind: EquipmentUpgradeReject,
    pub(crate) message: String,
}

impl ForgeReject {
    fn new(kind: EquipmentUpgradeReject, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ForgePlan {
    pub(crate) craft_index: usize,
    pub(crate) template_id: String,
    pub(crate) name: String,
    pub(crate) fragment: &'static str,
    pub(crate) fragment_count: u16,
    pub(crate) fragment_index: usize,
    pub(crate) gold: u64,
    pub(crate) numen: i32,
}

#[derive(Debug, Default)]
struct Quote {
    craft_index: Option<usize>,
    item: Option<EquipmentUpgradeItem>,
    target: Option<EquipmentUpgradeItem>,
    fragment: &'static str,
    fragment_index: Option<usize>,
    fragment_available: u16,
    gold: u64,
    numen: i32,
    reject: Option<ForgeReject>,
}

/// The level that sets the cost: the template's required level.
fn cost_level(definition: &ItemDefinition) -> i32 {
    definition.requirements.level.max(1)
}

pub(crate) fn fragment_for(definition: &ItemDefinition) -> &'static str {
    if cost_level(definition) >= HIGH_FRAGMENT_LEVEL {
        HIGH_FRAGMENT
    } else {
        FRAGMENT
    }
}

pub(crate) fn cost(definition: &ItemDefinition) -> (u64, i32) {
    let level = cost_level(definition);
    (
        GOLD_PER_LEVEL * u64::try_from(level).unwrap_or(1),
        NUMEN_PER_LEVEL.saturating_mul(level),
    )
}

fn wire_item(
    context: UpgradeContext<'_>,
    definition: &ItemDefinition,
    item_class: i32,
) -> EquipmentUpgradeItem {
    let line_id = context
        .lines
        .line_of(&definition.id)
        .map(|line| line.id.clone())
        .unwrap_or_default();
    let tier = context
        .lines
        .tier_of(&definition.id)
        .unwrap_or_else(|| u8::try_from((definition.requirements.level / 10) * 10).unwrap_or(0));
    EquipmentUpgradeItem {
        template_id: definition.id.clone(),
        name: definition.name.clone(),
        line_id,
        tier,
        item_class: u8::try_from(item_class).unwrap_or(0),
    }
}

fn quote(context: UpgradeContext<'_>, player: &PlayerState) -> Quote {
    let mut quote = Quote {
        fragment: FRAGMENT,
        ..Quote::default()
    };
    let selected = crate::equipment_lines::craft_item(player);
    quote.craft_index = selected.map(|(index, _)| index);
    let definition = selected.and_then(|(_, item)| context.items.definition(&item.name));
    let forgeable = selected.is_some_and(|(_, item)| {
        classes::is_equipment_or_mount(item.kind) && item.item_class == IMMORTAL_CLASS
    });
    if let (Some((_, item)), Some(definition)) = (selected, definition) {
        quote.item = Some(wire_item(context, definition, item.item_class));
        quote.fragment = fragment_for(definition);
        if forgeable {
            quote.target = Some(wire_item(context, definition, ARTIFACT_CLASS));
        }
    }
    let (Some((_, _)), Some(definition), true) = (selected, definition, forgeable) else {
        quote.reject = Some(ForgeReject::new(
            EquipmentUpgradeReject::NotForgeable,
            NOT_FORGEABLE,
        ));
        return quote;
    };
    if player.inventory.craft.iter().flatten().count() != 1 {
        quote.reject = Some(ForgeReject::new(
            EquipmentUpgradeReject::CraftSlotCount,
            CRAFT_SLOT_COUNT,
        ));
        return quote;
    }
    let (fragment_index, available) =
        crate::equipment_lines::gem_stack(player, quote.fragment, FRAGMENT_COUNT, context.today);
    quote.fragment_index = fragment_index;
    quote.fragment_available = available;
    (quote.gold, quote.numen) = cost(definition);
    quote.reject = if fragment_index.is_none() {
        Some(ForgeReject::new(
            EquipmentUpgradeReject::GemShort,
            xlqy3_shared::tr!("{}不足{FRAGMENT_COUNT}个", quote.fragment),
        ))
    } else if player.wallet.gold < quote.gold {
        Some(ForgeReject::new(
            EquipmentUpgradeReject::GoldShort,
            GOLD_SHORT,
        ))
    } else if player.progress.numen < quote.numen {
        Some(ForgeReject::new(
            EquipmentUpgradeReject::NumenShort,
            NUMEN_SHORT,
        ))
    } else {
        None
    };
    quote
}

pub(crate) fn forge_plan(
    context: UpgradeContext<'_>,
    player: &PlayerState,
) -> Result<ForgePlan, ForgeReject> {
    let quote = quote(context, player);
    if let Some(reject) = quote.reject {
        return Err(reject);
    }
    let missing = || ForgeReject::new(EquipmentUpgradeReject::NotForgeable, NOT_FORGEABLE);
    let target = quote.target.ok_or_else(missing)?;
    Ok(ForgePlan {
        craft_index: quote.craft_index.ok_or_else(missing)?,
        template_id: target.template_id,
        name: target.name,
        fragment: quote.fragment,
        fragment_count: FRAGMENT_COUNT,
        fragment_index: quote.fragment_index.ok_or_else(missing)?,
        gold: quote.gold,
        numen: quote.numen,
    })
}

/// The 神器 made from `item` with the given class-four roll.
pub(crate) fn forged_item(
    item: &ItemSlot,
    definition: &ItemDefinition,
    roll: u32,
) -> anyhow::Result<ItemSlot> {
    let mut forged = item.clone();
    forged.item_class = ARTIFACT_CLASS;
    forged.appearance_flags = (item.appearance_flags & !ALL_ROLL_BITS) | roll;
    crate::task_ir::reload_source_comb_item(&mut forged, definition)?;
    forged.wear = forged.wear_max;
    Ok(forged)
}

/// Apply a plan made from this same player state. Returns the new item.
pub(crate) fn apply_forge<R: Rng + ?Sized>(
    context: UpgradeContext<'_>,
    player: &mut PlayerState,
    plan: &ForgePlan,
    rng: &mut R,
) -> anyhow::Result<ItemSlot> {
    let definition = context
        .items
        .definition_by_id(&plan.template_id)
        .ok_or_else(|| anyhow::anyhow!("forge template {} vanished", plan.name))?;
    let item = player.inventory.craft[plan.craft_index]
        .as_ref()
        .ok_or_else(|| anyhow::anyhow!("forge craft item vanished"))?;
    let forged = forged_item(
        item,
        definition,
        classes::roll_appearance(ARTIFACT_CLASS, rng),
    )?;
    let fragment = player.inventory.bag[plan.fragment_index]
        .as_mut()
        .filter(|stack| stack.name == plan.fragment && stack.quantity >= plan.fragment_count)
        .ok_or_else(|| anyhow::anyhow!("forge fragment stack vanished"))?;
    fragment.quantity -= plan.fragment_count;
    if fragment.quantity == 0 {
        let source_instance_id = fragment.source_instance_id;
        player.inventory.bag[plan.fragment_index] = None;
        player
            .inventory
            .note_source_item_removed(source_instance_id);
    }
    player.wallet.gold -= plan.gold;
    player.progress.numen -= plan.numen;
    player.inventory.craft[plan.craft_index] = Some(forged.clone());
    // Reward ledger spend row: negative gold/元神, consumed fragments.
    player
        .welfare
        .pending_grants
        .push(xlqy3_shared::welfare::RewardGrant {
            source: format!("{SOURCE_FORGE}:{}", plan.name),
            day: context.today,
            gold: -i64::try_from(plan.gold).unwrap_or(i64::MAX),
            numen: -i64::from(plan.numen),
            item_gold: 0,
            items: vec![(plan.fragment.to_owned(), u32::from(plan.fragment_count))],
        });
    tracing::info!(
        category = "锻造神器",
        actor = %player.name,
        text = %xlqy3_shared::tr!("锻造神器 {}", plan.name),
        "equipment forged"
    );
    Ok(forged)
}

fn stat_rows(
    item: &ItemSlot,
    definition: &ItemDefinition,
    pet_mount: Option<&crate::pet_mount::PetMountRules>,
) -> Vec<EquipmentUpgradeStatChange> {
    let Ok(forged) = forged_item(item, definition, item.appearance_flags & ALL_ROLL_BITS) else {
        return Vec::new();
    };
    let before = EffectiveItemStats::from_source(item, definition, pet_mount);
    let after = EffectiveItemStats::from_source(&forged, definition, pet_mount);
    let level = crate::equipment::equip_level_requirement(definition, item);
    [
        (
            EquipmentUpgradeStat::PhysicalAttack,
            before.attack[0],
            after.attack[0],
        ),
        (
            EquipmentUpgradeStat::MagicAttack,
            before.attack[1],
            after.attack[1],
        ),
        (
            EquipmentUpgradeStat::PhysicalDefense,
            before.defend[0],
            after.defend[0],
        ),
        (
            EquipmentUpgradeStat::MagicDefense,
            before.defend[1],
            after.defend[1],
        ),
        (
            EquipmentUpgradeStat::Accuracy,
            before.accuracy,
            after.accuracy,
        ),
        (EquipmentUpgradeStat::Dodge, before.dodge, after.dodge),
        (EquipmentUpgradeStat::Life, before.life, after.life),
        (EquipmentUpgradeStat::Thew, before.thew, after.thew),
        (EquipmentUpgradeStat::Mana, before.mana, after.mana),
        (
            EquipmentUpgradeStat::Durability,
            item.wear_max,
            forged.wear_max,
        ),
        (EquipmentUpgradeStat::RequiredLevel, level, level),
    ]
    .into_iter()
    .filter(|(_, before, after)| *before != 0 || *after != 0)
    .map(|(stat, before, after)| EquipmentUpgradeStatChange {
        stat,
        before,
        after,
    })
    .collect()
}

/// The 锻造神器 preview; a reject still carries what is known.
pub(crate) fn preview(
    context: UpgradeContext<'_>,
    player: &PlayerState,
) -> EquipmentUpgradePreview {
    let quote = quote(context, player);
    let stats = match (
        crate::equipment_lines::craft_item(player),
        quote.target.as_ref(),
    ) {
        (Some((_, item)), Some(_)) => context
            .items
            .definition(&item.name)
            .map(|definition| stat_rows(item, definition, context.items.pet_mount_rules()))
            .unwrap_or_default(),
        _ => Vec::new(),
    };
    let reject = quote.reject.unwrap_or(ForgeReject {
        kind: EquipmentUpgradeReject::None,
        message: String::new(),
    });
    EquipmentUpgradePreview {
        reject: reject.kind,
        message: reject.message,
        current: quote.item,
        gem: quote.fragment.to_string(),
        gem_count: if quote.target.is_some() {
            FRAGMENT_COUNT
        } else {
            0
        },
        target: quote.target,
        gem_available: quote.fragment_available,
        stats,
        gold_cost: quote.gold,
        gold_available: player.wallet.gold,
        numen_cost: quote.numen,
        numen_available: player.progress.numen,
        mode: EquipmentUpgradeMode::ForgeArtifact,
        ..EquipmentUpgradePreview::default()
    }
}

#[cfg(test)]
#[path = "forge_tests.rs"]
mod tests;
