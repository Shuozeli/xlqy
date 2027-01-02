//! Reworked XLQY 3.0 「遗落宝箱」 reward table.
//!
//! Replaces the legacy 20k-exp script reward with a 4-tier (10,000 basis points)
//! Rust-backed table:
//! - 55.5% (5550 bp): L5–7 high-tier materials (2..=4 qty)
//! - 30.0% (3000 bp): Tier 8 Spirit Realm materials (1..=2 qty)
//! - 14.0% (1400 bp): Rare growth resources or 1 weighted inlay gem
//! -  0.5% (  50 bp): Top treasures (1 qty) + full-server celebration broadcast
//!
//! Bag space is checked BEFORE consuming the key so a player never loses a key
//! when their bag is full.

use anyhow::{anyhow, Result};
use rand::Rng;
use xlqy3_shared::models::PlayerState;

use super::{
    policy::Authorization,
    reward::{Catalogues, StagedOpening},
};
use crate::task_ir::{DialogueAdvance, TaskMutationEffects, TaskWorldAction};

pub(crate) const LOST_CHEST_NAME: &str = xlqy3_shared::tr!("遗落宝箱");

pub(crate) const TOTAL_BP: u32 = 10_000;
pub(crate) const TIER_HIGH_MATERIALS_BP: u32 = 5_550;
pub(crate) const TIER_SPIRIT_REALM_BP: u32 = 3_000;
pub(crate) const TIER_RARE_GROWTH_BP: u32 = 1_400;
pub(crate) const TIER_TOP_TREASURE_BP: u32 = 50;

const _: () = assert!(
    TIER_HIGH_MATERIALS_BP + TIER_SPIRIT_REALM_BP + TIER_RARE_GROWTH_BP + TIER_TOP_TREASURE_BP
        == TOTAL_BP
);

/// 55.5% tier: 23 verified L5–7 crafting/alchemy materials (2..=4 qty).
pub(crate) const HIGH_MATERIALS: [&str; 23] = [
    xlqy3_shared::tr!("金沙矿石"),
    xlqy3_shared::tr!("翡翠"),
    xlqy3_shared::tr!("琥珀"),
    xlqy3_shared::tr!("玛瑙"),
    xlqy3_shared::tr!("五行灵石"),
    xlqy3_shared::tr!("聚神魄"),
    xlqy3_shared::tr!("纳华水"),
    xlqy3_shared::tr!("噬仙液"),
    xlqy3_shared::tr!("龙葵"),
    xlqy3_shared::tr!("牡丹"),
    xlqy3_shared::tr!("何首乌"),
    xlqy3_shared::tr!("龙筋"),
    xlqy3_shared::tr!("仙豹皮"),
    xlqy3_shared::tr!("魔熊皮"),
    xlqy3_shared::tr!("死之凝魄"),
    xlqy3_shared::tr!("乌蔹莓"),
    xlqy3_shared::tr!("芍药"),
    xlqy3_shared::tr!("金刚木"),
    xlqy3_shared::tr!("生之凝魄"),
    xlqy3_shared::tr!("火灵石"),
    xlqy3_shared::tr!("金灵石"),
    xlqy3_shared::tr!("蛟筋"),
    xlqy3_shared::tr!("熊胆"),
];

/// 30.0% tier: 9 Tier 8 Spirit Realm materials (1..=2 qty).
pub(crate) const SPIRIT_REALM_MATERIALS: [&str; 9] = [
    xlqy3_shared::tr!("玄天陨铁"),
    xlqy3_shared::tr!("太古星晶"),
    xlqy3_shared::tr!("太初灵石"),
    xlqy3_shared::tr!("九叶还魂草"),
    xlqy3_shared::tr!("太清灵芝"),
    xlqy3_shared::tr!("建木神枝"),
    xlqy3_shared::tr!("瑶池仙露"),
    xlqy3_shared::tr!("太古兽皮"),
    xlqy3_shared::tr!("神兽灵筋"),
];

/// 14.0% tier: fixed rare growth resources (the 7th entry is a weighted random inlay gem).
pub(crate) const RARE_GROWTH_FIXED: [(&str, u16, u16); 6] = [
    (xlqy3_shared::tr!("强化宝石"), 2, 3),
    (xlqy3_shared::tr!("兽魂石"), 2, 3),
    (xlqy3_shared::tr!("坐骑灵羽"), 2, 3),
    (xlqy3_shared::tr!("神阶灵砂"), 2, 2),
    (xlqy3_shared::tr!("补天修器包"), 1, 1),
    (xlqy3_shared::tr!("五行炼化符"), 1, 1),
];

/// 0.5% tier: 18 verified 3.0 top treasures (1 qty, full-server broadcast).
/// Note: `70级神器碎片` was retired in XLQY 3.0 (`REMOVED_V3_SHARD_ITEMS` deletes it on login),
/// so `无瑕升级宝石` takes the equipment-upgrade top-core slot alongside `完美升级宝石`.
pub(crate) const TOP_TREASURES: [&str; 18] = [
    // Top core
    xlqy3_shared::tr!("天兽令"),
    xlqy3_shared::tr!("神兵灵匣"),
    xlqy3_shared::tr!("无瑕升级宝石"),
    xlqy3_shared::tr!("强化保护"),
    xlqy3_shared::tr!("完美升级宝石"),
    // T5 rare inlay gems
    xlqy3_shared::tr!("吸血宝石"),
    xlqy3_shared::tr!("吸体宝石"),
    xlqy3_shared::tr!("吸蓝宝石"),
    xlqy3_shared::tr!("火攻宝石"),
    xlqy3_shared::tr!("电攻宝石"),
    xlqy3_shared::tr!("冰攻宝石"),
    // Top elixirs & pet/mount treasures
    xlqy3_shared::tr!("七彩金丹"),
    xlqy3_shared::tr!("五色仙石丹"),
    xlqy3_shared::tr!("生生造化丹"),
    xlqy3_shared::tr!("免死丹"),
    xlqy3_shared::tr!("单宠灵泉露"),
    xlqy3_shared::tr!("70级坐骑升级符"),
    xlqy3_shared::tr!("坐骑炼神符"),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LostChestTier {
    HighMaterial,
    SpiritRealmMaterial,
    RareGrowth,
    TopTreasure,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct RolledReward {
    pub tier: LostChestTier,
    pub item_name: &'static str,
    pub quantity: u16,
    pub world_broadcast: bool,
}

pub(crate) fn has_free_bag_slot(player: &PlayerState) -> bool {
    player.inventory.bag.iter().any(Option::is_none)
}

pub(crate) fn roll_reward<R: Rng + ?Sized>(rng: &mut R) -> RolledReward {
    let bp = rng.gen_range(0_u32..TOTAL_BP);
    roll_reward_at_bp(bp, rng)
}

pub(crate) fn roll_reward_at_bp<R: Rng + ?Sized>(bp: u32, rng: &mut R) -> RolledReward {
    if bp < TIER_HIGH_MATERIALS_BP {
        let item_name = HIGH_MATERIALS[rng.gen_range(0..HIGH_MATERIALS.len())];
        let quantity = rng.gen_range(2_u16..=4_u16);
        RolledReward {
            tier: LostChestTier::HighMaterial,
            item_name,
            quantity,
            world_broadcast: false,
        }
    } else if bp < TIER_HIGH_MATERIALS_BP + TIER_SPIRIT_REALM_BP {
        let item_name = SPIRIT_REALM_MATERIALS[rng.gen_range(0..SPIRIT_REALM_MATERIALS.len())];
        let quantity = rng.gen_range(1_u16..=2_u16);
        RolledReward {
            tier: LostChestTier::SpiritRealmMaterial,
            item_name,
            quantity,
            world_broadcast: false,
        }
    } else if bp < TIER_HIGH_MATERIALS_BP + TIER_SPIRIT_REALM_BP + TIER_RARE_GROWTH_BP {
        let pick = rng.gen_range(0..(RARE_GROWTH_FIXED.len() + 1));
        if pick < RARE_GROWTH_FIXED.len() {
            let (item_name, min_qty, max_qty) = RARE_GROWTH_FIXED[pick];
            let quantity = if min_qty == max_qty {
                min_qty
            } else {
                rng.gen_range(min_qty..=max_qty)
            };
            RolledReward {
                tier: LostChestTier::RareGrowth,
                item_name,
                quantity,
                world_broadcast: false,
            }
        } else {
            let item_name = crate::equipment_progression::inlay::roll_default_random_gem(rng);
            RolledReward {
                tier: LostChestTier::RareGrowth,
                item_name,
                quantity: 1,
                world_broadcast: false,
            }
        }
    } else {
        let item_name = TOP_TREASURES[rng.gen_range(0..TOP_TREASURES.len())];
        RolledReward {
            tier: LostChestTier::TopTreasure,
            item_name,
            quantity: 1,
            world_broadcast: true,
        }
    }
}

pub(crate) fn stage_lost_chest<R: Rng>(
    player: &PlayerState,
    authorized: &Authorization,
    catalogues: Catalogues<'_>,
    today: i32,
    rng: &mut R,
) -> Result<StagedOpening> {
    if !has_free_bag_slot(player) {
        return Err(anyhow!(xlqy3_shared::tr!("背包已满，无法开启遗落宝箱")));
    }

    let reward = roll_reward(rng);
    let slot = catalogues
        .items
        .new_slot(reward.item_name, reward.quantity)?;

    let mut next = player.clone();
    next.inventory.normalize_source_item_order();
    let key = next.inventory.bag[authorized.key_slot]
        .as_mut()
        .expect("validated key");
    key.quantity -= 1;
    if key.quantity == 0 {
        let id = key.source_instance_id;
        next.inventory.bag[authorized.key_slot] = None;
        next.inventory.note_source_item_removed(id);
    }

    crate::inventory::add_to_bag(&mut next.inventory, catalogues.items, slot)
        .map_err(|_| anyhow!(xlqy3_shared::tr!("背包已满，无法开启遗落宝箱")))?;
    crate::inventory::record_source_item_receipt(
        &mut next.inventory,
        reward.item_name,
        u64::from(reward.quantity),
    );

    let mut effects = TaskMutationEffects {
        inventory_changed: true,
        ..TaskMutationEffects::default()
    };
    effects.system_messages.push(xlqy3_shared::tr!(
        "开启遗落宝箱，获得【{}】×{}！",
        reward.item_name,
        reward.quantity
    ));

    let mut world_actions = Vec::new();
    if reward.world_broadcast {
        world_actions.push(TaskWorldAction::celebration(xlqy3_shared::tr!(
            "恭喜『{}』开启遗落宝箱，竟获得顶级天材地宝【{}】！",
            next.name,
            reward.item_name
        )));
    }

    crate::task_objectives::reconcile_item_progress(&mut next)?;
    crate::equipment::recalculate_player(&mut next, catalogues.items, today);
    crate::effects::clamp_player_resources(&mut next, catalogues.skills);

    let advance = DialogueAdvance {
        message: None,
        presentation_messages: Vec::new(),
        complete: true,
        mutated: true,
        effects,
        world_actions,
        database_actions: Vec::new(),
    };

    Ok(StagedOpening {
        player: next,
        drops: catalogues.drops.clone(),
        floor_items: Vec::new(),
        advance,
    })
}

#[cfg(test)]
pub(crate) fn all_static_reward_names() -> Vec<&'static str> {
    HIGH_MATERIALS
        .iter()
        .copied()
        .chain(SPIRIT_REALM_MATERIALS.iter().copied())
        .chain(RARE_GROWTH_FIXED.iter().map(|(name, _, _)| *name))
        .chain(TOP_TREASURES.iter().copied())
        .collect()
}
