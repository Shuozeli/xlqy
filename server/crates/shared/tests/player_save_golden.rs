//! The character save's JSON shape is a durable contract. These golden files
//! were written by the code before `PlayerState` was split into components
//! (K0, docs/design/gameplay-kit.md); every later regrouping must decode them
//! and encode them back to the same JSON value, key for key.

use xlqy3_shared::models::PlayerState;

fn round_trip(fixture: &str) {
    // Arrange
    let path = format!("{}/tests/fixtures/{fixture}", env!("CARGO_MANIFEST_DIR"));
    let text = std::fs::read_to_string(&path).expect("read golden save");
    let expected: serde_json::Value = serde_json::from_str(&text).expect("parse golden save");

    // Act
    let player: PlayerState = serde_json::from_value(expected.clone()).expect("decode golden save");
    let encoded = serde_json::to_value(&player).expect("encode player");

    // Assert
    assert_eq!(encoded, expected, "{fixture} changed shape");
}

#[test]
fn default_player_save_keeps_its_json_shape() {
    round_trip("player_save_default.json");
}

#[test]
fn populated_player_save_keeps_its_json_shape() {
    round_trip("player_save_populated.json");
}

#[test]
#[ignore = "writes the golden file from the current code; run only when the save format changes on purpose"]
fn write_default_player_save_fixture() {
    let path = format!(
        "{}/tests/fixtures/player_save_default.json",
        env!("CARGO_MANIFEST_DIR")
    );
    let json = serde_json::to_string_pretty(&PlayerState::default()).unwrap();
    std::fs::write(path, json + "\n").unwrap();
}
