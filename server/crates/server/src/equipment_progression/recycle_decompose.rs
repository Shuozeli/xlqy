//! 一键分解 and 自动回收 (owner request 2026-11-23): bag equipment becomes the
//! raw materials of the original 分解 table (`\shop\物品\分解.txt`, the same
//! rules the 生活技能 分解 operation rolls, `crafting::decompose`).
//!
//! Eligibility follows the 分解 gates (Combined.cpp:640-680 / the server's
//! `decompose`): equipment only, the player at least `(class + 1) * 10`,
//! undated, at most 仙器 (神器 are never decomposed) and with an available
//! 分解 rule; plus the batch-recycle protection: never bound, enhanced,
//! inlaid, 洗练ed, 升阶ed or expired. Equipped items are not in the bag.
//! The filter adds a highest required level and a class mask.
//!
//! All-or-nothing like 一键回收: the materials are granted into a copy of
//! the bag, so a bag that cannot hold them keeps every item.

use std::collections::BTreeMap;

use rand::Rng;
use xlqy3_shared::equipment_progression::{AutoRecycleSettings, AUTO_RECYCLE_VERSION};
use xlqy3_shared::equipment_recycle::AutoRecycleRequest;
use xlqy3_shared::models::{ItemSlot, PlayerState};

use crate::crafting::CraftingCatalogue;
use crate::items::ItemCatalogue;

/// The one-click 一键分解 filter: every class 凡器..仙器, any level.
pub(crate) const ALL_DECOMPOSABLE_CLASSES: u8 = 0b1111;

#[derive(Clone, Copy)]
pub(crate) struct DecomposeContext<'a> {
    pub(crate) crafting: &'a CraftingCatalogue,
    pub(crate) items: &'a ItemCatalogue,
    pub(crate) today: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct DecomposeFilter {
    /// Highest required level taken; 0 = any.
    pub(crate) max_level: u8,
    /// bit 0 = 凡器 (class 0) … bit 3 = 仙器 (class 3).
    pub(crate) class_mask: u8,
}

impl DecomposeFilter {
    pub(crate) const ALL: Self = Self {
        max_level: 0,
        class_mask: ALL_DECOMPOSABLE_CLASSES,
    };

    fn takes(self, item: &ItemSlot, required_level: i32) -> bool {
        let class_bit = u8::try_from(item.item_class)
            .ok()
            .filter(|class| *class <= 3)
            .map(|class| 1_u8 << class);
        class_bit.is_some_and(|bit| self.class_mask & bit != 0)
            && (self.max_level == 0 || required_level <= i32::from(self.max_level))
    }
}

pub(crate) fn is_decomposable(
    ctx: DecomposeContext<'_>,
    player: &PlayerState,
    item: &ItemSlot,
    filter: DecomposeFilter,
) -> bool {
    let required_level = ctx
        .items
        .definition(&item.name)
        .map_or(0, |definition| definition.requirements.level);
    item.kind <= 6
        && (0..=3).contains(&item.item_class)
        && i32::from(player.level) >= (item.item_class + 1) * 10
        && item.expires_at_day == 0
        && !item.bound
        && !crate::quest_ring::is_rolled(item)
        && item.enchant == 0
        && item.inlay_stacks.is_empty()
        && item.refine_lines.is_empty()
        && item.mount_tier == 0
        && !item.innate_affixes.iter().any(|a| a.is_gold)
        && item.v3_enchant_expires_ms == 0
        && !crate::inventory::is_expired(item, ctx.today)
        && filter.takes(item, required_level)
        && ctx.crafting.decomposable(&item.name)
}

/// How many bag items `filter` would decompose now.
pub(crate) fn preview(ctx: DecomposeContext<'_>, player: &PlayerState, filter: DecomposeFilter) -> u16 {
    let count = player
        .inventory
        .bag
        .iter()
        .flatten()
        .filter(|item| is_decomposable(ctx, player, item, filter))
        .count();
    u16::try_from(count).unwrap_or(u16::MAX)
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct DecomposeOutcome {
    pub(crate) decomposed: u16,
    pub(crate) materials: Vec<(String, u32)>,
    pub(crate) message: String,
}

/// Decompose the bag items `select` picks among the eligible ones.
fn decompose_selected<R: Rng + ?Sized>(
    ctx: DecomposeContext<'_>,
    player: &mut PlayerState,
    filter: DecomposeFilter,
    select: impl Fn(&ItemSlot) -> bool,
    rng: &mut R,
) -> DecomposeOutcome {
    let indices: Vec<usize> = player
        .inventory
        .bag
        .iter()
        .enumerate()
        .filter_map(|(index, slot)| {
            slot.as_ref()
                .filter(|item| is_decomposable(ctx, player, item, filter) && select(item))
                .map(|_| index)
        })
        .collect();
    if indices.is_empty() {
        return DecomposeOutcome {
            message: xlqy3_shared::tr!("背包中没有符合条件的可分解装备").to_string(),
            ..DecomposeOutcome::default()
        };
    }
    let mut inventory = player.inventory.clone();
    let mut outputs: Vec<ItemSlot> = Vec::new();
    let mut materials: BTreeMap<String, u32> = BTreeMap::new();
    for index in &indices {
        let input = inventory.bag[*index].take().expect("verified decomposable bag item");
        inventory.note_source_item_removed(input.source_instance_id);
        let Some(Some((name, quantity))) = ctx.crafting.decomposition_roll(&input.name, rng) else {
            continue;
        };
        let Ok(mut output) = ctx.items.new_slot(&name, quantity) else {
            continue;
        };
        // Match the crafting window's material class and quality.
        output.item_class = input.item_class;
        output.quality = crate::items::produced_quality(output.kind, input.quality);
        *materials.entry(name).or_insert(0) += u32::from(quantity);
        outputs.push(output);
    }
    for output in outputs {
        if crate::inventory::receive_source_item_to_bag(&mut inventory, ctx.items, output).is_err() {
            return DecomposeOutcome {
                message: xlqy3_shared::tr!("背包已满，分解所得材料放不下，本次未分解任何装备")
                    .to_string(),
                ..DecomposeOutcome::default()
            };
        }
    }
    player.inventory = inventory;
    let decomposed = u16::try_from(indices.len()).unwrap_or(u16::MAX);
    let materials: Vec<(String, u32)> = materials.into_iter().collect();
    let gained = if materials.is_empty() {
        xlqy3_shared::tr!("无").to_string()
    } else {
        materials
            .iter()
            .map(|(name, count)| format!("{name}×{count}"))
            .collect::<Vec<_>>()
            .join("、")
    };
    DecomposeOutcome {
        decomposed,
        message: xlqy3_shared::tr!("已分解 {} 件装备，获得材料：{}", decomposed, gained),
        materials,
    }
}

/// 一键分解: every eligible bag equipment.
pub(crate) fn decompose_all<R: Rng + ?Sized>(
    ctx: DecomposeContext<'_>,
    player: &mut PlayerState,
    rng: &mut R,
) -> DecomposeOutcome {
    decompose_selected(ctx, player, DecomposeFilter::ALL, |_| true, rng)
}

/// Store the 自动回收 request. Equipment already in the bag is kept: only
/// items received afterwards (a higher `source_instance_id`) are taken.
pub(crate) fn set_auto(player: &mut PlayerState, request: AutoRecycleRequest) {
    player.equipment_progress.auto_recycle = AutoRecycleSettings {
        version: AUTO_RECYCLE_VERSION,
        enabled: request.enabled,
        max_level: request.max_level,
        class_mask: request.class_mask & ALL_DECOMPOSABLE_CLASSES,
        seen_instance_id: player.inventory.next_source_instance_id,
    };
}

/// The stored request, as the panel shows it (an unknown version reads off).
pub(crate) fn auto_request(player: &PlayerState) -> AutoRecycleRequest {
    let settings = &player.equipment_progress.auto_recycle;
    AutoRecycleRequest {
        enabled: settings.active(),
        max_level: settings.max_level,
        class_mask: settings.class_mask,
    }
}

/// 自动回收 on the player's next action: decompose the matching equipment
/// that entered the bag since the last pass. `None` when nothing was taken.
pub(crate) fn auto_recycle_new_items<R: Rng + ?Sized>(
    ctx: DecomposeContext<'_>,
    player: &mut PlayerState,
    rng: &mut R,
) -> Option<DecomposeOutcome> {
    let settings = player.equipment_progress.auto_recycle.clone();
    if !settings.active() {
        return None;
    }
    let watermark = settings.seen_instance_id;
    let newest = player.inventory.next_source_instance_id;
    if newest <= watermark {
        return None;
    }
    let filter = DecomposeFilter {
        max_level: settings.max_level,
        class_mask: settings.class_mask,
    };
    let outcome = decompose_selected(
        ctx,
        player,
        filter,
        |item| item.source_instance_id >= watermark,
        rng,
    );
    // A full bag keeps the items and retries on a later pass only for newer
    // items; the skipped ones stay in the bag like manual 分解 would.
    player.equipment_progress.auto_recycle.seen_instance_id = newest;
    (outcome.decomposed > 0).then(|| DecomposeOutcome {
        message: xlqy3_shared::tr!("自动回收：{}", outcome.message),
        ..outcome
    })
}

#[cfg(test)]
#[path = "recycle_decompose_tests.rs"]
mod tests;
