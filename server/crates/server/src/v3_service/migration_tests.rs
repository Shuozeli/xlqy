//! Stage 2 verification tests: zero-loss login migration from retired dual-bag
//! (`rec.bag` · 百宝囊) into single 1,000-slot `world.bag` (overflow 2,000-slot
//! `world.store`, 3,000-full residual safety), plus all 5 server trap guards
//! and direct `world.bag` producers/consumers.

use rand::rngs::SmallRng;
use rand::SeedableRng;
use xlqy3_shared::equipment_progression::{AutoRecycleSettings, AUTO_RECYCLE_VERSION};
use xlqy3_shared::models::PlayerState;
use xlqy3_shared::v3::bag::{ItemCategory, MountMake, V3StackItem};
use xlqy3_shared::v3::codec::{V3ActionKind, V3EquipFilterWire};
use xlqy3_shared::v3::config::EquipTier;
use xlqy3_shared::v3::equipment::{
    V3Affix, V3EquipmentItem, V3TempEnchant, ALL_TIERS_MASK, TIER_MASK_EXPLICIT,
};

use super::*;
use crate::equipment_progression::recycle::is_recyclable;
use crate::equipment_progression::recycle_decompose::{
    auto_recycle_new_items, is_decomposable, DecomposeContext, DecomposeFilter,
};
use crate::items::ItemCatalogue;

const NOW: u64 = 1_780_000_000_000;

fn items_catalogue() -> &'static ItemCatalogue {
    crate::pet_mount::test_items()
}

fn crafting_catalogue() -> &'static crate::crafting::CraftingCatalogue {
    static CRAFT: std::sync::OnceLock<crate::crafting::CraftingCatalogue> =
        std::sync::OnceLock::new();
    CRAFT.get_or_init(|| {
        let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../data");
        crate::crafting::CraftingCatalogue::load(&dir, items_catalogue())
            .expect("load crafting catalogue")
    })
}

fn test_player(name: &str) -> PlayerState {
    PlayerState {
        name: name.into(),
        profession: xlqy3_shared::models::Profession::Taoist,
        gender: xlqy3_shared::models::Gender::Male,
        ..PlayerState::default()
    }
}

fn gold_affix() -> V3Affix {
    V3Affix {
        id: "attack_pct".into(),
        label: "攻击百分比".into(),
        value: 8,
        unit: "%".into(),
        is_gold: true,
    }
}

fn make_piece(uid: u64, name: &str, tier: EquipTier, golds: usize, enchanted: bool) -> V3EquipmentItem {
    V3EquipmentItem {
        item_uid: uid,
        name: name.into(),
        slot_kind: 0,
        tier,
        level: 40,
        enhance_stars: 0,
        affixes: (0..golds).map(|_| gold_affix()).collect(),
        temp_enchant: enchanted.then(|| V3TempEnchant {
            direction_id: "breaker".into(),
            label: "破甲".into(),
            value: 10,
            unit: "%".into(),
            expires_at_ms: NOW + 3_600_000,
        }),
    }
}

#[test]
fn login_migration_reconciles_stalled_equips_clears_uids_and_splits_large_stacks() {
    let items = items_catalogue();
    let mut player = test_player("迁徙侠客");
    let mut rec = V3PlayerRecord {
        player_name: player.name.clone(),
        ..Default::default()
    };

    // 1. Stalled equip proxy in `sale[0]` with `sale_price = 888_888` + matching `stalled_equips[77]`.
    let stalled_piece = make_piece(77, "青锋剑", EquipTier::Divine, 2, true);
    let mut proxy = ordinary_equipment(items, &stalled_piece, NOW).unwrap();
    proxy.sale_price = 888_888;
    proxy.item_uid = 77;
    player.inventory.sale[0] = Some(proxy);
    rec.bag.stalled_equips.insert(77, stalled_piece);

    // Orphan stalled equip (no longer in `sale`) must migrate into `bag`.
    rec.bag
        .stalled_equips
        .insert(88, make_piece(88, "青锋剑", EquipTier::Immortal, 1, false));

    // Stale `item_uid != 0` in `bag` & `store` must be cleared to 0.
    let mut stale_bag = items.new_source_slot("铁矿石", 5).unwrap();
    stale_bag.item_uid = 999;
    player.inventory.bag[0] = Some(stale_bag);

    // 2. Equip bag: mortal + divine with 3 gold affixes.
    rec.bag
        .equip_bag
        .push(make_piece(101, "青锋剑", EquipTier::Mortal, 0, false));
    rec.bag
        .equip_bag
        .push(make_piece(102, "青锋剑", EquipTier::Divine, 3, true));

    // 3. Large `u64` stack in `item_bag` (must split cleanly by `min(stack_limit, 10_000)`).
    let ore_limit = u64::from(items.definition("铁矿石").unwrap().behavior.stack.limit.max(1))
        .min(world_bag::MAX_CHUNK_UNITS);
    let big_qty = ore_limit * 2 + 13;
    rec.bag.item_bag.push(V3StackItem {
        item_uid: 201,
        name: "铁矿石".into(),
        category: ItemCategory::Materials,
        quantity: big_qty,
        bound: false,
        mount_affixes: Vec::new(),
        mount_make: MountMake::default(),
    });

    // Enable legacy auto_recycle before migration to verify watermark protection.
    player.equipment_progress.auto_recycle = AutoRecycleSettings {
        version: AUTO_RECYCLE_VERSION,
        enabled: true,
        max_level: 0,
        class_mask: 0b1111,
        seen_instance_id: 0,
    };

    let report = migrate_legacy_bag_on_login(&mut player, &mut rec, items, NOW);
    assert!(report.changed);
    assert_eq!(report.reconciled_stalled, 1);
    assert_eq!(report.cleared_stale_uids, 1);
    assert_eq!(report.residual_count, 0);
    assert!(rec.bag.is_empty());
    assert_eq!(rec.bag.next_uid, 0);
    assert!(report.notice.is_some());

    // Sale item preserved price, affixes, enchant, and cleared `item_uid`.
    let sale0 = player.inventory.sale[0].as_ref().unwrap();
    assert_eq!(sale0.sale_price, 888_888);
    assert_eq!(sale0.item_uid, 0);
    assert_eq!(sale0.innate_affixes.len(), 2);
    assert!(sale0.v3_enchant_expires_ms > NOW);

    // No stale `item_uid != 0` remains anywhere.
    for slot in player
        .inventory
        .bag
        .iter()
        .chain(player.inventory.store.iter())
        .chain(player.inventory.sale.iter())
        .chain(player.inventory.equip.iter())
        .flatten()
    {
        assert_eq!(slot.item_uid, 0);
    }

    // Total 铁矿石 quantity conserved exactly (5 pre-existing + big_qty).
    let total_ore: u64 = player
        .inventory
        .bag
        .iter()
        .chain(player.inventory.store.iter())
        .flatten()
        .filter(|it| it.name == "铁矿石")
        .map(|it| u64::from(it.quantity))
        .sum();
    assert_eq!(total_ore, 5 + big_qty);

    // All 3 migrated equips (2 from equip_bag + 1 orphan stalled) are in bag.
    let bag_swords: Vec<_> = player
        .inventory
        .bag
        .iter()
        .flatten()
        .filter(|it| it.name == "青锋剑")
        .collect();
    assert_eq!(bag_swords.len(), 3);
    // Highest rarity/gold-affix count landed first!
    assert_eq!(bag_swords[0].item_class, 4);
    assert_eq!(bag_swords[0].innate_affixes.len(), 3);

    // Step 4: Legacy auto_recycle watermark advanced past all migrated items.
    assert_eq!(
        player.equipment_progress.auto_recycle.seen_instance_id,
        player.inventory.next_source_instance_id
    );
    let mut rng = SmallRng::seed_from_u64(1);
    let ctx = DecomposeContext {
        crafting: crafting_catalogue(),
        items,
        today: 1,
    };
    assert!(auto_recycle_new_items(ctx, &mut player, &mut rng).is_none());
}

#[test]
fn login_migration_overflows_to_store_and_preserves_residual_when_3000_full() {
    let items = items_catalogue();
    let mut player = test_player("满仓侠");
    let filler = items.new_source_slot("青锋剑", 1).unwrap();
    // Fill all 1,000 bag slots and 1,999 of 2,000 store slots (leaving 1 store slot free!).
    for idx in 0..player.inventory.bag.len() {
        player.inventory.bag[idx] = Some(filler.clone());
    }
    for idx in 0..(player.inventory.store.len() - 1) {
        player.inventory.store[idx] = Some(filler.clone());
    }

    let mut rec = V3PlayerRecord {
        player_name: player.name.clone(),
        ..Default::default()
    };
    rec.bag
        .equip_bag
        .push(make_piece(1, "青锋剑", EquipTier::Mortal, 0, false));
    rec.bag
        .equip_bag
        .push(make_piece(2, "青锋剑", EquipTier::Divine, 3, false));

    let report = migrate_legacy_bag_on_login(&mut player, &mut rec, items, NOW);
    assert_eq!(report.moved_to_bag, 0);
    assert_eq!(report.moved_to_store, 1);
    assert_eq!(report.residual_count, 1);
    // The Divine 3-gold sword won the single remaining store slot!
    let last_store = player.inventory.store[player.inventory.store.len() - 1]
        .as_ref()
        .unwrap();
    assert_eq!(last_store.item_class, 4);
    assert_eq!(last_store.innate_affixes.len(), 3);
    // The Mortal sword stayed safely in drain-only `rec.bag` (ZERO items dropped!).
    assert_eq!(rec.bag.equip_bag.len(), 1);
    assert_eq!(rec.bag.equip_bag[0].tier, EquipTier::Mortal);
    assert!(report.notice.as_deref().unwrap_or("").contains("暂存待迁"));
}

#[test]
fn traps_1_and_5_protect_gold_and_enchanted_gear_and_refresh_store_and_sale() {
    let items = items_catalogue();
    let mut player = test_player("守器侠");
    player.level = 100;

    // Trap 1: V3 gold-affix gear and active 24h-enchanted gear are NEVER recyclable or decomposable.
    let mut gold_sword = items.new_source_slot("青锋剑", 1).unwrap();
    gold_sword.item_class = 2;
    gold_sword.innate_affixes = vec![gold_affix()];
    let mut ench_sword = items.new_source_slot("青锋剑", 1).unwrap();
    ench_sword.item_class = 2;
    ench_sword.v3_enchant_expires_ms = NOW + 3_600_000;
    let ctx = DecomposeContext {
        crafting: crafting_catalogue(),
        items,
        today: 1,
    };
    assert!(!is_recyclable(&gold_sword, 1));
    assert!(!is_decomposable(ctx, &player, &gold_sword, DecomposeFilter::ALL));
    assert!(!is_recyclable(&ench_sword, 1));
    assert!(!is_decomposable(ctx, &player, &ench_sword, DecomposeFilter::ALL));

    // Trap 5: `refresh_enchants` clears expired 24h enchants on `store` and `sale` too.
    let mut expired_store = ench_sword.clone();
    expired_store.v3_enchant_expires_ms = NOW - 1_000;
    expired_store.v3_enchant_label = "破甲 +10%".into();
    let mut expired_sale = expired_store.clone();
    expired_sale.sale_price = 50_000;
    player.inventory.store[0] = Some(expired_store);
    player.inventory.sale[0] = Some(expired_sale);

    assert!(refresh_enchants(&mut player, items, NOW));
    assert_eq!(player.inventory.store[0].as_ref().unwrap().v3_enchant_expires_ms, 0);
    assert!(player.inventory.store[0].as_ref().unwrap().v3_enchant_label.is_empty());
    assert_eq!(player.inventory.sale[0].as_ref().unwrap().v3_enchant_expires_ms, 0);
    assert!(player.inventory.sale[0].as_ref().unwrap().v3_enchant_label.is_empty());
}

#[test]
fn direct_world_bag_gacha_alchemy_and_recycle_work_without_dual_bag() {
    let items = items_catalogue();
    let mut svc = V3RuntimeService::without_storage();
    let mut rng = SmallRng::seed_from_u64(42);
    let mut player = test_player("单包测试");
    player.gold = 5_000_000;

    // 1. Gacha consumes 天兽令 from world.bag and puts reward directly into world.bag.
    assert_eq!(
        world_bag::add_stack_to_bag_or_store(&mut player.inventory, items, "天兽令", 2, false),
        0
    );
    let (st, _) = svc.handle_session_action(
        &mut player,
        items,
        NOW,
        V3ActionKind::GachaPull,
        "",
        0,
        0,
        0,
        0,
        &mut rng,
    );
    assert!(st.ok, "{}", st.message);
    assert_eq!(world_bag::count_bag_item(&player.inventory, "天兽令"), 1);
    assert!(svc.players[&player.name].bag.is_empty());

    // 2. 灵气滤鼎 operates directly on world.bag via WorldBagStore.
    world_bag::add_stack_to_bag_or_store(&mut player.inventory, items, "铁矿石", 10, false);
    world_bag::add_stack_to_bag_or_store(&mut player.inventory, items, "滤鼎催化液", 2, false);
    let (st, _) = svc.handle_session_action(
        &mut player,
        items,
        NOW,
        V3ActionKind::FilterPurify,
        "ore_1_2",
        2,
        0,
        0,
        0,
        &mut rng,
    );
    assert!(st.ok, "{}", st.message);
    assert!(world_bag::count_bag_item(&player.inventory, "寒铁矿") >= 2);
    assert_eq!(world_bag::count_bag_item(&player.inventory, "凡阶灵砂"), 2);
    assert!(svc.players[&player.name].bag.is_empty());

    // 3. OneClickRecycle operates on world.bag (batch & single `bag:<slot>`).
    let mut junk = items.new_source_slot("青锋剑", 1).unwrap();
    junk.item_class = 0;
    let mut keeper = items.new_source_slot("青锋剑", 1).unwrap();
    keeper.item_class = 4;
    keeper.innate_affixes = vec![gold_affix()];
    let junk_slot = crate::inventory::add_to_bag(&mut player.inventory, items, junk)
        .unwrap()
        .slot;
    let keeper_slot = crate::inventory::add_to_bag(&mut player.inventory, items, keeper)
        .unwrap()
        .slot;
    // Single recycle `bag:<slot>`
    let (st, _) = svc.handle_session_action(
        &mut player,
        items,
        NOW,
        V3ActionKind::OneClickRecycle,
        &format!("bag:{junk_slot}"),
        0,
        0,
        0,
        0,
        &mut rng,
    );
    assert!(st.ok, "{}", st.message);
    assert!(player.inventory.bag[usize::from(junk_slot)].is_none());
    assert!(player.inventory.bag[usize::from(keeper_slot)].is_some());

    // Batch recycle keeps Divine keeper and recycles another Mortal sword.
    let mut junk2 = items.new_source_slot("青锋剑", 1).unwrap();
    junk2.item_class = 0;
    let junk2_slot = crate::inventory::add_to_bag(&mut player.inventory, items, junk2)
        .unwrap()
        .slot;
    let (st, _) = svc.handle_session_action_with_filter(
        &mut player,
        items,
        NOW,
        V3ActionKind::OneClickRecycle,
        "",
        0,
        0,
        0,
        0,
        V3EquipFilterWire {
            tier_mask: TIER_MASK_EXPLICIT | ALL_TIERS_MASK,
            ..Default::default()
        },
        &mut rng,
    );
    assert!(st.ok, "{}", st.message);
    assert!(player.inventory.bag[usize::from(junk2_slot)].is_none());
    assert!(player.inventory.bag[usize::from(keeper_slot)].is_some());

    // 4. Deprecated actions return `ok = false`.
    for deprecated in [
        V3ActionKind::ListEquipToStall,
        V3ActionKind::ListStackToStall,
        V3ActionKind::WearEquipment,
    ] {
        let (st, _) = svc.handle_session_action(
            &mut player,
            items,
            NOW,
            deprecated,
            "",
            1,
            0,
            0,
            0,
            &mut rng,
        );
        assert!(!st.ok, "{deprecated:?} must be rejected");
    }
}
