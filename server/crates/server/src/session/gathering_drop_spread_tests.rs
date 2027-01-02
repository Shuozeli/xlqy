//! Floor scatter of gathered rewards (GameServer GameMain.cpp).
//!
//! `SendSpcExploreItem` (GameMain.cpp:15920-15921) scatters around the
//! player with `GmRandom(-64, 64)` / `GmRandom(-32, 32)`, while
//! `SendSpcPeelItem` (GameMain.cpp:16046-16047) scatters around the corpse
//! with the tighter `GmRandom(-32, 32)` / `GmRandom(-16, 16)`.

use super::{source_gathering_drop_position_with_rng, SourceGatheringDropKind};
use rand::{rngs::StdRng, SeedableRng};

fn spread(kind: SourceGatheringDropKind) -> (i32, i32, i32, i32) {
    let mut rng = StdRng::seed_from_u64(0x5eed_0089);
    let (mut min_x, mut max_x, mut min_y, mut max_y) = (i32::MAX, i32::MIN, i32::MAX, i32::MIN);
    for _ in 0..4000 {
        let (x, y) = source_gathering_drop_position_with_rng(kind, 1000, 1000, &mut rng);
        let (dx, dy) = (i32::from(x) - 1000, i32::from(y) - 1000);
        min_x = min_x.min(dx);
        max_x = max_x.max(dx);
        min_y = min_y.min(dy);
        max_y = max_y.max(dy);
    }
    (min_x, max_x, min_y, max_y)
}

#[test]
fn peel_drop_scatters_within_source_corpse_window() {
    // Arrange
    let kind = SourceGatheringDropKind::Peel;

    // Act
    let observed = spread(kind);

    // Assert
    assert_eq!(observed, (-32, 32, -16, 16));
}

#[test]
fn explore_drop_keeps_wide_source_player_window() {
    // Arrange
    let kind = SourceGatheringDropKind::Explore;

    // Act
    let observed = spread(kind);

    // Assert
    assert_eq!(observed, (-64, 64, -32, 32));
}

#[test]
fn dual_gather_awards_both_normal_and_bonus_items_and_prioritizes_normal_when_bag_full() {
    use std::collections::HashMap;
    use std::path::Path;
    use rand::rngs::mock::StepRng;
    use xlqy3_shared::models::{
        EntityInteraction, EntityState, NpcTemplate, PendingResourceAction, PlayerState,
    };

    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let items = crate::items::ItemCatalogue::load(&data).expect("items");
    let gathering = crate::gathering::SourceGatheringCatalogue::load(&data, &items).expect("gather");
    let mut passability = crate::passability::PassabilityMap::new();
    passability.insert_test_map("杭州城", 128, 128, vec![0; 128 * 128]);

    let tpl_id = "tpl/ore5".to_owned();
    let template = NpcTemplate {
        template_id: tpl_id.clone(),
        name: "五级矿藏".into(),
        interaction: EntityInteraction::Dig,
        source_action: 4,
        life_max: 3,
        fixed_position: true,
        ..Default::default()
    };
    let mut world = crate::world::World::new(
        HashMap::from([(tpl_id.clone(), template)]),
        crate::skills::SkillCatalogue::default(),
        passability,
        crate::mounts::MountCatalogue::default(),
    );
    world.data_mut().items = items;
    world.source_gathering = gathering;
    world.spawn_map("杭州城", &[(tpl_id, 1, 1_000, 1_000)]);
    let npc = world.maps["杭州城"].npcs[0].clone();

    let pending = PendingResourceAction {
        npc_id: npc.id.clone(),
        resource_name: "五级矿藏".into(),
        map_id: "杭州城".into(),
        interaction: EntityInteraction::Dig,
        skill_id: "生活/挖矿".into(),
        target_x: npc.x,
        target_y: npc.y,
        ticks_remaining: 0,
        treasure: false,
    };

    // 1. With bag space available, BOTH primary normal ore (红宝石) and bonus drop (谪仙露)
    //    land directly in player.inventory.bag.
    let mut player = PlayerState {
        name: "矿工甲".into(),
        map: "杭州城".into(),
        x: 1_000,
        y: 1_000,
        entity_state: EntityState::Dig,
        ..Default::default()
    };
    let cat_before = world.source_gathering.clone();
    let mut rng = StepRng::new(0, 0);
    let phase = super::apply_source_gathering_random_phase_with_rng(
        &mut world,
        &mut player,
        &pending,
        0,
        &npc,
        &cat_before,
        &mut rng,
    )
    .expect("dual gather phase");
    assert_eq!(phase.reward.as_ref().map(|r| r.item_name.as_str()), Some("红宝石"));
    assert_eq!(phase.bonus_reward.as_ref().map(|r| r.item_name.as_str()), Some("谪仙露"));
    assert!(phase.primary_in_inventory);
    assert!(phase.bonus_in_inventory);
    let bag_names: Vec<&str> = player
        .inventory
        .bag
        .iter()
        .flatten()
        .map(|it| it.name.as_str())
        .collect();
    assert!(bag_names.contains(&"红宝石"), "normal ore missing: {bag_names:?}");
    assert!(bag_names.contains(&"谪仙露"), "bonus item missing: {bag_names:?}");

    // 2. When bag has ONLY 1 free slot left, primary normal ore (蓝宝石) gets the bag slot
    //    and bonus quest item (断龙石) gracefully drops on the floor instead of failing.
    let filler = world.data.items.new_slot("铁矿石", 10_000).unwrap();
    for slot in &mut player.inventory.bag {
        *slot = Some(filler.clone());
    }
    player.inventory.bag[0] = None;
    let npc2 = world.maps["杭州城"].npcs[0].clone();
    let cat_before = world.source_gathering.clone();
    let phase2 = super::apply_source_gathering_random_phase_with_rng(
        &mut world,
        &mut player,
        &pending,
        0,
        &npc2,
        &cat_before,
        &mut rng,
    )
    .expect("bag-almost-full dual gather phase");
    assert_eq!(phase2.reward.as_ref().map(|r| r.item_name.as_str()), Some("蓝宝石"));
    assert_eq!(phase2.bonus_reward.as_ref().map(|r| r.item_name.as_str()), Some("断龙石"));
    assert!(phase2.primary_in_inventory);
    assert!(!phase2.bonus_in_inventory);
    assert_eq!(
        player.inventory.bag[0].as_ref().map(|it| it.name.as_str()),
        Some("蓝宝石")
    );
    assert_eq!(phase2.floor_drops.len(), 1);
    let floor_item = &world.maps["杭州城"].floor_items[0].item;
    assert_eq!(floor_item.name, "断龙石");
}
