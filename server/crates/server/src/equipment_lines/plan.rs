//! `upgrade_plan` / `apply_upgrade`: 欧冶子 swaps the template, keeps the instance.
//!
//! The checks keep the order and wording of the original
//! `\Task\活动\{60,70,80}级{class}.txt` scripts (class, single craft item,
//! one-stack gem count) with the tier taken from the item's line instead of a
//! menu choice. The 炼化/强化 gap charge follows (user decision 2026-11-16).
use super::catalogue::{EquipmentLineCatalogue, LineMember};
use crate::crafting::CraftingCatalogue;
use crate::equipment::EffectiveItemStats;
use crate::items::{ItemCatalogue, ItemDefinition};
use xlqy3_shared::equipment_upgrade::{
    EquipmentUpgradeItem, EquipmentUpgradeMode, EquipmentUpgradePreview, EquipmentUpgradeReject,
    EquipmentUpgradeStat, EquipmentUpgradeStatChange,
};
use xlqy3_shared::models::{ItemSlot, PlayerState};

pub(crate) const WRONG_CLASS: &str = "您合成栏中的物品不是凡器、法器、宝器、仙器或神器装备。";
pub(crate) const CRAFT_SLOT_COUNT: &str = "生活技能栏只能放置一件物品";
pub(crate) const NOT_UPGRADABLE: &str = "该装备无法升级";
pub(crate) const GOLD_SHORT: &str = "升级所需金钱不足";
pub(crate) const NUMEN_SHORT: &str = "升级所需元神不足";

/// The catalogues an upgrade reads.
#[derive(Clone, Copy)]
pub(crate) struct UpgradeContext<'a> {
    pub(crate) items: &'a ItemCatalogue,
    pub(crate) crafting: &'a CraftingCatalogue,
    pub(crate) lines: &'a EquipmentLineCatalogue,
    pub(crate) today: i32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct UpgradeReject {
    pub(crate) kind: EquipmentUpgradeReject,
    pub(crate) message: String,
}

impl UpgradeReject {
    fn new(kind: EquipmentUpgradeReject, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct UpgradePlan {
    pub(crate) craft_index: usize,
    pub(crate) line_id: String,
    pub(crate) current: LineMember,
    pub(crate) target: LineMember,
    pub(crate) class_label: String,
    pub(crate) gem: String,
    pub(crate) gem_count: u16,
    /// The backpack stack `TakeItem` would consume.
    pub(crate) gem_index: usize,
    pub(crate) gold: u64,
    pub(crate) numen: i32,
    /// 坐骑升级's 坐骑灵羽 (name, count); `None` for other lines.
    pub(crate) material: Option<(String, u16)>,
}

/// Everything the checks learned, also for a rejected plan's preview.
#[derive(Debug, Default)]
struct Quote {
    craft_index: Option<usize>,
    line_id: String,
    current: Option<LineMember>,
    target: Option<LineMember>,
    class_label: String,
    gem: String,
    gem_count: u16,
    gem_index: Option<usize>,
    gem_available: u16,
    gold: u64,
    numen: i32,
    material: String,
    material_count: u16,
    material_available: u16,
    reject: Option<UpgradeReject>,
}

/// `m_CombItem.GetHead()`: earliest-inserted craft item, not lowest slot.
pub(crate) fn craft_item(player: &PlayerState) -> Option<(usize, &ItemSlot)> {
    let index = player.inventory.first_craft_index()?;
    player.inventory.craft[index]
        .as_ref()
        .map(|item| (index, item))
}

/// `FindCarryItem`: the first unexpired backpack stack with at least `count`.
pub(crate) fn gem_stack(
    player: &PlayerState,
    gem: &str,
    count: u16,
    today: i32,
) -> (Option<usize>, u16) {
    let usable = |index: &usize| {
        player.inventory.bag[*index]
            .as_ref()
            .filter(|item| item.name == gem && !crate::inventory::is_expired(item, today))
    };
    let order = player.inventory.source_ordered_bag_indices();
    let found = order
        .iter()
        .copied()
        .find(|index| usable(index).is_some_and(|item| item.quantity >= count));
    let largest = order
        .iter()
        .filter_map(|index| usable(index).map(|item| item.quantity))
        .max()
        .unwrap_or(0);
    (found, largest)
}

/// Gold and numen the item's 炼化 steps and 强化 stars would have cost on the
/// target template beyond what they cost on the current one. Each step uses
/// the deterministic per-attempt price; a negative gap never refunds.
pub(crate) fn gap_charge(
    crafting: &CraftingCatalogue,
    item: &ItemSlot,
    current: &ItemDefinition,
    target: &ItemDefinition,
) -> anyhow::Result<(u64, i32)> {
    let mut gold = 0_u64;
    let mut numen = 0_i64;
    let score = item.item_class * 5 + item.quality;
    for step in 1..=score {
        let before = crafting.refinement_step_cost(current, item, step);
        let after = crafting.refinement_step_cost(target, item, step);
        if let (Some(before), Some(after)) = (before, after) {
            gold += u64::try_from((after.0 - before.0).max(0))?;
            numen += i64::from((after.1 - before.1).max(0));
        }
    }
    if item.item_class != 0 {
        for star in 0..item.enchant {
            let before = crafting.enhancement_attempt_cost(current, item.item_class, star)?;
            let after = crafting.enhancement_attempt_cost(target, item.item_class, star)?;
            gold += after.0.saturating_sub(before.0);
            numen += i64::from((after.1 - before.1).max(0));
        }
    }
    Ok((gold, i32::try_from(numen)?))
}

fn quote(context: UpgradeContext<'_>, player: &PlayerState) -> Quote {
    let mut quote = Quote::default();
    let selected = craft_item(player);
    quote.craft_index = selected.map(|(index, _)| index);
    // GetItemClass reads 0 from an empty m_CombItem.
    let item_class = selected.map_or(0, |(_, item)| item.item_class);
    let Some(class) = context.lines.class(item_class) else {
        quote.reject = Some(UpgradeReject::new(
            EquipmentUpgradeReject::WrongClass,
            WRONG_CLASS,
        ));
        return quote;
    };
    quote.class_label = class.label.clone();
    quote.gem = class.gem.clone();
    let definition = selected.and_then(|(_, item)| context.items.definition(&item.name));
    let line = definition.and_then(|definition| context.lines.line_of(&definition.id));
    if let (Some(line), Some(definition)) = (line, definition) {
        let tier = context.lines.tier_of(&definition.id);
        if let Some((material, count)) =
            tier.and_then(|tier| context.lines.extra_material(line, tier))
        {
            quote.material = material.to_owned();
            quote.material_count = count;
            quote.material_available =
                u16::try_from(crate::pet_mount::bag_count(player, material, context.today))
                    .unwrap_or(u16::MAX);
        }
        quote.line_id = line.id.clone();
        quote.current = context
            .lines
            .tier_of(&definition.id)
            .and_then(|tier| line.tier(tier))
            .cloned();
        quote.target = quote
            .current
            .as_ref()
            .and_then(|current| line.successor(current.tier))
            .cloned();
    }
    let count = player.inventory.craft.iter().flatten().count();
    if count != 1 {
        quote.reject = Some(UpgradeReject::new(
            EquipmentUpgradeReject::CraftSlotCount,
            CRAFT_SLOT_COUNT,
        ));
        return quote;
    }
    let (Some((_, item)), Some(current), Some(target)) =
        (selected, quote.current.clone(), quote.target.clone())
    else {
        quote.reject = Some(UpgradeReject::new(
            EquipmentUpgradeReject::NotUpgradable,
            NOT_UPGRADABLE,
        ));
        return quote;
    };
    let Some(gem_count) = context.lines.gem_count(current.tier, item_class) else {
        quote.reject = Some(UpgradeReject::new(
            EquipmentUpgradeReject::NotUpgradable,
            NOT_UPGRADABLE,
        ));
        return quote;
    };
    quote.gem_count = gem_count;
    let (gem_index, available) = gem_stack(player, &class.gem, gem_count, context.today);
    quote.gem_index = gem_index;
    quote.gem_available = available;
    let charge = context
        .items
        .definition_by_id(&target.template_id)
        .zip(definition)
        .and_then(|(target, current)| gap_charge(context.crafting, item, current, target).ok());
    let Some((gold, numen)) = charge else {
        quote.reject = Some(UpgradeReject::new(
            EquipmentUpgradeReject::NotUpgradable,
            NOT_UPGRADABLE,
        ));
        return quote;
    };
    (quote.gold, quote.numen) = (gold, numen);
    quote.reject = if gem_index.is_none() {
        Some(UpgradeReject::new(
            EquipmentUpgradeReject::GemShort,
            xlqy3_shared::tr!("{}不足{gem_count}个", class.gem),
        ))
    } else if quote.material_available < quote.material_count {
        Some(UpgradeReject::new(
            EquipmentUpgradeReject::MaterialShort,
            xlqy3_shared::tr!("{}不足{}个", quote.material, quote.material_count),
        ))
    } else if player.wallet.gold < gold {
        Some(UpgradeReject::new(
            EquipmentUpgradeReject::GoldShort,
            GOLD_SHORT,
        ))
    } else if player.progress.numen < numen {
        Some(UpgradeReject::new(
            EquipmentUpgradeReject::NumenShort,
            NUMEN_SHORT,
        ))
    } else {
        None
    };
    quote
}

pub(crate) fn upgrade_plan(
    context: UpgradeContext<'_>,
    player: &PlayerState,
) -> Result<UpgradePlan, UpgradeReject> {
    let quote = quote(context, player);
    if let Some(reject) = quote.reject {
        return Err(reject);
    }
    let missing = || UpgradeReject::new(EquipmentUpgradeReject::NotUpgradable, NOT_UPGRADABLE);
    Ok(UpgradePlan {
        craft_index: quote.craft_index.ok_or_else(missing)?,
        line_id: quote.line_id,
        current: quote.current.ok_or_else(missing)?,
        target: quote.target.ok_or_else(missing)?,
        class_label: quote.class_label,
        gem: quote.gem,
        gem_count: quote.gem_count,
        gem_index: quote.gem_index.ok_or_else(missing)?,
        gold: quote.gold,
        numen: quote.numen,
        material: (quote.material_count > 0).then(|| (quote.material, quote.material_count)),
    })
}

/// The instance after the swap: `SetItemName` reloads the definition and keeps
/// stars, class, quality, gems, rolled bits, flags and binding; durability is
/// refilled to the new template's maximum (user decision 2026-11-16).
fn upgraded_item(item: &ItemSlot, target: &ItemDefinition) -> anyhow::Result<ItemSlot> {
    let mut item = item.clone();
    item.name = target.name.clone();
    crate::task_ir::reload_source_comb_item(&mut item, target)?;
    item.wear = item.wear_max;
    Ok(item)
}

/// Apply a plan made from this same player state. Returns the new item.
pub(crate) fn apply_upgrade(
    context: UpgradeContext<'_>,
    player: &mut PlayerState,
    plan: &UpgradePlan,
) -> anyhow::Result<ItemSlot> {
    let target = context
        .items
        .definition_by_id(&plan.target.template_id)
        .ok_or_else(|| anyhow::anyhow!("upgrade target {} vanished", plan.target.name))?;
    let item = player.inventory.craft[plan.craft_index]
        .as_ref()
        .ok_or_else(|| anyhow::anyhow!("upgrade craft item vanished"))?;
    let upgraded = upgraded_item(item, target)?;
    // 坐骑升级's 坐骑灵羽 first: all or nothing across stacks.
    if let Some((material, count)) = &plan.material {
        anyhow::ensure!(
            crate::pet_mount::take_bag_items(player, material, u32::from(*count), context.today),
            "upgrade material {material} vanished"
        );
    }
    let gem = player.inventory.bag[plan.gem_index]
        .as_mut()
        .filter(|gem| gem.name == plan.gem && gem.quantity >= plan.gem_count)
        .ok_or_else(|| anyhow::anyhow!("upgrade gem stack vanished"))?;
    gem.quantity -= plan.gem_count;
    if gem.quantity == 0 {
        let source_instance_id = gem.source_instance_id;
        player.inventory.bag[plan.gem_index] = None;
        player
            .inventory
            .note_source_item_removed(source_instance_id);
    }
    player.wallet.gold -= plan.gold;
    player.progress.numen -= plan.numen;
    player.inventory.craft[plan.craft_index] = Some(upgraded.clone());
    tracing::info!(
        category = "装备升级",
        actor = %player.name,
        text = %xlqy3_shared::tr!("{}{}提升装备 {}→{}", plan.current.tier, plan.class_label, plan.current.name, plan.target.name),
        "equipment upgrade"
    );
    Ok(upgraded)
}

fn wire_item(line_id: &str, member: &LineMember, item_class: i32) -> EquipmentUpgradeItem {
    EquipmentUpgradeItem {
        template_id: member.template_id.clone(),
        name: member.name.clone(),
        line_id: line_id.to_string(),
        tier: member.tier,
        item_class: u8::try_from(item_class).unwrap_or(0),
    }
}

fn stat_rows(
    item: &ItemSlot,
    current: &ItemDefinition,
    target: &ItemDefinition,
    pet_mount: Option<&crate::pet_mount::PetMountRules>,
) -> anyhow::Result<Vec<EquipmentUpgradeStatChange>> {
    let upgraded = upgraded_item(item, target)?;
    let before = EffectiveItemStats::from_source(item, current, pet_mount);
    let after = EffectiveItemStats::from_source(&upgraded, target, pet_mount);
    let level =
        |definition: &ItemDefinition| crate::equipment::equip_level_requirement(definition, item);
    let rows = [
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
            upgraded.wear_max,
        ),
        (
            EquipmentUpgradeStat::RequiredLevel,
            level(current),
            level(target),
        ),
    ];
    Ok(rows
        .into_iter()
        .filter(|(_, before, after)| *before != 0 || *after != 0)
        .map(|(stat, before, after)| EquipmentUpgradeStatChange {
            stat,
            before,
            after,
        })
        .collect())
}

/// The preview the client shows; a reject still carries what is known.
pub(crate) fn preview(
    context: UpgradeContext<'_>,
    player: &PlayerState,
) -> EquipmentUpgradePreview {
    let quote = quote(context, player);
    let mut stats = Vec::new();
    if let (Some((_, item)), Some(current), Some(target)) = (
        craft_item(player),
        quote.current.as_ref(),
        quote.target.as_ref(),
    ) {
        let current = context.items.definition_by_id(&current.template_id);
        let target = context.items.definition_by_id(&target.template_id);
        if let (Some(current), Some(target)) = (current, target) {
            stats = stat_rows(item, current, target, context.items.pet_mount_rules())
                .unwrap_or_default();
        }
    }
    let reject = quote.reject.unwrap_or(UpgradeReject {
        kind: EquipmentUpgradeReject::None,
        message: String::new(),
    });
    let item_class = craft_item(player).map_or(0, |(_, item)| item.item_class);
    EquipmentUpgradePreview {
        reject: reject.kind,
        message: reject.message,
        current: quote
            .current
            .as_ref()
            .map(|member| wire_item(&quote.line_id, member, item_class)),
        target: quote
            .target
            .as_ref()
            .map(|member| wire_item(&quote.line_id, member, item_class)),
        gem: quote.gem,
        gem_count: quote.gem_count,
        gem_available: quote.gem_available,
        stats,
        gold_cost: quote.gold,
        gold_available: player.wallet.gold,
        numen_cost: quote.numen,
        numen_available: player.progress.numen,
        mode: EquipmentUpgradeMode::Upgrade,
        material: quote.material,
        material_count: quote.material_count,
        material_available: quote.material_available,
    }
}
