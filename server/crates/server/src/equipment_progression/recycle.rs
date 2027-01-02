//! Batch equipment recycle for above-mortal gear (法器/宝器/仙器/神器).
use std::collections::BTreeMap;

use rand::Rng;
use xlqy3_shared::equipment_recycle::EquipmentRecycleState;
use xlqy3_shared::models::{ItemSlot, PlayerState};

use super::classes;
use super::inlay;
pub(crate) use super::recycle_declaration::{RecycleRules, PPM_SCALE};
use crate::items::ItemCatalogue;

#[derive(Clone, Copy)]
pub(crate) struct RecycleContext<'a> {
    pub(crate) rules: &'a RecycleRules,
    pub(crate) items: &'a ItemCatalogue,
    pub(crate) today: i32,
}

/// Protected-safe check: only unprotected, unprogressed above-mortal equipment
/// or mounts in the backpack can be batch-recycled. Unidentified drops are allowed.
pub(crate) fn is_recyclable(item: &ItemSlot, today: i32) -> bool {
    item.item_uid == 0
        && classes::is_equipment_or_mount(item.kind)
        && (1..=4).contains(&item.item_class)
        && !item.bound
        && !crate::quest_ring::is_rolled(item)
        && !crate::pet_mount::is_boss_mount(item)
        && item.enchant == 0
        && item.inlay_stacks.is_empty()
        && item.refine_lines.is_empty()
        && item.mount_tier == 0
        && !item.innate_affixes.iter().any(|a| a.is_gold)
        && item.v3_enchant_expires_ms == 0
        && !crate::inventory::is_expired(item, today)
}

fn class_selected(class_mask: u8, item_class: i32) -> bool {
    match item_class {
        1..=4 => (class_mask & (1_u8 << (item_class - 1))) != 0,
        _ => false,
    }
}

fn roll_daily_counters(player: &mut PlayerState, today: i32) {
    if player.equipment_progress.recycle_day != today {
        player.equipment_progress.recycle_day = today;
        player.equipment_progress.recycle_enhance_gems_today = 0;
        player.equipment_progress.recycle_refine_stones_today = 0;
        player.equipment_progress.recycle_inlay_gems_today = 0;
    }
}

fn effective_daily_counts(player: &PlayerState, today: i32) -> (u16, u16, u16) {
    if player.equipment_progress.recycle_day == today {
        (
            player.equipment_progress.recycle_enhance_gems_today,
            player.equipment_progress.recycle_refine_stones_today,
            player.equipment_progress.recycle_inlay_gems_today,
        )
    } else {
        (0, 0, 0)
    }
}

pub(crate) fn state(
    ctx: RecycleContext<'_>,
    player: &PlayerState,
    class_mask: u8,
    message: String,
) -> EquipmentRecycleState {
    let mut counts = [0_u16; 4];
    let mut preview_items = 0_u16;
    let mut preview_gold = 0_u64;
    let mut preview_numen = 0_u32;

    for item in player.inventory.bag.iter().flatten() {
        if !is_recyclable(item, ctx.today) {
            continue;
        }
        let idx = (item.item_class - 1) as usize;
        counts[idx] = counts[idx].saturating_add(1);
        if class_selected(class_mask, item.item_class) {
            preview_items = preview_items.saturating_add(1);
            if let Some(rule) = ctx.rules.rule_for(item.item_class) {
                preview_gold = preview_gold.saturating_add(rule.gold);
                preview_numen = preview_numen.saturating_add(rule.numen);
            }
        }
    }

    let (enhance_today, refine_today, inlay_today) = effective_daily_counts(player, ctx.today);
    EquipmentRecycleState {
        class_mask: class_mask & 0x0f,
        count_class1: counts[0],
        count_class2: counts[1],
        count_class3: counts[2],
        count_class4: counts[3],
        preview_items,
        preview_gold,
        preview_numen,
        enhance_today,
        enhance_cap: ctx.rules.daily_caps.enhance_gem,
        refine_today,
        refine_cap: ctx.rules.daily_caps.refine_stone,
        inlay_today,
        inlay_cap: ctx.rules.daily_caps.inlay_gem,
        message,
        // Filled by the session from `recycle_decompose`.
        decompose_items: 0,
        auto: Default::default(),
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct RecycleOutcome {
    pub(crate) recycled_count: u16,
    pub(crate) gold: u64,
    pub(crate) numen: u32,
    pub(crate) items: Vec<(String, u32)>,
    pub(crate) message: String,
}

/// Receive `count` of `name` into `inventory` in source stacks; `false`
/// when any stack does not fit (or the item is unknown).
fn grant_into(
    inventory: &mut xlqy3_shared::models::Inventory,
    items: &ItemCatalogue,
    name: &str,
    count: u32,
) -> bool {
    let Some(definition) = items.definition(name) else {
        return false;
    };
    let limit = u32::from(definition.behavior.stack.limit.max(1));
    let mut remaining = count;
    while remaining > 0 {
        let quantity = remaining.min(limit);
        let Ok(slot) = items.new_source_slot(name, quantity as u16) else {
            return false;
        };
        if crate::inventory::receive_source_item_to_bag(inventory, items, slot).is_err() {
            return false;
        }
        remaining -= quantity;
    }
    true
}

fn roll_ppm<R: Rng + ?Sized>(ppm: u32, rng: &mut R) -> bool {
    ppm > 0 && (ppm >= PPM_SCALE || rng.gen_range(0..PPM_SCALE) < ppm)
}

pub(crate) fn execute<R: Rng + ?Sized>(
    ctx: RecycleContext<'_>,
    player: &mut PlayerState,
    class_mask: u8,
    rng: &mut R,
) -> RecycleOutcome {
    roll_daily_counters(player, ctx.today);
    let mask = class_mask & 0x0f;
    let mut indices = Vec::new();
    for (index, slot) in player.inventory.bag.iter().enumerate() {
        if let Some(item) = slot {
            if is_recyclable(item, ctx.today) && class_selected(mask, item.item_class) {
                indices.push(index);
            }
        }
    }
    if indices.is_empty() {
        return RecycleOutcome {
            message: xlqy3_shared::tr!("背包中没有符合条件的可回收装备").to_string(),
            ..RecycleOutcome::default()
        };
    }

    // All-or-nothing: the outputs are granted into a copy of the bag (and the
    // daily counters rolled on a copy); a full bag refuses and keeps both.
    let mut inventory = player.inventory.clone();
    let mut progress = player.equipment_progress.clone();
    let mut total_gold = 0_u64;
    let mut total_numen = 0_u32;
    let mut granted_items: BTreeMap<String, u32> = BTreeMap::new();
    let caps = ctx.rules.daily_caps;

    for index in &indices {
        let item = inventory.bag[*index]
            .take()
            .expect("verified recyclable bag item");
        inventory.note_source_item_removed(item.source_instance_id);
        let Some(rule) = ctx.rules.rule_for(item.item_class) else {
            continue;
        };
        total_gold = total_gold.saturating_add(rule.gold);
        total_numen = total_numen.saturating_add(rule.numen);

        let req_level = ctx
            .items
            .definition(&item.name)
            .map_or(0, |def| def.requirements.level);
        let frag_name = if req_level >= ctx.rules.items.high_fragment_level {
            &ctx.rules.items.high_artifact_fragment
        } else {
            &ctx.rules.items.artifact_fragment
        };

        if rule.guaranteed_artifact_fragment > 0 {
            *granted_items.entry(frag_name.clone()).or_insert(0) +=
                u32::from(rule.guaranteed_artifact_fragment);
        } else if roll_ppm(rule.artifact_fragment_ppm, rng) {
            *granted_items.entry(frag_name.clone()).or_insert(0) += 1;
        }

        if progress.recycle_enhance_gems_today < caps.enhance_gem
            && roll_ppm(rule.enhance_gem_ppm, rng)
        {
            progress.recycle_enhance_gems_today += 1;
            *granted_items
                .entry(ctx.rules.items.enhance_gem.clone())
                .or_insert(0) += 1;
        }
        if progress.recycle_refine_stones_today < caps.refine_stone
            && roll_ppm(rule.refine_stone_ppm, rng)
        {
            progress.recycle_refine_stones_today += 1;
            *granted_items
                .entry(ctx.rules.items.refine_stone.clone())
                .or_insert(0) += 1;
        }
        if progress.recycle_inlay_gems_today < caps.inlay_gem
            && roll_ppm(rule.inlay_gem_ppm, rng)
        {
            progress.recycle_inlay_gems_today += 1;
            let gem = inlay::roll_default_random_gem(rng);
            *granted_items.entry(gem.to_string()).or_insert(0) += 1;
        }
    }

    let items_vec: Vec<(String, u32)> = granted_items.into_iter().collect();
    for (name, count) in &items_vec {
        if !grant_into(&mut inventory, ctx.items, name, *count) {
            return RecycleOutcome {
                message: xlqy3_shared::tr!("背包已满，回收所得物品放不下，本次未回收任何装备").to_string(),
                ..RecycleOutcome::default()
            };
        }
    }
    player.inventory = inventory;
    player.equipment_progress = progress;
    // `AddSpcGold` clamps at MAX_GOLD; report only what was credited.
    let total_gold = crate::gold::credit_gold(&mut player.gold, total_gold);
    player.numen = player
        .numen
        .saturating_add(i32::try_from(total_numen).unwrap_or(i32::MAX));

    player
        .welfare
        .pending_grants
        .push(xlqy3_shared::welfare::RewardGrant {
            source: "equipment_recycle".to_string(),
            day: ctx.today,
            gold: i64::try_from(total_gold).unwrap_or(i64::MAX),
            numen: i64::from(total_numen),
            item_gold: 0,
            items: items_vec.clone(),
        });

    let mut parts = vec![
        xlqy3_shared::tr!("钱×{}", total_gold),
        xlqy3_shared::tr!("元神×{}", total_numen),
    ];
    for (name, count) in &items_vec {
        parts.push(format!("{name}×{count}"));
    }
    let recycled_count = u16::try_from(indices.len()).unwrap_or(u16::MAX);
    let summary = parts.join("、");
    let message = xlqy3_shared::tr!("已回收 {} 件装备，获得：{}", recycled_count, summary);
    RecycleOutcome {
        recycled_count,
        gold: total_gold,
        numen: total_numen,
        items: items_vec,
        message,
    }
}

#[cfg(test)]
#[path = "recycle_tests.rs"]
mod tests;
