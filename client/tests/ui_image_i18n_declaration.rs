//! The UI image translation declaration (`data/i18n/images/en.json`, i18n
//! Phase 3): the checked-in file validates, its digests match the files on
//! disk, and the validator fails closed on every malformed shape.

#[path = "../../build_support/i18n_text.rs"]
mod i18n_text;
#[path = "../../build_support/ui_image_i18n.rs"]
mod ui_image_i18n;

use std::path::{Path, PathBuf};

use serde_json::{json, Value};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..")
}

fn checked_in() -> String {
    std::fs::read_to_string(root().join("data/i18n/images/en.json")).expect("read declaration")
}

fn assets() -> PathBuf {
    root().join("assets")
}

/// The checked-in declaration with one edit applied.
fn edited(edit: impl FnOnce(&mut Value)) -> String {
    let mut value: Value = serde_json::from_str(&checked_in()).unwrap();
    edit(&mut value);
    value.to_string()
}

fn error_of(text: &str) -> String {
    ui_image_i18n::validate(text, "en", &assets()).expect_err("declaration must be rejected")
}

#[test]
fn checked_in_declaration_is_valid() {
    // Arrange
    let text = checked_in();

    // Act
    let images = ui_image_i18n::validate(&text, "en", &assets());

    // Assert
    let images = images.expect("valid declaration");
    assert!(images.len() >= 30);
    assert!(images.iter().all(|image| !image.labels.is_empty()));
}

#[test]
fn declared_digests_match_the_sources_and_variants() {
    // Arrange
    let images = ui_image_i18n::validate(&checked_in(), "en", &assets()).unwrap();

    // Act
    let stale: Vec<_> = images
        .iter()
        .filter(|image| {
            let source = std::fs::read(assets().join(&image.source)).unwrap();
            let variant = std::fs::read(assets().join(&image.variant)).unwrap();
            i18n_text::sha256_hex_bytes(&source) != image.source_sha256
                || i18n_text::sha256_hex_bytes(&variant) != image.variant_sha256
        })
        .map(|image| image.source.clone())
        .collect();

    // Assert
    assert!(stale.is_empty(), "regenerate with build_ui_image_i18n.py: {stale:?}");
}

#[test]
fn unknown_schema_version_is_rejected() {
    // Arrange
    let text = edited(|value| value["schema_version"] = json!(2));

    // Act
    let error = error_of(&text);

    // Assert
    assert!(error.contains("schema_version"), "{error}");
}

#[test]
fn unknown_label_field_is_rejected() {
    // Arrange
    let text = edited(|value| value["images"][0]["labels"][0]["font"] = json!("song12"));

    // Act
    let error = error_of(&text);

    // Assert
    assert!(error.contains("unknown field `font`"), "{error}");
}

#[test]
fn missing_variant_file_is_rejected() {
    // Arrange
    let text = edited(|value| {
        value["images"][0]["source"] = json!("ui/items/does-not-exist_f000.png");
        value["images"][0]["variant"] = json!("ui/i18n/en/items/does-not-exist_f000.png");
    });

    // Act
    let error = error_of(&text);

    // Assert
    assert!(error.contains("does not exist"), "{error}");
}

#[test]
fn variant_outside_the_locale_directory_is_rejected() {
    // Arrange
    let text = edited(|value| {
        let source = value["images"][0]["source"].clone();
        value["images"][0]["variant"] = source;
    });

    // Act
    let error = error_of(&text);

    // Assert
    assert!(error.contains("variant must be"), "{error}");
}

#[test]
fn english_wider_than_its_slot_is_rejected() {
    // Arrange
    let text = edited(|value| {
        let label = &mut value["images"][0]["labels"][0];
        label["en"] = json!("A label that is far too long for any slot of this image");
    });

    // Act
    let error = error_of(&text);

    // Assert
    assert!(error.contains("wider than its slot"), "{error}");
}

#[test]
fn non_ascii_english_is_rejected() {
    // Arrange
    let text = edited(|value| value["images"][0]["labels"][0]["en"] = json!("儒"));

    // Act
    let error = error_of(&text);

    // Assert
    assert!(error.contains("printable ASCII"), "{error}");
}

#[test]
fn baked_label_without_text_origin_is_rejected() {
    // Arrange
    let text = edited(|value| {
        let images = value["images"].as_array_mut().unwrap();
        let baked = images.iter_mut().find(|image| image["render"] == "baked").unwrap();
        baked["labels"][0].as_object_mut().unwrap().remove("text_origin");
    });

    // Act
    let error = error_of(&text);

    // Assert
    assert!(error.contains("text_origin"), "{error}");
}

#[test]
fn duplicate_source_is_rejected() {
    // Arrange
    let text = edited(|value| {
        let first = value["images"][0].clone();
        value["images"].as_array_mut().unwrap().push(first);
    });

    // Act
    let error = error_of(&text);

    // Assert
    assert!(error.contains("duplicate source"), "{error}");
}

#[test]
fn box_outside_the_image_is_rejected() {
    // Arrange
    let text = edited(|value| value["images"][0]["labels"][0]["box"] = json!([0, 0, 5000, 10]));

    // Act
    let error = error_of(&text);

    // Assert
    assert!(error.contains("outside"), "{error}");
}

#[test]
fn generated_table_lists_every_image_once() {
    // Arrange
    let images = ui_image_i18n::validate(&checked_in(), "en", &assets()).unwrap();

    // Act
    let table = ui_image_i18n::render_table(&images);

    // Assert
    assert_eq!(table.matches("UiImageVariant {").count(), images.len());
    assert!(!table.contains(".json\""));
}
