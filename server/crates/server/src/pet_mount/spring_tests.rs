//! 宠物灵泉回血 as a timed buff: flat heals that consume nothing, clamping,
//! no revival, expiry, and exchanges that extend it up to the cap.
#![cfg(test)]

use xlqy3_shared::models::{ItemSlot, PlayerState};

use super::spring::{
    date_text, due, exchange, expire, expiry_message, heal, pet_life_max, tick_player,
};
use super::{test_items, test_rules_shared, PET_SLOT};

const DAY: i32 = 20_776;

/// A pet whose 灵泉 lasts through `expires_day` (0 = none).
fn pet(life: i32, expires_day: i32) -> ItemSlot {
    let mut pet = test_items().new_slot("雪刃虎", 1).expect("pet");
    pet.pet_level = 30;
    pet.pet_life = life;
    pet.pet_spring_expires_day = expires_day;
    pet
}

fn owner(life: i32, expires_day: i32) -> PlayerState {
    let mut player = PlayerState::default();
    player.inventory.equip[PET_SLOT] = Some(pet(life, expires_day));
    player.clocks.online_time_secs = 10;
    player
}

fn equipped(player: &PlayerState) -> &ItemSlot {
    player.inventory.equip[PET_SLOT].as_ref().unwrap()
}

#[test]
fn a_heal_restores_a_flat_five_hundred_life_and_consumes_nothing() {
    // Arrange
    let rules = &test_rules_shared().spring;
    let mut pet = pet(100, DAY + 3);

    // Act
    let healed = heal(&mut pet, 10_000, rules, DAY);

    // Assert
    assert!(healed);
    assert_eq!(pet.pet_life, 600);
    assert_eq!(pet.pet_spring_expires_day, DAY + 3);
}

#[test]
fn a_heal_is_clamped_to_maximum_life() {
    // Arrange
    let rules = &test_rules_shared().spring;
    let mut pet = pet(9_800, DAY);

    // Act
    let healed = heal(&mut pet, 10_000, rules, DAY);

    // Assert
    assert!(healed);
    assert_eq!(pet.pet_life, 10_000);
}

#[test]
fn a_full_pet_does_not_heal() {
    // Arrange
    let rules = &test_rules_shared().spring;
    let mut pet = pet(10_000, DAY);

    // Act
    let healed = heal(&mut pet, 10_000, rules, DAY);

    // Assert
    assert!(!healed);
}

#[test]
fn a_dead_pet_is_never_revived() {
    // Arrange
    let rules = &test_rules_shared().spring;
    let mut pet = pet(0, DAY + 7);

    // Act
    let healed = heal(&mut pet, 10_000, rules, DAY);

    // Assert
    assert!(!healed);
    assert_eq!(pet.pet_life, 0);
}

#[test]
fn without_a_buff_nothing_heals() {
    // Arrange
    let rules = &test_rules_shared().spring;
    let mut pet = pet(100, 0);

    // Act
    let healed = heal(&mut pet, 10_000, rules, DAY);

    // Assert
    assert!(!healed);
    assert_eq!(pet.pet_life, 100);
}

#[test]
fn the_buff_heals_through_its_expiry_day_and_not_after() {
    // Arrange
    let rules = &test_rules_shared().spring;
    let mut last_day = pet(100, DAY);
    let mut next_day = pet(100, DAY);

    // Act
    let healed = [
        heal(&mut last_day, 10_000, rules, DAY),
        heal(&mut next_day, 10_000, rules, DAY + 1),
    ];

    // Assert
    assert_eq!(healed, [true, false]);
    assert_eq!((last_day.pet_life, next_day.pet_life), (600, 100));
}

#[test]
fn heals_happen_every_fifth_second_only() {
    // Arrange
    let rules = &test_rules_shared().spring;

    // Act
    let ticks: Vec<i32> = (1..=15).filter(|second| due(*second, rules)).collect();

    // Assert
    assert_eq!(ticks, [5, 10, 15]);
}

#[test]
fn the_equipped_pet_heals_against_its_live_maximum_life() {
    // Arrange
    let rules = &test_rules_shared().spring;
    let mut player = owner(10, DAY + 7);
    let life_max = pet_life_max(equipped(&player), test_items()).unwrap();

    // Act
    let healed = tick_player(&mut player, test_items(), rules, DAY);

    // Assert
    assert!(healed);
    assert_eq!(equipped(&player).pet_life, (10 + 500).min(life_max));
    assert_eq!(equipped(&player).pet_spring_expires_day, DAY + 7);
}

#[test]
fn a_bag_pet_does_not_heal() {
    // Arrange
    let rules = &test_rules_shared().spring;
    let mut player = PlayerState {
        clocks: xlqy3_shared::models::PlayerClocks {
            online_time_secs: 10,
            ..Default::default()
        },
        ..PlayerState::default()
    };
    player.inventory.bag[0] = Some(pet(10, DAY + 7));

    // Act
    let healed = tick_player(&mut player, test_items(), rules, DAY);

    // Assert
    assert!(!healed);
    assert_eq!(player.inventory.bag[0].as_ref().unwrap().pet_life, 10);
}

#[test]
fn off_tick_seconds_do_not_heal() {
    // Arrange
    let rules = &test_rules_shared().spring;
    let mut player = owner(10, DAY + 7);
    player.clocks.online_time_secs = 11;

    // Act
    let healed = tick_player(&mut player, test_items(), rules, DAY);

    // Assert
    assert!(!healed);
}

#[test]
fn an_expired_buff_is_cleared_and_logged() {
    // Arrange
    let mut player = owner(10, DAY - 1);
    player.inventory.bag[0] = Some(pet(10, DAY));

    // Act
    let expired = expire(&mut player, DAY);

    // Assert
    assert_eq!(expired, ["雪刃虎"]);
    assert_eq!(equipped(&player).pet_spring_expires_day, 0);
    assert_eq!(
        player.inventory.bag[0]
            .as_ref()
            .unwrap()
            .pet_spring_expires_day,
        DAY
    );
    let entry = player.event_log.entries().last().expect("logged");
    assert_eq!(entry.subject, "雪刃虎");
    assert_eq!(entry.counterpart, "灵泉回血");
    assert_eq!(expiry_message("雪刃虎"), "雪刃虎的灵泉回血已到期");
}

fn with_item(mut player: PlayerState, name: &str, count: u16) -> PlayerState {
    player.inventory.bag[0] = Some(test_items().new_slot(name, count).expect("item"));
    player
}

#[test]
fn spring_dew_adds_seven_days_from_today() {
    // Arrange
    let rules = &test_rules_shared().spring;
    let mut player = with_item(owner(10, 0), "灵泉露", 2);

    // Act
    let done = exchange(&mut player, rules, "dew", DAY).expect("exchanged");

    // Assert
    assert_eq!((done.days, done.expires_day), (7, DAY + 7));
    assert_eq!(equipped(&player).pet_spring_expires_day, DAY + 7);
    assert_eq!(player.inventory.bag[0].as_ref().unwrap().quantity, 1);
    let grant = player.welfare.pending_grants.last().unwrap();
    assert_eq!(grant.source, "pet_spring_exchange:dew");
    assert_eq!(grant.items, [("灵泉露".to_owned(), 1)]);
}

#[test]
fn an_expired_buff_extends_from_today() {
    // Arrange
    let rules = &test_rules_shared().spring;
    let mut player = with_item(owner(10, DAY - 3), "灵泉露", 1);

    // Act
    let done = exchange(&mut player, rules, "dew", DAY).expect("exchanged");

    // Assert
    assert_eq!(done.expires_day, DAY + 7);
}

#[test]
fn numen_exchanges_twenty_thousand_for_seven_days_stacking_on_the_expiry() {
    // Arrange
    let rules = &test_rules_shared().spring;
    let mut player = owner(10, DAY + 2);
    player.progress.numen = 25_000;

    // Act
    let done = exchange(&mut player, rules, "numen", DAY).expect("exchanged");

    // Assert
    assert_eq!(done.expires_day, DAY + 9);
    assert_eq!(player.progress.numen, 5_000);
    assert_eq!(player.welfare.pending_grants.last().unwrap().numen, -20_000);
}

#[test]
fn five_xianlv_knots_exchange_for_seven_days() {
    // Arrange
    let rules = &test_rules_shared().spring;
    let mut player = with_item(owner(10, 0), "仙侣结", 5);

    // Act
    let done = exchange(&mut player, rules, "knot", DAY).expect("exchanged");

    // Assert
    assert_eq!(done.expires_day, DAY + 7);
    assert!(player.inventory.bag[0].is_none());
}

#[test]
fn an_exchange_past_fourteen_days_is_refused_without_spending() {
    // Arrange
    let rules = &test_rules_shared().spring;
    let mut player = with_item(owner(10, DAY + 8), "灵泉露", 1);
    let before = player.clone();

    // Act
    let result = exchange(&mut player, rules, "dew", DAY);

    // Assert
    assert!(result.is_err());
    assert_eq!(player.inventory.bag, before.inventory.bag);
    assert_eq!(player.inventory.equip, before.inventory.equip);
    assert!(player.welfare.pending_grants.is_empty());
}

#[test]
fn an_exchange_up_to_exactly_fourteen_days_is_allowed() {
    // Arrange
    let rules = &test_rules_shared().spring;
    let mut player = with_item(owner(10, DAY + 7), "灵泉露", 1);

    // Act
    let done = exchange(&mut player, rules, "dew", DAY).expect("exchanged");

    // Assert
    assert_eq!(done.expires_day, DAY + rules.max_days);
}

#[test]
fn an_exchange_without_the_material_or_a_pet_is_refused() {
    // Arrange
    let rules = &test_rules_shared().spring;
    let mut no_material = owner(10, 0);
    let mut no_pet = with_item(PlayerState::default(), "灵泉露", 1);

    // Act
    let short = exchange(&mut no_material, rules, "dew", DAY);
    let petless = exchange(&mut no_pet, rules, "dew", DAY);

    // Assert
    assert_eq!(short, Err("灵泉露不足1个".into()));
    assert_eq!(petless, Err("请先装备要注入灵泉的宠物".into()));
    assert!(no_pet.inventory.bag[0].is_some());
}

#[test]
fn spring_stays_on_the_pet_it_was_given_to() {
    // Arrange
    let rules = &test_rules_shared().spring;
    let mut player = with_item(owner(10, 0), "灵泉露", 1);
    exchange(&mut player, rules, "dew", DAY).expect("exchanged");

    // Act: swap the pet into the bag and equip a fresh one.
    let first = player.inventory.equip[PET_SLOT].take();
    player.inventory.bag[1] = first;
    player.inventory.equip[PET_SLOT] = Some(pet(10, 0));

    // Assert
    assert_eq!(
        player.inventory.bag[1]
            .as_ref()
            .unwrap()
            .pet_spring_expires_day,
        DAY + 7
    );
    assert_eq!(equipped(&player).pet_spring_expires_day, 0);
}

#[test]
fn dates_use_the_source_m_date_wording_without_zero_padding() {
    // Arrange
    let days = [20_783, 20_458];

    // Act
    let texts = days.map(date_text);

    // Assert
    assert_eq!(texts, ["2026-11-26", "2026-1-5"]);
}
