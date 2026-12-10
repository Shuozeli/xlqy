//! Pet/mount progression in the player save: item 灵泉 expiry/资质/阶 and
//! the daily trial runs round-trip; out-of-range values fail closed; a
//! retired 灵泉值 pool migrates to a 7-day buff.
#![cfg(test)]

use super::*;
use xlqy3_shared::models::ItemSlot;
use xlqy3_shared::pet_mount::{Trial, TrialProgress};

fn character() -> PlayerState {
    let mut player = PlayerState {
        name: "灵兽主人".into(),
        ..Default::default()
    };
    player.inventory.equip[8] = Some(ItemSlot {
        source_instance_id: 3,
        name: "灵风".into(),
        quantity: 1,
        kind: 7,
        mount_tier: 7,
        ..ItemSlot::default()
    });
    player.inventory.equip[9] = Some(ItemSlot {
        source_instance_id: 4,
        name: "雪刃虎".into(),
        quantity: 1,
        kind: 8,
        pet_level: 30,
        pet_life: 500,
        pet_spring_expires_day: 20_783,
        pet_aptitude: 6,
        ..ItemSlot::default()
    });
    player.trials.record_run(Trial::WindTerrace, 20_776);
    player
}

#[test]
fn pet_and_mount_progression_survives_a_save_round_trip() {
    // Arrange
    let player = character();
    let encoded = encode_player(&player).unwrap();

    // Act
    let (loaded, migrated) = decode_player(&encoded).unwrap();

    // Assert
    assert!(!migrated);
    assert_eq!(loaded.inventory.equip[8], player.inventory.equip[8]);
    assert_eq!(loaded.inventory.equip[9], player.inventory.equip[9]);
    assert_eq!(loaded.trials.runs_on(Trial::WindTerrace, 20_776), 1);
}

#[test]
fn a_save_without_the_new_fields_loads_with_none() {
    // Arrange
    let player = PlayerState {
        name: "旧存档".into(),
        ..Default::default()
    };
    let encoded = encode_player(&player).unwrap();

    // Act
    let (loaded, _) = decode_player(&encoded).unwrap();

    // Assert
    assert!(!encoded.contains("\"trials\""));
    assert!(!encoded.contains("pet_spring"));
    assert_eq!(loaded.trials, TrialProgress::default());
}

#[test]
fn an_out_of_range_aptitude_fails_closed() {
    // Arrange
    let mut value: serde_json::Value =
        serde_json::from_str(&encode_player(&character()).unwrap()).unwrap();
    value["player"]["inventory"]["equip"][9]["pet_aptitude"] = serde_json::json!(11);

    // Act
    let result = decode_player(&serde_json::to_string(&value).unwrap());

    // Assert
    assert!(result.is_err());
}

#[test]
fn an_unknown_trial_progress_version_fails_closed() {
    // Arrange
    let mut value: serde_json::Value =
        serde_json::from_str(&encode_player(&character()).unwrap()).unwrap();
    value["player"]["trials"]["schema_version"] = serde_json::json!(2);

    // Act
    let result = decode_player(&serde_json::to_string(&value).unwrap());

    // Assert
    assert!(result.is_err());
}

#[test]
fn an_invalid_value_is_never_written() {
    // Arrange
    let mut player = character();
    player.inventory.equip[8].as_mut().unwrap().mount_tier = 12;

    // Act
    let result = encode_player(&player);

    // Assert
    assert!(result.is_err());
}

#[test]
fn a_retired_spring_pool_loads_as_a_seven_day_buff() {
    // Arrange
    let mut value: serde_json::Value =
        serde_json::from_str(&encode_player(&character()).unwrap()).unwrap();
    let pet = &mut value["player"]["inventory"]["equip"][9];
    pet["pet_spring"] = serde_json::json!(1_200);
    pet.as_object_mut()
        .unwrap()
        .remove("pet_spring_expires_day");
    let today = crate::inventory::source_local_day();

    // Act
    let (loaded, migrated) = decode_player(&serde_json::to_string(&value).unwrap()).unwrap();

    // Assert
    assert!(migrated);
    let pet = loaded.inventory.equip[9].as_ref().unwrap();
    assert_eq!((pet.pet_spring, pet.pet_spring_expires_day), (0, today + 7));
    assert!(!encode_player(&loaded).unwrap().contains("\"pet_spring\""));
}
