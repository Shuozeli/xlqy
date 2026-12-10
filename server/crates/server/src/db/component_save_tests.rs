//! The character save split into `kit-save` components.
#![cfg(test)]

use super::component_save::{decode_to_flat, encode};
use super::{decode_player, encode_player, PLAYER_SAVE_FORMAT, PLAYER_SAVE_VERSION};
use serde_json::{json, Value};
use xlqy3_shared::models::PlayerState;

/// The fully populated golden save from `xlqy3-shared` (every top-level field
/// set to a distinct value), as the flat `player` object.
fn populated_player() -> Value {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../shared/tests/fixtures/player_save_populated.json"
    );
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

fn components_of(save: &str) -> Value {
    serde_json::from_str::<Value>(save).unwrap()["components"].clone()
}

#[test]
fn every_field_of_the_populated_save_survives_split_and_join() {
    // Arrange
    let player = populated_player();
    let save = encode(PLAYER_SAVE_FORMAT, player.clone(), 9).unwrap();

    // Act
    let (envelope, upgraded) = decode_to_flat(
        serde_json::from_str(&save).unwrap(),
        PLAYER_SAVE_FORMAT,
        PLAYER_SAVE_VERSION,
    )
    .unwrap();

    // Assert
    assert_eq!(envelope["player"], player);
    assert_eq!(envelope["version"], json!(PLAYER_SAVE_VERSION));
    assert_eq!(envelope["saved_at_unix_ms"], json!(9));
    assert!(!upgraded);
}

#[test]
fn each_domain_lands_in_its_own_component_at_version_one() {
    // Arrange
    let player = populated_player();

    // Act
    let components = components_of(&encode(PLAYER_SAVE_FORMAT, player, 1).unwrap());

    // Assert
    let mut keys: Vec<_> = components.as_object().unwrap().keys().cloned().collect();
    keys.sort();
    // `equipment_progress` and the 试炼 half of `dungeons` are omitted while
    // they are at their defaults, exactly as in the flat save.
    assert_eq!(
        keys,
        [
            "afk",
            "assistant",
            "character",
            "dungeons",
            "event_log",
            "goals",
            "inventory",
            "mailbox",
            "quests",
            "skills",
            "welfare",
        ]
    );
    assert_eq!(components["quests"]["v"], json!(1));
    assert_eq!(
        components["quests"]["data"]["task_log"],
        json!(["task_log_1", "task_log_2"])
    );
    assert_eq!(
        components["character"]["data"]["gold"],
        json!(9007199254740993u64)
    );
    assert!(components["character"]["data"].get("inventory").is_none());
}

#[test]
fn a_component_save_loads_without_being_rewritten() {
    // Arrange
    let saved = encode_player(&PlayerState {
        name: "组件存档".into(),
        ..PlayerState::default()
    })
    .unwrap();

    // Act
    let (loaded, rewrite) = decode_player(&saved).unwrap();

    // Assert
    assert_eq!(loaded.name, "组件存档");
    assert!(!rewrite);
}

#[test]
fn a_flat_version_twelve_save_loads_and_is_marked_for_rewrite() {
    // Arrange
    let flat = super::flat_save(&PlayerState {
        name: "旧存档".into(),
        ..PlayerState::default()
    });
    assert_eq!(flat["version"], json!(12));

    // Act
    let (loaded, rewrite) = decode_player(&flat.to_string()).unwrap();

    // Assert
    assert_eq!(loaded.name, "旧存档");
    assert!(rewrite, "a flat save is written back as components");
    assert!(kit_save::is_component_save(
        &serde_json::from_str(&encode_player(&loaded).unwrap()).unwrap()
    ));
}

#[test]
fn a_field_in_the_wrong_component_fails_closed() {
    // Arrange
    let mut save: Value =
        serde_json::from_str(&encode_player(&PlayerState::default()).unwrap()).unwrap();
    let afk = save["components"]["afk"]["data"]["afk"].clone();
    save["components"]["character"]["data"]["afk"] = afk;
    save["components"].as_object_mut().unwrap().remove("afk");

    // Act
    let error = decode_player(&save.to_string()).unwrap_err();

    // Assert
    assert!(
        format!("{error:#}").contains("belongs to 'afk'"),
        "{error:#}"
    );
}

#[test]
fn an_unknown_component_fails_closed() {
    // Arrange
    let mut save: Value =
        serde_json::from_str(&encode_player(&PlayerState::default()).unwrap()).unwrap();
    save["components"]["pets"] = json!({ "v": 1, "data": {} });

    // Act
    let error = decode_player(&save.to_string()).unwrap_err();

    // Assert
    assert!(
        format!("{error:#}").contains("unknown components: pets"),
        "{error:#}"
    );
}

#[test]
fn a_component_from_a_newer_server_fails_closed() {
    // Arrange
    let mut save: Value =
        serde_json::from_str(&encode_player(&PlayerState::default()).unwrap()).unwrap();
    save["components"]["mailbox"]["v"] = json!(2);

    // Act
    let error = decode_player(&save.to_string()).unwrap_err();

    // Assert
    assert!(
        format!("{error:#}").contains("'mailbox' has version 2"),
        "{error:#}"
    );
}
