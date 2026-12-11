#![cfg(test)]
//! `use_item` with the level-scaled restore floor (docs/potion-scaling-design.md):
//! heal = max(flat, floor(pct × current max)), fed into the unchanged source
//! timed model (`food_total` banks, `food_per_second` is overwritten).

use std::path::Path;
use std::sync::OnceLock;

use xlqy3_shared::models::{ItemContainer, PlayerState};

use super::use_item;
use crate::items::ItemCatalogue;
use crate::skills::SkillCatalogue;

fn catalogue() -> &'static ItemCatalogue {
    static ITEMS: OnceLock<ItemCatalogue> = OnceLock::new();
    ITEMS.get_or_init(|| {
        ItemCatalogue::load(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data"))
            .expect("source items")
    })
}

/// A level-90 道 life pool from the design table, with the bag preloaded.
fn player(life_max: i32, bag: &[&str]) -> PlayerState {
    let mut player = PlayerState {
        progress: xlqy3_shared::models::PlayerProgress {
            level: 100,
            ..Default::default()
        },
        pools: xlqy3_shared::models::PlayerPools {
            life: 1,
            thew: 1,
            mana: 1,
            ..Default::default()
        },
        derived: xlqy3_shared::models::DerivedStats {
            life_max: life_max,
            thew_max: 6_488,
            mana_max: 7_717,
            ..Default::default()
        },
        ..PlayerState::default()
    };
    for (slot, name) in bag.iter().enumerate() {
        player.inventory.bag[slot] = Some(catalogue().new_slot(name, 5).unwrap());
    }
    player
}

fn use_bag(player: &mut PlayerState, slot: u8) -> [i32; 3] {
    let outcome = use_item(player, catalogue(), ItemContainer::Bag, slot, 20_000)
        .expect("potion use accepted");
    outcome.resources_pending
}

fn tick(player: &mut PlayerState) {
    crate::effects::tick_player_effects_with_item_catalogue(
        player,
        &SkillCatalogue::default(),
        catalogue(),
        1,
    );
}

#[test]
fn low_level_pool_restores_the_flat_amount() {
    // Arrange: L10 道 life 685 is below the 1500 breakpoint of 金创药.
    let mut player = player(685, &["金创药"]);
    // Act
    let pending = use_bag(&mut player, 0);
    // Assert
    assert_eq!(pending, [60, 0, 0]);
    assert_eq!(player.effects.food_total, [60, 0, 0]);
    assert_eq!(player.effects.food_per_second, [12, 0, 0]);
}

#[test]
fn high_level_pool_restores_the_percentage() {
    // Arrange: L90 道 life 8616 × 4% = 344.
    let mut player = player(8_616, &["金创药"]);
    // Act
    let pending = use_bag(&mut player, 0);
    // Assert
    assert_eq!(pending, [344, 0, 0]);
    assert_eq!(player.effects.food_total, [344, 0, 0]);
    assert_eq!(player.effects.food_per_second, [68, 0, 0]);
}

#[test]
fn timed_potion_drains_its_rate_each_second() {
    // Arrange
    let mut player = player(8_616, &["金创药"]);
    use_bag(&mut player, 0);
    // Act
    tick(&mut player);
    // Assert
    assert_eq!(player.pools.life, 1 + 68);
    assert_eq!(player.effects.food_total[0], 344 - 68);
}

#[test]
fn instant_pill_restores_the_whole_amount_on_the_next_tick() {
    // Arrange: 坤灵丹 (时间 1) at the same pool.
    let mut player = player(8_616, &["坤灵丹"]);
    use_bag(&mut player, 0);
    // Act
    tick(&mut player);
    // Assert
    assert_eq!(player.pools.life, 1 + 344);
    assert_eq!(player.effects.food_total[0], 0);
}

#[test]
fn latest_potion_overwrites_the_rate_and_banks_the_total() {
    // Arrange: 玉珍散 (tier 5, 7% → 603, 120/s) then 金创药 (344, 68/s).
    let mut player = player(8_616, &["玉珍散", "金创药"]);
    use_bag(&mut player, 0);
    player.effects.item_use_cooldown = 0;
    // Act
    use_bag(&mut player, 1);
    // Assert
    assert_eq!(player.effects.food_per_second, [68, 0, 0]);
    assert_eq!(player.effects.food_total, [603 + 344, 0, 0]);
}

#[test]
fn spamming_banks_pending_without_raising_the_per_tick_gain() {
    // Arrange
    let mut player = player(8_616, &["金创药"]);
    use_bag(&mut player, 0);
    player.effects.item_use_cooldown = 0;
    use_bag(&mut player, 0);
    // Act
    tick(&mut player);
    // Assert
    assert_eq!(player.pools.life, 1 + 68);
    assert_eq!(player.effects.food_total[0], 2 * 344 - 68);
}

#[test]
fn cash_potion_keeps_its_flat_amount_at_any_pool() {
    // Arrange
    let mut player = player(1_000_000, &["长白参王"]);
    // Act
    let pending = use_bag(&mut player, 0);
    // Assert
    assert_eq!(pending, [5_000, 0, 0]);
}

#[test]
fn each_resource_scales_from_its_own_maximum() {
    // Arrange: 二锅头 restores mana only; 7717 × 4% = 308.
    let mut player = player(8_616, &["二锅头"]);
    // Act
    let pending = use_bag(&mut player, 0);
    // Assert
    assert_eq!(pending, [0, 0, 308]);
    assert_eq!(player.effects.food_per_second, [0, 0, 61]);
}

#[test]
fn quick_bar_use_goes_through_the_same_scaling() {
    // Arrange
    let mut player = player(8_616, &[]);
    player.inventory.quick[0] = Some(catalogue().new_slot("金创药", 1).unwrap());
    // Act
    let outcome = use_item(&mut player, catalogue(), ItemContainer::Quick, 0, 20_000)
        .expect("quick-bar use accepted");
    // Assert
    assert_eq!(outcome.resources_pending, [344, 0, 0]);
}
