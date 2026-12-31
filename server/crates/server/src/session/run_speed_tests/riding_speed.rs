//! A rider keeps the speed of its mount when its values are worked out again
//! (player report 2026-12-28: slow for good after a monster's hit, until
//! getting off the mount and on again).

use super::*;
use crate::combat::{apply_source_armour_wear, apply_source_weapon_wear};
use crate::effects::{tick_player_effects_with_item_catalogue, TIMER_TURN_ATTACK_WU};

const NOW_MS: u64 = 1_000_000_000;
const DAY_MS: u64 = 86_400_000;

type Event = fn(&World, &mut PlayerState);

fn enchant(player: &mut PlayerState, left_ms: u64) {
    let helmet = player.inventory.equip[0].as_mut().expect("helmet");
    helmet.v3_enchant_id = "breaker".into();
    helmet.v3_enchant_value = 1;
    helmet.v3_enchant_expires_ms = NOW_MS + left_ms;
    helmet.v3_enchant_remaining_secs = left_ms / 1_000;
}

fn minute_passes(world: &World, player: &mut PlayerState) {
    let then = NOW_MS + 60_000;
    assert!(crate::v3_service::refresh_enchants(player, &world.data.items, then));
}

fn enchantment_counts_down(world: &World, player: &mut PlayerState) {
    enchant(player, DAY_MS);
    minute_passes(world, player);
}

fn enchantment_ends(world: &World, player: &mut PlayerState) {
    enchant(player, 30_000);
    minute_passes(world, player);
}

/// One more hit breaks the piece in this slot.
fn worn_out(player: &mut PlayerState, slot: usize) {
    let piece = player.inventory.equip[slot].as_mut().expect("piece");
    piece.wear = 1;
    piece.hurt = 1_000_000;
}

fn armour_breaks(world: &World, player: &mut PlayerState) {
    worn_out(player, 0);
    let outcome = apply_source_armour_wear(player, &world.data.items, 100, false);
    assert!(outcome.broke);
}

fn weapon_breaks(world: &World, player: &mut PlayerState) {
    worn_out(player, 7);
    let outcome = apply_source_weapon_wear(player, &world.data.items, 100);
    assert!(outcome.broke);
}

fn elements_turn(world: &World, player: &mut PlayerState) {
    player.effects.timers[TIMER_TURN_ATTACK_WU] = 3;
    let data = &world.data;
    tick_player_effects_with_item_catalogue(player, &data.skills, &data.items, 1);
    assert!(player.source_turned_wu_relation[0]);
}

fn double_attack_ends(world: &World, player: &mut PlayerState) {
    let today = crate::inventory::source_local_day();
    crate::equipment::recalculate_player(player, &world.data.items, today);
}

#[test]
fn a_rider_is_as_fast_as_after_getting_off_and_on_again() {
    let cases: [(&str, Event); 6] = [
        ("an enchantment counts down", enchantment_counts_down),
        ("an enchantment ends", enchantment_ends),
        ("a hit breaks a piece of armour", armour_breaks),
        ("the weapon breaks", weapon_breaks),
        ("the elements are turned", elements_turn),
        ("a doubled value ends", double_attack_ends),
    ];
    let mut slower = Vec::new();
    for (what, event) in cases {
        // Arrange
        let world = starter_world();
        let mut player = new_starter(&world, true);
        for (slot, name) in [(0, "屠神战盔"), (7, "泣鬼封魔刀")] {
            player.inventory.equip[slot] = world.data.items.new_slot(name, 1).ok();
        }

        // Act
        event(&world, &mut player);
        let mut mounted_again = player.clone();
        world.data.mounts.synchronize_player(&mut mounted_again);

        // Assert
        assert!(player.is_mounted() && mounted_again.is_mounted(), "{what}");
        assert!(mounted_again.speed > 4, "{what}");
        if player.speed != mounted_again.speed {
            slower.push(format!("{what}: {} not {}", player.speed, mounted_again.speed));
        }
    }
    assert!(slower.is_empty(), "{slower:#?}");
}

#[test]
fn a_wrong_speed_lasts_no_longer_than_a_second() {
    // Arrange
    let world = starter_world();
    let mut player = new_starter(&world, true);
    let right = player.speed;
    let untouched = world.data.mounts.correct_speed(&mut player);
    player.speed = 4;

    // Act
    let corrected = world.data.mounts.correct_speed(&mut player);

    // Assert
    assert!(!untouched && corrected);
    assert_eq!(player.speed, right);
    assert!(right > 4);
}
