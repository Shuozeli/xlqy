use super::*;
use serde::Deserialize;

const FORMAT: &str = "demo-character";

/// Version 2 renamed `coins` to `gold`.
#[derive(Debug, PartialEq, Serialize, Deserialize)]
struct Wallet {
    gold: u64,
}

impl Component for Wallet {
    const KEY: &'static str = "wallet";
    const VERSION: u32 = 2;
    fn upgrade(from: u32, data: &mut Value) -> Result<(), String> {
        match from {
            1 => {
                let object = data.as_object_mut().ok_or("not an object")?;
                let coins = object.remove("coins").ok_or("no coins")?;
                object.insert("gold".into(), coins);
                Ok(())
            }
            _ => Err(format!("no upgrade from version {from}")),
        }
    }
}

#[derive(Debug, PartialEq, Serialize, Deserialize)]
struct Bag {
    slots: Vec<String>,
}

impl Component for Bag {
    const KEY: &'static str = "bag";
    const VERSION: u32 = 1;
}

fn save_with(components: Value) -> String {
    serde_json::json!({
        "format": FORMAT, "envelope": 1, "saved_at_unix_ms": 7, "components": components
    })
    .to_string()
}

#[test]
fn components_round_trip_at_their_current_versions() {
    // Arrange
    let mut writer = SaveWriter::new(FORMAT);
    writer.put(&Wallet { gold: 10 }).unwrap();
    writer
        .put(&Bag {
            slots: vec!["剑".into()],
        })
        .unwrap();
    let json = writer.finish(42);

    // Act
    let mut reader = SaveReader::parse(&json, FORMAT).unwrap();
    let wallet: Wallet = reader.take().unwrap();
    let bag: Bag = reader.take().unwrap();
    let upgraded = reader.finish().unwrap();

    // Assert
    assert_eq!(wallet, Wallet { gold: 10 });
    assert_eq!(
        bag,
        Bag {
            slots: vec!["剑".into()]
        }
    );
    assert!(upgraded.is_empty());
}

#[test]
fn an_older_component_is_upgraded_and_reported() {
    // Arrange
    let json = save_with(serde_json::json!({ "wallet": { "v": 1, "data": { "coins": 5 } } }));
    let mut reader = SaveReader::parse(&json, FORMAT).unwrap();

    // Act
    let wallet: Wallet = reader.take().unwrap();
    let upgraded = reader.finish().unwrap();

    // Assert
    assert_eq!(wallet, Wallet { gold: 5 });
    assert_eq!(upgraded.into_iter().collect::<Vec<_>>(), ["wallet"]);
}

#[test]
fn a_component_from_a_newer_server_is_refused() {
    // Arrange
    let json = save_with(serde_json::json!({ "wallet": { "v": 3, "data": { "gold": 5 } } }));
    let mut reader = SaveReader::parse(&json, FORMAT).unwrap();

    // Act
    let error = reader.take::<Wallet>().unwrap_err();

    // Assert
    assert_eq!(
        error,
        SaveError::UnsupportedVersion {
            key: "wallet".into(),
            found: 3,
            current: 2
        }
    );
}

#[test]
fn a_missing_required_component_is_refused() {
    // Arrange
    let json = save_with(serde_json::json!({}));
    let mut reader = SaveReader::parse(&json, FORMAT).unwrap();

    // Act
    let error = reader.take::<Bag>().unwrap_err();

    // Assert
    assert_eq!(error, SaveError::Missing("bag".into()));
}

#[test]
fn an_unknown_component_fails_the_whole_save() {
    // Arrange
    let json = save_with(serde_json::json!({
        "bag": { "v": 1, "data": { "slots": [] } },
        "pets": { "v": 1, "data": {} }
    }));
    let mut reader = SaveReader::parse(&json, FORMAT).unwrap();
    let _bag: Bag = reader.take().unwrap();

    // Act
    let error = reader.finish().unwrap_err();

    // Assert
    assert_eq!(error, SaveError::Unread(vec!["pets".into()]));
}

#[test]
fn a_retired_component_is_dropped_and_reported() {
    // Arrange
    let json = save_with(serde_json::json!({ "pets": { "v": 1, "data": {} } }));
    let mut reader = SaveReader::parse(&json, FORMAT).unwrap();

    // Act
    reader.retire("pets");
    let upgraded = reader.finish().unwrap();

    // Assert
    assert_eq!(upgraded.into_iter().collect::<Vec<_>>(), ["pets"]);
}

#[test]
fn a_save_of_another_format_is_refused() {
    // Arrange
    let json = SaveWriter::new("other-game").finish(1);

    // Act
    let error = SaveReader::parse(&json, FORMAT).unwrap_err();

    // Assert
    assert_eq!(
        error,
        SaveError::WrongFormat {
            expected: FORMAT.into(),
            found: "other-game".into()
        }
    );
}

#[test]
fn an_unknown_envelope_version_is_refused() {
    // Arrange
    let json = serde_json::json!({
        "format": FORMAT, "envelope": 2, "saved_at_unix_ms": 1, "components": {}
    })
    .to_string();

    // Act
    let error = SaveReader::parse(&json, FORMAT).unwrap_err();

    // Assert
    assert_eq!(error, SaveError::UnknownEnvelope(2));
}

#[test]
fn data_that_does_not_fit_the_type_is_refused() {
    // Arrange
    let json = save_with(serde_json::json!({ "bag": { "v": 1, "data": { "slots": 3 } } }));
    let mut reader = SaveReader::parse(&json, FORMAT).unwrap();

    // Act
    let error = reader.take::<Bag>().unwrap_err();

    // Assert
    assert!(matches!(error, SaveError::BadData { ref key, .. } if key == "bag"));
}

#[test]
fn a_component_written_twice_is_refused() {
    // Arrange
    let mut writer = SaveWriter::new(FORMAT);
    writer.put(&Bag { slots: vec![] }).unwrap();

    // Act
    let error = writer.put(&Bag { slots: vec![] }).unwrap_err();

    // Assert
    assert_eq!(error, SaveError::Duplicate("bag".into()));
}

#[test]
fn a_failed_upgrade_names_the_component_and_step() {
    // Arrange
    let json = save_with(serde_json::json!({ "wallet": { "v": 1, "data": { "gold": 5 } } }));
    let mut reader = SaveReader::parse(&json, FORMAT).unwrap();

    // Act
    let error = reader.take::<Wallet>().unwrap_err();

    // Assert
    assert_eq!(
        error,
        SaveError::UpgradeFailed {
            key: "wallet".into(),
            from: 1,
            reason: "no coins".into()
        }
    );
}
