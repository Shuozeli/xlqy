#![cfg(test)]
use super::*;

fn receipt_value() -> Value {
    serde_json::from_str(RECEIPT).unwrap()
}

#[test]
fn independently_recorded_pairs_cover_all_four_actions() {
    // Arrange
    let receipt = load_receipt(RECEIPT).unwrap();
    for row in &receipt.records {
        let mut pet = row.layer.clone();
        pet["sheet"] = Value::String(format!(
            "/static/{}",
            row.runtime_path.replacen("enemies/", "pets/", 1)
        ));
        // Act
        let result = verify_digests(
            &receipt,
            &row.consumers[0].action,
            &row.layer,
            &pet,
            &row.sha256,
            &row.original_sha256,
        );
        // Assert
        assert!(result.is_ok(), "{result:?}");
    }
}

#[test]
fn identical_source_bytes_retain_the_original_contract() {
    // Arrange
    let bytes = b"same original atlas";
    // Act
    let result = verify_rendered_pair("站立", &Value::Null, &Value::Null, bytes, bytes);
    // Assert
    assert!(result.is_ok());
}

#[test]
fn missing_or_unknown_receipt_versions_fail_closed() {
    // Arrange
    let mut unknown = receipt_value();
    unknown["schema_version"] = 99.into();
    // Act
    let missing = load_receipt("");
    let unsupported = load_receipt(&unknown.to_string());
    // Assert
    assert!(missing.is_err());
    assert!(unsupported.is_err());
}

#[test]
fn changed_consumer_or_canonical_source_digest_fails_closed() {
    // Arrange
    let mut wrong_consumer = receipt_value();
    wrong_consumer["records"][0]["consumers"][0]["visual"] = "/char/动物/098.chr".into();
    let mut wrong_source = receipt_value();
    wrong_source["records"][0]["consumers"][0]["canonical_source_sha256"] = "0".repeat(64).into();
    // Act
    let consumer_result = load_receipt(&wrong_consumer.to_string());
    let source_result = load_receipt(&wrong_source.to_string());
    // Assert
    assert!(consumer_result.is_err());
    assert!(source_result.is_err());
}

#[test]
fn unreviewed_replacement_version_and_duplicate_records_fail_closed() {
    // Arrange
    let mut wrong_version = receipt_value();
    wrong_version["records"][0]["version"] = "v2".into();
    let mut duplicate = receipt_value();
    let row = duplicate["records"][0].clone();
    duplicate["records"].as_array_mut().unwrap().push(row);
    // Act
    let version_result = load_receipt(&wrong_version.to_string());
    let duplicate_result = load_receipt(&duplicate.to_string());
    // Assert
    assert!(version_result.is_err());
    assert!(duplicate_result.is_err());
}

#[test]
fn missing_action_receipt_fails_closed() {
    // Arrange
    let mut missing = receipt_value();
    missing["records"].as_array_mut().unwrap().pop();
    // Act
    let result = load_receipt(&missing.to_string());
    // Assert
    assert!(result.is_err());
}

#[test]
fn unknown_rendered_hash_fails_with_the_unchanged_reviewed_receipt() {
    // Arrange
    let receipt = load_receipt(RECEIPT).unwrap();
    let row = &receipt.records[0];
    let mut pet = row.layer.clone();
    pet["sheet"] = Value::String(format!(
        "/static/{}",
        row.runtime_path.replacen("enemies/", "pets/", 1)
    ));
    // Act
    let result = verify_digests(
        &receipt,
        &row.consumers[0].action,
        &row.layer,
        &pet,
        &"0".repeat(64),
        &row.original_sha256,
    );
    // Assert
    assert!(result.unwrap_err().contains("unknown rendered pair"));
}

#[test]
fn matching_png_hashes_cannot_authorize_a_different_source_descriptor() {
    // Arrange
    let receipt = load_receipt(RECEIPT).unwrap();
    let row = &receipt.records[0];
    let mut enemy = row.layer.clone();
    enemy["source_digest"] = "0".repeat(64).into();
    let mut pet = row.layer.clone();
    pet["sheet"] = Value::String(format!(
        "/static/{}",
        row.runtime_path.replacen("enemies/", "pets/", 1)
    ));
    // Act
    let result = verify_digests(
        &receipt,
        &row.consumers[0].action,
        &enemy,
        &pet,
        &row.sha256,
        &row.original_sha256,
    );
    // Assert
    assert!(result.unwrap_err().contains("source_digest"));
}
